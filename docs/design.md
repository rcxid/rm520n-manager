# rm520n-manager 技术设计文档 (v0.1)

> 定位：面向 **NRadio C8-668GL + OpenWrt 25.12 + 移远 Quectel RM520N-GL** 的专用 5G 模组管理软件，从零开发，不追求跨厂商通用适配。

---

## 1. 目标平台与约束

| 项目 | 规格 / 说明 |
| :--- | :--- |
| **硬件平台** | NRadio C8-668GL（`mediatek/filogic`，MT7981B 双核 Cortex-A53 @ 1.3 GHz） |
| **内存 / 存储** | 1 GB DDR4 / 8 GB eMMC（资源充裕） |
| **系统环境** | OpenWrt 25.12（Linux 6.12、`apk` 包管理、`ucode`、现代纯 JS LuCI） |
| **5G 模组** | Quectel RM520N-GL（骁龙 X62，Sub-6 GHz，SA/NSA，1×Nano-SIM） |
| **默认 AT 口** | `/dev/ttyUSB2`（可通过 UCI 配置覆盖；实机刷机后确认实际拓扑与数据面模式） |

### 设计原则
1. **专用优先**：直接针对 RM520N-GL 的 AT 指令集与返回格式建模，避免沉重的抽象层。
2. **零系统库依赖**：后端使用 Rust 编译 `aarch64-unknown-linux-musl` 纯静态单二进制，不链接 `libubus`、`libuci`、`libudev` 等系统动态库，跨 OpenWrt 版本兼容性最佳。
3. **简单可控**：并发模型采用 `std::thread` + `mpsc` + 阻塞式 `UnixListener`，暂不引入 `tokio`。
4. **安全回滚**：锁小区等高危操作具备断网超时自动解锁回滚护栏，防止路由器远程失联。

---

## 2. 功能范围规划

### v1.0 核心功能
| 模块 | 功能 | 对应 AT 指令 / 机制 |
| :--- | :--- | :--- |
| **状态总览** | 模组型号/固件、IMEI、IMSI、ICCID、SIM 状态、运营商、注册状态 | `ATI`、`AT+CGSN`、`AT+CIMI`、`AT+QCCID`、`AT+CPIN?`、`AT+COPS?` |
| **信号与小区** | SA/NSA/LTE 制式、频段、PCI、ARFCN/EARFCN、RSRP/RSRQ/SINR、带宽、载波聚合 (CA) | `AT+QENG="servingcell"`、`AT+QCAINFO` |
| **邻区扫描** | 展示周围 4G/5G 邻区信息，便于辅助锁小区 | `AT+QENG="neighbourcell"` |
| **网络与锁频** | SA/NSA/LTE 模式切换、LTE / NR-SA / NR-NSA 频段锁定与恢复默认 | `AT+QNWPREFCFG="mode_pref"` / `"lte_band"` / `"nr5g_band"` / `"nsa_nr5g_band"` |
| **锁小区（带护栏）** | 4G/5G 锁小区、一键解锁；断网超时自动回滚解锁 | `AT+QNWLOCK="common/4g"` / `"common/5g"` |
| **温度与运维** | 各测温点读取、软重启、拨号模式查看/切换、自定义 AT 调试终端 | `AT+QTEMP`、`AT+CFUN=1,1`、`AT+QCFG="usbnet"` |
| **守护与保活** | 定时采集状态缓存、网络断线检测、阶梯式恢复（可配置开关） | `rm520nctl daemon` + `procd` |

### 二期规划 (v2.0)
- 短信收发与管理（PDU 编解码支持中文：`AT+CMGF` / `AT+CMGL` / `AT+CMGS` / `AT+CMGD`）。
- 实机验证后补充 GPIO 硬复位 / SIM 切卡（如有对应硬件接线）。
- 可选 sysfs 自动识别 AT 口（读取 `/sys/class/tty/ttyUSB*/device/` 下的 `idVendor` / `idProduct` / `bInterfaceNumber`）。

---

## 3. 总体架构

```text
┌────────────────────┐
│   LuCI 前端 (JS)    │  定期轮询 / 用户操作
└─────────┬──────────┘
          │ ubus RPC (ACL 受控)
┌─────────▼──────────┐
│  rpcd (ucode 桥接)  │  ~30 行，进程内直连 Unix Socket（无 fork/exec）
└─────────┬──────────┘
          │ /run/rm520nctl.sock (单行 JSON, \n 分隔)
┌─────────▼──────────────────────────────────────┐
│              rm520nctl (Rust 单二进制)           │
│                                                │
│  ┌──────────────────┐   ┌───────────────────┐  │
│  │ Socket Server    │   │ 状态快照缓存        │  │
│  │ (读写请求分发)    │◄──┤ Arc<RwLock<State>>│  │
│  └────────┬─────────┘   └─────────▲─────────┘  │
│           │ mpsc                  │ 定时更新     │
│  ┌────────▼─────────┐   ┌─────────┴─────────┐  │
│  │ Serial Worker    │   │ 采集 / 保活 / 回滚 │  │
│  │ (独占 /dev/ttyUSB)│   │ 后台线程           │  │
│  └────────┬─────────┘   └───────────────────┘  │
└───────────┼────────────────────────────────────┘
            │ AT 指令 (一问一答 + 超时)
┌───────────▼──────────┐
│   Quectel RM520N-GL  │
└──────────────────────┘
```

同时，`rm520nctl` 也提供 CLI 子命令，直接连接同一个 `/run/rm520nctl.sock`：
- `rm520nctl daemon [options]`：启动守护进程（由 `procd` 管理）。
- `rm520nctl status [--json]`：读取当前缓存状态快照。
- `rm520nctl at "AT+QTEMP"`：执行自定义 AT 指令。
- `rm520nctl lock ...` / `rm520nctl unlock`：锁频 / 锁小区 / 解锁。

### 性能预期（MT7981B）
- **状态读取**：直接读内存快照，`ucode` 直连 Unix Socket 无 `fork/exec`，端到端耗时 **< 1 ms**。
- **串口瓶颈**：AT 指令本身通常在 **20–500 ms**（邻区扫描可达数秒）；由于读写分离，慢 AT 指令不会阻塞前端状态轮询。
- **资源占用**：常驻内存约 **2–5 MB RSS**，静态二进制经裁剪后约 **1.5–3 MB**，空闲 CPU **< 0.1%**。

---

## 4. 内部模块划分 (`rm520nctl/`)

```text
rm520nctl/src/
├── main.rs         # CLI 参数解析与子命令入口 (daemon / status / at / ...)
├── config.rs       # 运行时配置结构体（AT 口、socket 路径、轮询间隔、回滚超时等）
├── ipc.rs          # Unix Domain Socket 服务端/客户端、单行 JSON 协议定义
├── state.rs        # 状态快照数据结构 (Arc<RwLock<Snapshot>>)
├── serial.rs       # 串口封装 (serialport, default-features = false) 与 Worker 线程
├── parser.rs       # RM520N-GL 专用 AT 响应解析器（含完备单元测试）
├── commands.rs     # 高层业务操作（状态采集、锁频、锁小区、重启、模式查询）
└── watchdog.rs     # 锁小区断网自动回滚 & 可选网络保活状态机
```

### 关键并发设计
- **单一串口 Worker 线程**：整个进程只有它持有串口句柄，所有指令通过 `mpsc::Sender<SerialRequest>` 排队执行，每个请求携带 `mpsc::Sender<Result<String>>` 回传结果。
- **超时与恢复**：
  - 单条 AT 指令带独立超时（默认 2 s，邻区扫描等慢指令可设为 5–10 s）。
  - 串口异常断开（如模组重启导致 `/dev/ttyUSB2` 消失）时，Worker 进入退避重连循环，并在状态快照中标记 `connected: false`，不崩溃退出。
- **锁小区护栏 (`watchdog.rs`)**：
  1. 执行锁小区前记录当前策略状态。
  2. 锁小区后启动倒计时（如 120 s），持续探测连通性（目标可配置）。
  3. 仅当用户/前端显式调用 `confirm_lock` 时取消回滚；若超时仍未确认或持续断网，自动下发解锁指令恢复默认。

---

## 5. IPC 协议设计 (`/run/rm520nctl.sock`)

采用 **单行 JSON（`\n` 分隔）**，请求-响应一对一：

### 请求示例
```json
{"id": 1, "method": "status"}
{"id": 2, "method": "neighbors"}
{"id": 3, "method": "at", "params": {"cmd": "AT+QTEMP", "timeout_ms": 2000}}
{"id": 4, "method": "set_mode", "params": {"mode": "NR5G"}}
{"id": 5, "method": "lock_cell", "params": {"rat": "5g", "pci": 123, "arfcn": 627264, "scs": 30, "band": 78}}
{"id": 6, "method": "confirm_lock"}
{"id": 7, "method": "unlock_cell", "params": {"rat": "all"}}
```

### 响应示例
成功：
```json
{"id": 1, "ok": true, "data": { ... }}
```
失败：
```json
{"id": 3, "ok": false, "error": {"code": "TIMEOUT", "message": "AT command timed out after 2000ms"}}
```

### 计划方法清单
| `method` | 路径 | 说明 |
| :--- | :--- | :--- |
| `status` | 读缓存 | 返回模组信息、SIM、注册、服务小区、CA、温度、锁小区护栏状态 |
| `refresh` | 串口 | 立即触发一轮状态采集并更新缓存 |
| `neighbors` | 串口 | 执行 `AT+QENG="neighbourcell"` 并结构化返回 |
| `get_band_config` | 串口 | 查询当前制式与频段锁定配置 |
| `set_mode` | 串口 | 切换网络制式（AUTO / LTE / NR5G / SA / NSA） |
| `set_bands` | 串口 | 设置 LTE / NR-SA / NR-NSA 频段 |
| `lock_cell` | 串口 | 锁定 4G/5G 小区并激活自动回滚倒计时 |
| `confirm_lock` | 内存 | 确认锁定生效，取消自动回滚倒计时 |
| `unlock_cell` | 串口 | 解锁小区（4g / 5g / all） |
| `reboot_modem` | 串口 | 软重启模组 (`AT+CFUN=1,1`) |
| `at` | 串口 | 执行原始 AT 指令（需独立 ACL 权限控制） |

---

## 6. Rust 依赖与 `musl` 构建策略

### 核心 Crate（零 C 动态库）
> **依赖版本规范**：`rm520nctl/Cargo.toml` 中的后端直接依赖统一指定具体版本号（`x.y.z`，不带 `=` 前缀），详见 `AGENTS.md`。

- `serialport = { version = "4.10.1", default-features = false }`（关闭 `libudev`；打开、读写、波特率、超时、DTR/RTS 均走 POSIX `termios`，不受影响）
- `serde = { version = "1.0.230", features = ["derive"] }` + `serde_json = "1.0.157"`（JSON 序列化/反序列化）
- `clap = { version = "4.6.10", features = ["derive"] }`（derive 模式，命令行解析）
- `log = "0.4.35"`（输出到 stderr，交由 `procd` 接入 `logread`）

### Release 编译优化 (`Cargo.toml`)
```toml
[profile.release]
opt-level = "z"
lto = true
codegen-units = 1
panic = "abort"
strip = true
```

### 交叉编译与 OpenWrt 25.12 打包
- 本地开发调试：使用 `cargo-zigbuild` 直接编译 `aarch64-unknown-linux-musl` 静态二进制推送到路由器测试。
- 正式发布集成：编写 `rm520nctl/Makefile` 与 `luci-app-rm520n/Makefile`，适配 OpenWrt 25.12 Buildroot 生成 `.apk` 安装包（可直接作为自定义 feed 集成）。

---

## 7. OpenWrt 集成 (`UCI` / `procd` / `rpcd`)

### `/etc/config/rm520nctl`（示例）
```text
config global 'main'
    option enabled '1'
    option device '/dev/ttyUSB2'
    option baudrate '115200'
    option socket '/run/rm520nctl.sock'
    option poll_interval '5'
    option lock_rollback_timeout '120'
    option watchdog_enabled '0'
    option watchdog_target '223.5.5.5'
```

- **`/etc/init.d/rm520nctl`**：使用 `procd` 启动 `rm520nctl daemon`，从 UCI 读取参数并以命令行参数传入；开启 `procd_set_param respawn` 和 `procd_set_param stderr 1`。
- **`/usr/share/rpcd/ucode/rm520nctl.uc`**：使用 `ucode` 的 `socket` 模块连接 `/run/rm520nctl.sock`，向 `ubus` 注册 `rm520nctl` 对象并暴露对应方法。
- **`/usr/share/rpcd/acl.d/rm520nctl.json`**：区分只读权限（`status` / `neighbors`）与写/危险权限（`set_mode` / `lock_cell` / `reboot_modem` / `at`）。

---

## 8. 开发里程碑

1. **M1 — 骨架与 AT 解析**：搭建 `rm520nctl` Cargo 工程，实现 `serial.rs`、`parser.rs` 及基于真实样本的单元测试。
2. **M2 — Daemon + CLI + IPC**：完成 Unix Socket 服务、状态缓存、单行 JSON 协议与 `rm520nctl` CLI；本地用 `socat` 或实机 `/dev/ttyUSB2` 联调。
3. **M3 — 锁频/锁小区与护栏**：实现 `QNWPREFCFG`、`QNWLOCK` 与断网自动回滚状态机。
4. **M4 — OpenWrt 25.12 打包与桥接**：完成 `init.d`、`UCI`、`rpcd`（`ucode`）、ACL 与两个包的 `Makefile`（`.apk`）。
5. **M5 — LuCI 前端**：完成 `overview.js`、`lock.js`、`terminal.js`、`settings.js` 纯 JS 视图。

---

## 9. 待确认事项（实机核对）
- [ ] C8-668GL 刷入 OpenWrt 25.12 后的实际 AT 口路径（是否 `/dev/ttyUSB2`）。
- [ ] 模组当前数据面模式（QMI / MBIM / 以太网透传 `ethX`）。
- [ ] 实机抓取的典型 AT 返回样本（用于 `parser.rs` 单元测试）：
  - `ATI`、`AT+QENG="servingcell"`、`AT+QENG="neighbourcell"`、`AT+QCAINFO`、`AT+QTEMP`、`AT+QNWPREFCFG="mode_pref"`。
