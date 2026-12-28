# rm520n-manager

面向 **NRadio C8-668GL** 与 **OpenWrt 25.12** 的移远 **Quectel RM520N-GL** 专用 5G 模组管理软件。

- **后端 (`rm520nctl/`)**：Rust 开发，编译目标 `aarch64-unknown-linux-musl`，纯静态零动态库依赖，单二进制同时支持 `daemon` 与 `CLI`。
- **桥接层**：极薄 `ucode` `rpcd` 脚本，直连 Unix Domain Socket（`/run/rm520nctl.sock`），无 `fork/exec` 开销。
- **前端 (`luci-app-rm520n/`)**：OpenWrt 25.12 原生纯 JavaScript LuCI 视图。

## 目标平台

| 项目 | 规格 |
| :--- | :--- |
| 设备 | NRadio C8-668GL（`mediatek/filogic`，MT7981B） |
| 内存 / 存储 | 1 GB DDR4 / 8 GB eMMC |
| 系统 | OpenWrt 25.12（Linux 6.12 / `apk` / `ucode` / LuCI JS） |
| 5G 模组 | Quectel RM520N-GL（Snapdragon X62，Sub-6 GHz SA/NSA） |

## 规划目录结构

```text
rm520n-manager/
├── README.md
├── docs/
│   └── design.md               # 架构与技术设计文档
├── rm520nctl/                  # Rust 后端核心包
│   ├── Cargo.toml
│   ├── Makefile                # OpenWrt 25.12 Buildroot Makefile (.apk)
│   ├── src/
│   └── files/
│       ├── etc/config/rm520nctl
│       ├── etc/init.d/rm520nctl
│       └── usr/share/rpcd/
│           ├── ucode/rm520nctl.uc
│           └── acl.d/rm520nctl.json
└── luci-app-rm520n/            # LuCI 纯 JS 前端包
    ├── Makefile
    └── htdocs/luci-static/resources/view/rm520n/
```

## 文档

详见 [架构与技术设计文档](docs/design.md)。
