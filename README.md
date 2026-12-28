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

## 通过签名私有 `apk` 源安装与升级（OpenWrt 25.12）

```bash
# 1. 导入签名公钥并添加私有源（一次性）
wget -O /etc/apk/keys/rm520n-manager.pem https://rcxid.github.io/rm520n-manager/rm520n-manager.pem
wget -O /etc/apk/repositories.d/rm520n-manager.list https://rcxid.github.io/rm520n-manager/rm520n-manager.list

# 2. 安装（无需 --allow-untrusted）
apk update && apk add rm520nctl luci-app-rm520n luci-i18n-rm520n-zh-cn

# 3. 升级
apk update && apk upgrade rm520nctl luci-app-rm520n luci-i18n-rm520n-zh-cn
```

## 文档

- [架构与技术设计文档](docs/design.md)
- [OpenWrt 25.12 私有 `apk` 软件源设计](docs/private-apk-repo.md)
- [v2.0 开发计划](docs/roadmap-v2.0.md)
