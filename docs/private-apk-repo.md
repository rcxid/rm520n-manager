# OpenWrt 25.12 私有 `apk` 软件源设计方案

> 目标：在当前 GitHub 仓库上零成本搭建一个 **OpenWrt 25.12 私有 `apk` 软件源**，路由器添加源地址后，直接通过 `apk update && apk add / upgrade` 安装和更新 `rm520nctl`、`luci-app-rm520n`、`luci-i18n-rm520n-zh-cn`。

---

## 1. OpenWrt 25.12 `apk` 软件源原理

OpenWrt 25.12 使用 **Alpine `apk` v3** 替代了老版 `opkg`：

| 对比项 | 老版 `opkg` | OpenWrt 25.12 `apk` |
| :--- | :--- | :--- |
| 源配置文件 | `/etc/opkg/customfeeds.conf` | `/etc/apk/repositories.d/*.list` |
| 索引文件 | `Packages.gz`（文本） | **`packages.adb`**（APK v3 二进制索引） |
| 索引生成工具 | `opkg-make-index` | **`apk mkndx`**（SDK `staging_dir/host/bin/apk` 自带） |
| 签名校验 | `usign` | PEM 公私钥（`/etc/apk/keys/`）或 `--allow-untrusted` |

配置文件里填写的 URL **必须直接指向 `packages.adb` 文件本身**。

---

## 2. 推荐托管架构：`GitHub Actions + gh-pages`

不额外买服务器、不引第三方 Action，直接复用现有 [release.yml](file:///Users/vision/code/rust/rm520n-manager/.github/workflows/release.yml)（沿用纯官方 `actions/checkout@v7` + `rustup` + `gh` CLI + `git`）：

```text
push main / tag v*
   │
   ▼
GitHub Actions (release.yml)
   ├── 1. 编出 rm520nctl 静态二进制 (aarch64-unknown-linux-musl)
   ├── 2. OpenWrt 25.12.7 SDK 打包三个 .apk
   ├── 3. 使用 SDK 自带 staging_dir/host/bin/apk mkndx 生成 packages.adb
   ├── 4. 发布到 GitHub Release (含 *.apk / packages.adb / sha256sums.txt)
   └── 5. 推送到 gh-pages 分支 (固定直链，无 302 重定向)
```

### `gh-pages` 目录布局

```text
gh-pages/
├── index.html                          # 极简说明页（展示源地址与安装命令）
└── openwrt/
    └── 25.12/
        └── aarch64_cortex-a53/
            ├── packages.adb            # apk v3 索引
            ├── rm520nctl-0.1.0-r1.apk
            ├── luci-app-rm520n-0.1.0-r1.apk
            ├── luci-i18n-rm520n-zh-cn-0.1.0-r1.apk
            └── sha256sums.txt
```

对应固定源地址：
```text
https://rcxid.github.io/rm520n-manager/openwrt/25.12/aarch64_cortex-a53/packages.adb
```

### 为什么选 `gh-pages` 而不是只用 Releases 下载链接？
- **URL 固定且无 302 重定向**：部分精简网络环境下更稳定。
- **支持保留多个目录/OpenWrt 大版本**：以后若兼容 26.xx，直接多一个 `openwrt/26.xx/aarch64_cortex-a53/`。
- **可同时挂 `index.html` 与公钥文件**（如后续启用签名源，公钥直接放在 `openwrt/keys/`）。
- *(同时我们仍会把 `packages.adb` 一并上传到 GitHub Release 资产中作为备份。)*

---

## 3. 签名策略（分两阶段）

### 阶段 A（推荐先上线，零 Secret 配置）
- 使用 `apk mkndx --allow-untrusted --output packages.adb *.apk` 生成索引。
- 路由器端安装时加 `--allow-untrusted`：
  ```bash
  apk add --allow-untrusted rm520nctl luci-app-rm520n luci-i18n-rm520n-zh-cn
  ```

### 阶段 B（正式签名源，去掉 `--allow-untrusted`）
1. 本地生成一对签名密钥：
   ```bash
   openssl ecparam -name prime256v1 -genkey -noout -out rm520n.pem
   openssl ec -in rm520n.pem -pubout -out rm520n.pem.pub
   ```
2. 私钥 `rm520n.pem` 存入 GitHub Secret **`APK_SIGN_KEY`**；公钥 `rm520n.pem.pub` 公开放到仓库/Pages。
3. Workflow 中检测到 `APK_SIGN_KEY` 时自动用 `--sign` 签名 `packages.adb` 和 `.apk`。
4. 路由器只需导入一次公钥到 `/etc/apk/keys/`，之后就能无参数执行标准 `apk add` / `apk upgrade`。

---

## 4. 路由器端使用流程（已启用正式签名源）

### 导入公钥并添加私有源（一次性）
```bash
wget -O /etc/apk/keys/rm520n-manager.pem https://rcxid.github.io/rm520n-manager/rm520n-manager.pem
wget -O /etc/apk/repositories.d/rm520n-manager.list https://rcxid.github.io/rm520n-manager/rm520n-manager.list
```

### 安装
```bash
apk update
apk add rm520nctl luci-app-rm520n luci-i18n-rm520n-zh-cn
```

### 升级（发新版后）
```bash
apk update
apk upgrade rm520nctl luci-app-rm520n luci-i18n-rm520n-zh-cn
```

### 卸载 / 移除源
```bash
apk del luci-i18n-rm520n-zh-cn luci-app-rm520n rm520nctl
rm -f /etc/apk/repositories.d/rm520n-manager.list /etc/apk/keys/rm520n-manager.pem
apk update
```

---

## 5. GitHub 仓库一次性设置
1. 打开仓库：
   **Settings → Pages → Build and deployment → Source: `GitHub Actions`**（不再需要 `gh-pages` 分支）。
2. Workflow 运行完 `pages` job 后，即可通过 `https://rcxid.github.io/rm520n-manager/` 访问。

---

## 6. 实施清单（确认后即可改造）
- [ ] 在 `.github/workflows/release.yml` 增加 `apk mkndx` 生成 `packages.adb`。
- [ ] 将 `packages.adb` 一并上传至 GitHub Release。
- [ ] 增加纯官方 `git` 步骤，将 `openwrt/25.12/aarch64_cortex-a53/` + `index.html` 发布到 `gh-pages` 分支。
- [ ] （可选）支持 `APK_SIGN_KEY` Secret 自动签名。
- [ ] 在 `README.md` 补充私有源安装命令。
