# rm520n-manager v2.0 开发计划

> 参考项目：[Zy143L/luci-app-zmodem](https://github.com/Zy143L/luci-app-zmodem)（鲲鹏 C8-660 + RM520N-CN）。
> 本计划仅借鉴其中适用于 **NRadio C8-668GL + RM520N-GL + OpenWrt 25.12** 的实用功能，继续沿用现有的 Rust 静态守护进程 + `ucode` `rpcd` + 原生 LuCI JS + 签名 `apk` 源架构。

---

## 1. 本期功能清单

### 1.1 SA / NSA 独立切换（高优先级）
目前仅支持 `AT+QNWPREFCFG="mode_pref"`（`AUTO` / `LTE` / `NR5G` / `LTE:NR5G`），缺少 5G 内部 SA/NSA 精细控制。

- **AT 指令**：`AT+QNWPREFCFG="nr5g_disable_mode"`
  - `0`：SA + NSA 自动
  - `1`：禁用 SA（仅 NSA）
  - `2`：禁用 NSA（仅 SA）
  *(实机开发时在 `RM520NGLAAR03A04M4G_A0.305.A0.305` 上再核对一次返回值。)*
- **涉及改动**：
  - `rm520nctl/src/state.rs`：`BandConfig` 增加 `nr5g_disable_mode: Option<u8>`
  - `rm520nctl/src/parser.rs`：新增 `parse_nr5g_disable_mode` 及单测
  - `rm520nctl/src/commands.rs` / `ipc.rs` / `main.rs`：新增 `set_nr5g_mode`（含参数校验 `0 | 1 | 2`）
  - `rm520nctl/files/usr/share/rpcd/`：暴露并授权 `set_nr5g_mode`
  - `luci-app-rm520n/.../lock.js`：增加 SA/NSA 切换下拉与保存按钮
  - `luci-i18n-rm520n-zh-cn/po/zh_Hans/rm520n.po`：补齐中文词条

### 1.2 网络断线保活状态机（高优先级）
`config.rs` 与 `settings.js` 中已预留 `watchdog_enabled` / `watchdog_target`，v2.0 补齐真正的探测与阶梯式恢复逻辑。

- **两级恢复流程**（纯 Rust 状态机实现，不使用 `killall` / 文件锁）：
  1. 定时探测 `watchdog_target`（默认 `223.5.5.5`）；
  2. 连续失败达到阈值（默认 `3` 次）且 `SIM == Ready` → 先重拉配置的 5G 接口（如 `wan_5g` / `wan6_5g`，**禁止硬编码 `wan`**）；
  3. 重拉无效或 `SIM != Ready` → 冷却后执行软重启模组 `AT+CFUN=1,1`；
  4. 增加**最大重启次数与冷却窗口**，避免异常基站/欠费场景下无限重启。
- **新增 UCI 配置项**（`/etc/config/rm520nctl`）：
  - `watchdog_interfaces`：默认 `'wan_5g wan6_5g'`
  - `watchdog_interval`：探测间隔（默认 `30` 秒）
  - `watchdog_fail_threshold`：连续失败阈值（默认 `3`）
  - `watchdog_cooldown`：重启冷却时间（默认 `300` 秒）
- **涉及改动**：
  - `rm520nctl/src/config.rs` / `watchdog.rs` / `main.rs`
  - `rm520nctl/files/etc/config/rm520nctl` / `init.d/rm520nctl`
  - `luci-app-rm520n/.../settings.js` & `overview.js`（展示最近一次恢复事件）
  - `luci-i18n-rm520n-zh-cn/po/zh_Hans/rm520n.po`

### 1.3 SIM 本机号码（`AT+CNUM`）与中文运营商名映射（中优先级）
- **后端**：
  - `state.rs`：`ModemInfo` 增加 `phone: Option<String>`
  - `parser.rs`：新增 `parse_cnum`（兼容空卡/未写入号码返回 `None`）及单测
  - `commands.rs`：`SIM == Ready` 时缓存读取一次 `AT+CNUM`
- **前端**：
  - `overview.js`：在 `Modem & SIM` 卡片显示本机号码；
  - 对常见运营商名提供友好展示映射（支持 i18n）：
    - `CHINA MOBILE` → 中国移动
    - `CHN-CT` → 中国电信
    - `CHN-UNICOM` → 中国联通
    - `CHN-CBN` → 中国广电

### 1.4 一键恢复默认频段（中优先级）
在 `lock.js` 为 **LTE / NR-SA / NR-NSA** 各增加「恢复默认」按钮。

- **注意事项**：必须使用 **RM520N-GL 实际支持的默认频段集合**（不要照搬 `luci-app-zmodem` 里针对 `RM520N-CN` 的子集 `1:3:8:28:41:78`）。
- 建议以当前实机 `AT+QNWPREFCFG` 读出的默认集合为准：
  - LTE 默认：`1:2:3:4:5:7:8:12:13:14:17:18:19:20:25:26:28:29:30:32:34:38:39:40:41:42:43:46:48:66:71`
  - NR5G SA 默认：`1:2:3:5:7:8:12:13:14:18:20:25:26:28:29:30:38:40:41:48:66:70:71:75:76:77:78:79`
  - NR5G NSA：以实机默认值为准

### 1.5 短信收发管理（可选 / 原二期规划）
- 列表 / 阅读 / 发送 / 删除短信（`AT+CMGF`、`AT+CMGL`、`AT+CMGS`、`AT+CMGD`）。
- 需实现 PDU 编解码以支持中文短信与长短信拼接（建议独立模块 `rm520nctl/src/sms.rs` + `views/rm520n/sms.js`）。

---

## 2. 明确不借鉴 / 不纳入的功能

| 功能 | 原因 |
| :--- | :--- |
| **C8-660 专属 GPIO（`cpe-sel0` 切卡、`cpe-pwr` 断电）** | C8-668GL 为单 Nano-SIM 硬件，GPIO 拓扑不同，不能盲搬 |
| **IMEI 修改（`moimei`）** | 存在合规风险，正常使用无需集成 |
| **Lua CBI / Shell + `/tmp/*.lock` / `killall`** | OpenWrt 25.12 已淘汰 Lua CBI；现有 Rust 单进程串口队列更稳定 |
| **`rm520n.sh` 中 NSA 频段变量写法** | 参考仓库第 178 行误用了 `$Band_SA`，实现时严格按 `lte_band` / `nr5g_band` / `nsa_nr5g_band` 独立校验 |

---

## 3. 实施顺序建议

1. **Step 1**：实现 `1.1 SA/NSA 独立切换` + `1.4 一键恢复默认频段`（后端 + `lock.js` + 中文词条），实机核对 `nr5g_disable_mode`。
2. **Step 2**：实现 `1.3 AT+CNUM 本机号码与运营商中文映射`。
3. **Step 3**：实现 `1.2 网络断线保活状态机`（插卡实测重拉 `wan_5g`/`wan6_5g` 与冷却保护）。
4. **Step 4**：（视需求）推进 `1.5 短信收发管理`。
5. **Step 5**：执行 `./scripts/set-version.sh 2.0.0`，推送触发 CI 打包签名 `.apk`，在路由器上用 `apk update && apk upgrade` 实机验证。

---

## 4. 验收清单

- [ ] `cargo test --offline` 全部通过（含 `nr5g_disable_mode`、`CNUM`、watchdog 状态机单测）。
- [ ] `aarch64-unknown-linux-musl` 静态编译无 warning。
- [ ] C8-668GL 实机验证：SA/NSA 切换、默认频段恢复、插卡 `AT+CNUM` 显示、断网保活重拉 `wan_5g`。
- [ ] `luci-i18n-rm520n-zh-cn` 覆盖 100% 新增界面文案（不安装时仍保持默认英文）。
- [ ] GitHub Actions 自动签名发布 `v2.0.0` 到 Release 与 GitHub Pages 私有 `apk` 源。
