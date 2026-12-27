# Wisp

基于 **Tauri 2 + Vue 3 + TypeScript + Tailwind CSS v4** 构建的轻量跨平台桌面代理客户端，内置 **Mihomo (Clash Meta) `v1.19.34`** 单核运行，无需依赖外部客户端或额外安装内核。

## 核心特性

- **开箱即用的内置核心**：打包阶段自动内置 Mihomo sidecar（支持 **macOS Apple Silicon** 与 **Windows x64**）及轻量 GeoIP 数据库 `Country.mmdb`，同时支持随时切换至局域网或远端 Mihomo REST API 后端。
- **可靠的 TUN 虚拟网卡模式**：默认采用 `gVisor` 协议栈与 `MTU 1500`；macOS 下支持一键管理员授权（`setuid` 本地副本），开启 TUN 时自动接管主网络服务 DNS 并防止 IPv6/DHCP DNS 泄漏，关闭或退出时自动还原原 DNS。
- **系统代理与路由控制**：支持 macOS（`networksetup`）与 Windows（`sysproxy`）一键开关系统代理；支持 `规则 (Rule)` / `全局 (Global)` / `直连 (Direct)` 三模式切换及出口连通性检测。
- **订阅与节点管理**：支持订阅 URL 与本地 YAML 导入、定时更新、流量/到期解析、自动识别 `MATCH` 规则与顶层策略组、延迟测速、Proxy Providers 更新、实时连接/日志查看与 DNS/FakeIP 缓存清理。
- **轻量化后台驻留**：关闭主窗口后立即销毁 WebView 渲染进程以释放内存，仅保留系统托盘与 Mihomo 内核后台运行；内置开机自启、静默启动到托盘、`Cmd/Ctrl + K` 命令面板与多套主题色。

## 技术栈与目录结构

- **前端**：Vue 3、TypeScript、Vite 6、Tailwind CSS v4、Lucide Icons
- **桌面端 / Rust 后端**：Tauri 2、Reqwest、Tokio
- **代理内核**：MetaCubeX / Mihomo `v1.19.34` + `Country.mmdb`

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

## 快速开始

### 环境要求

- Node.js `>= 20` / pnpm
- Rust 工具链（`cargo` / `rustc`）

### 安装依赖与准备内核

```bash
pnpm install

# 下载当前系统对应的 Mihomo 内核与 Country.mmdb
pnpm prepare:core

# 如需同时准备 macOS Apple Silicon 与 Windows x64 内核：
pnpm prepare:core:all
```

### 本地开发与打包

```bash
pnpm tauri dev                       # 启动桌面端开发模式
pnpm tauri build                     # 全目标打包
pnpm tauri build --bundles app       # macOS 仅打 .app 应用包
```

## 测试与代码检查

| 命令                                                                             | 说明                               |
| -------------------------------------------------------------------------------- | ---------------------------------- |
| `pnpm test`                                                                      | 运行 Vitest 前端单元与场景测试     |
| `pnpm build`                                                                     | 运行 TypeScript 类型检查与前端构建 |
| `cargo test --manifest-path src-tauri/Cargo.toml`                                | 运行 Rust 单元测试                 |
| `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings` | 运行 Rust Clippy 静态检查          |

## 数据目录与使用提示

- **macOS**：`~/Library/Application Support/io.github.skyiimaple.wisp`
- **Windows**：`%APPDATA%\io.github.skyiimaple.wisp`

> **macOS TUN 说明**：首次启用 TUN 虚拟网卡时会请求一次管理员授权，为应用数据目录下的 `bin/mihomo` 副本赋予 `setuid` 权限；开启期间会备份原 DNS 到 `.original_dns/` 并在关闭或退出时自动还原。

## 开源致谢

本应用捆绑使用了以下开源组件，详见 [`THIRD_PARTY_NOTICES.md`](./THIRD_PARTY_NOTICES.md)：

- **Mihomo (Clash Meta)**：<https://github.com/MetaCubeX/mihomo>（GPL-3.0）
- **Meta Rules Data (`Country.mmdb`)**：<https://github.com/MetaCubeX/meta-rules-dat>
