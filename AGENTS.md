# AGENTS.md

## 开发规范

### 后端依赖版本
- `rm520nctl/Cargo.toml` 中的直接依赖必须指定具体版本号 `x.y.z`（例如 `"4.6.10"`、`"1.0.230"`），**不要**使用简写版本（如 `"4"`、`"1"`），也**不要**加 `=` 前缀。
- `serialport` 保持 `default-features = false`（关闭 `libudev`），避免引入系统动态库依赖，确保 `aarch64-unknown-linux-musl` 静态编译干净。
