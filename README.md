<div align="center">

<img src="./src-tauri/icons/128x128.png" width="72" alt="Wisp 图标" />

# Wisp

轻量跨平台桌面代理客户端 · Tauri 2 + Vue 3 + 内置 Mihomo `v1.19.34`

[核心特性](#核心特性) · [快速上手](#快速上手) · [架构与脚本](#架构与工程详情) · [开源致谢](./THIRD_PARTY_NOTICES.md)

</div>

<br />

## 核心特性

- **开箱即用内置内核**：打包阶段自动内置 Mihomo (Clash Meta) `v1.19.34` sidecar（支持 **macOS Apple Silicon** 与 **Windows x64**）及 `Country.mmdb`，同时支持切换至局域网或远端 Mihomo REST API。
- **可靠的 TUN 虚拟网卡**：默认 `gVisor` 协议栈 + `MTU 1500`；macOS 一键授权（`setuid` 本地副本），开启时自动接管主网络服务 DNS 防泄漏，关闭或退出自动还原。
- **系统代理与订阅管理**：支持 macOS / Windows 一键系统代理、`规则 / 全局 / 直连` 三模式切换、订阅定时更新、流量/到期解析、延迟测速与实时连接/日志查看。
- **极致轻量后台驻留**：关闭主窗口立即销毁 WebView 释放内存，仅留系统托盘与内核后台运行；支持开机自启、静默托盘启动与 `Cmd/Ctrl + K` 命令面板。

## 快速上手

```bash
pnpm install
pnpm prepare:core    # 下载当前系统对应的 Mihomo 内核与 Country.mmdb
pnpm tauri dev       # 启动桌面端开发模式
```

> 运行要求：Node.js `>= 20` / pnpm / Rust 工具链（`cargo` / `rustc`）。如需同时准备 macOS Apple Silicon 与 Windows x64 内核，请运行 `pnpm prepare:core:all`。

## 架构与工程详情

<details>
<summary>查看技术栈、目录结构与数据目录</summary>

<br />

- **前端**：Vue 3、TypeScript、Vite 6、Tailwind CSS v4、Lucide Icons
- **桌面端 / 内核**：Tauri 2、Reqwest、Tokio、MetaCubeX / Mihomo `v1.19.34` + `Country.mmdb`

```text
wisp/
├── scripts/
│   └── download-mihomo.mjs   # 下载内置 Mihomo 二进制与 Country.mmdb 资源
├── src/                      # Vue 3 + TypeScript 前端界面与状态管理
│   ├── components/           # 侧边栏、移动端导航、命令面板、Logo
│   ├── composables/          # useWisp、useBackends、usePreferences、useTheme
│   ├── core/                 # Mihomo REST 客户端、YAML 编译与策略组解析
│   ├── pages/                # 概览、节点、订阅、规则、连接、日志、设置
│   └── styles/               # Tailwind v4 主题变量与样式
└── src-tauri/                # Tauri 2 Rust 后端
    ├── binaries/             # 构建期准备的 mihomo sidecar（已加入 .gitignore）
    ├── resources/            # 构建期准备的 Country.mmdb（已加入 .gitignore）
    └── src/                  # 内核生命周期、系统代理与 DNS 接管、托盘、命令绑定
```

- **数据目录**：macOS 为 `~/Library/Application Support/io.github.skyiimaple.wisp`；Windows 为 `%APPDATA%\io.github.skyiimaple.wisp`。首次在 macOS 启用 TUN 会请求一次管理员授权并自动备份原 DNS 到 `.original_dns/`。

</details>

<details>
<summary>打包、测试与代码检查</summary>

<br />

| 命令                                                                             | 说明                               |
| -------------------------------------------------------------------------------- | ---------------------------------- |
| `pnpm tauri build`                                                               | 全目标打包                         |
| `pnpm tauri build --bundles app`                                                 | macOS 仅打 `.app` 应用包           |
| `pnpm test`                                                                      | 运行 Vitest 前端单元与场景测试     |
| `pnpm build`                                                                     | 运行 TypeScript 类型检查与前端构建 |
| `cargo test --manifest-path src-tauri/Cargo.toml`                                | 运行 Rust 单元测试                 |
| `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings` | 运行 Rust Clippy 静态检查          |

</details>

## 开源致谢

- [Mihomo (Clash Meta)](https://github.com/MetaCubeX/mihomo)（GPL-3.0） · [Meta Rules Data (`Country.mmdb`)](https://github.com/MetaCubeX/meta-rules-dat) · 完整声明见 [`THIRD_PARTY_NOTICES.md`](./THIRD_PARTY_NOTICES.md)
