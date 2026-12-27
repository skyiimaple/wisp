# Wisp

基于 **Tauri 2 + Vue 3 + TypeScript + Tailwind CSS v4** 构建的轻量跨平台桌面代理客户端，内置 **Mihomo (Clash Meta) `v1.19.34`** 单核运行，无需依赖外部客户端或额外安装内核。

- **支持平台**：macOS（Apple Silicon）/ Windows（x64）

## 核心特性

- **开箱即用的内置核心**：打包阶段自动内置 Mihomo sidecar 及轻量 GeoIP 数据库 `Country.mmdb`，同时支持随时切换到局域网或远端 Mihomo REST API 后端。
- **可靠的 TUN 虚拟网卡模式**：默认采用 `gVisor` 用户态协议栈与 `MTU 1500`；macOS 下支持一键管理员授权（`setuid` 本地副本），开启 TUN 时自动接管主网络服务系统 DNS、防 IPv6/DHCP DNS 泄漏，关闭或退出时自动恢复原 DNS。
- **系统代理与路由控制**：支持 macOS（`networksetup` 覆盖所有已启用网络服务）与 Windows（`sysproxy`）一键开关系统代理；支持 `规则（Rule）/ 全局（Global）/ 直连（Direct）` 三模式切换及出口连通性检测。
- **订阅与节点管理**：支持订阅 URL / 本地 YAML 导入、定时自动更新、流量与到期信息解析；自动识别 `MATCH` 规则与顶层策略组并展示完整路由链路；支持延迟测速、代理集合更新、规则/实时连接/内核日志查看及一键清除 DNS 与 FakeIP 缓存。
- **轻量化驻留体验**：关闭主窗口后销毁 WebView 渲染进程释放内存，仅保留系统托盘与 Mihomo 内核后台运行；支持开机自启、静默启动到托盘、`Cmd/Ctrl + K` 命令面板与 6 套主题色 / 浅色深色模式切换。

## 使用说明与系统权限

- **数据目录**：
  - macOS：`~/Library/Application Support/io.github.skyiimaple.wisp`
  - Windows：`%APPDATA%\io.github.skyiimaple.wisp`
- **macOS TUN 权限提示**：首次启用 TUN 虚拟网卡时，Wisp 会请求一次系统管理员授权，为应用数据目录下的 `bin/mihomo` 副本赋予 `setuid` 权限；开启期间将主网络服务 DNS 临时切换至 IPv4 占位地址（原配置备份到 `.original_dns/`），关闭或退出后自动还原。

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
│   ├── core/                 # Mihomo REST 客户端、YAML 编译与策略组解析工具
│   ├── pages/                # 概览、节点、订阅、规则、连接、日志、设置
│   └── styles/               # Tailwind v4 主题变量与样式
└── src-tauri/                # Tauri 2 Rust 后端
    ├── binaries/             # 构建时准备的 mihomo sidecar（已 gitignore）
    ├── resources/            # 构建时准备的 Country.mmdb（已 gitignore）
    └── src/                  # 内核生命周期、系统代理与 DNS 接管、托盘、命令绑定
```

## 本地开发与打包构建

### 前置依赖

- Node.js 20+、pnpm
- Rust 工具链（`cargo` / `rustc`）

### 安装依赖与准备内置内核

```bash
pnpm install

# 仅下载当前系统对应的 Mihomo 内核与 Country.mmdb
pnpm prepare:core

# 同时准备 macOS Apple Silicon (darwin-arm64) 与 Windows x64 (windows-amd64) 内核
pnpm prepare:core:all
```

### 常用脚本与测试

| 命令                                                                             | 说明                                       |
| -------------------------------------------------------------------------------- | ------------------------------------------ |
| `pnpm tauri dev`                                                                 | 启动 Tauri 桌面端本地开发                  |
| `pnpm tauri build`                                                               | 全目标打包发布                             |
| `pnpm tauri build --bundles app`                                                 | macOS 仅构建 `.app` 应用包                 |
| `pnpm dev`                                                                       | 仅启动 Vite 前端开发服务                   |
| `pnpm build`                                                                     | 运行 `vue-tsc --noEmit` 类型检查与前端构建 |
| `pnpm preview`                                                                   | 预览前端构建产物                           |
| `pnpm test`                                                                      | 运行 Vitest 前端单元与场景测试             |
| `pnpm lint`                                                                      | 运行 ESLint 与 Biome 代码检查              |
| `pnpm format`                                                                    | 使用 Biome、Prettier 与 `cargo fmt` 格式化 |
| `pnpm format:check`                                                              | 校验 Biome、Prettier 与 `cargo fmt` 格式   |
| `cargo test --manifest-path src-tauri/Cargo.toml`                                | 运行 Rust 单元测试                         |
| `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings` | 运行 Rust Clippy 静态检查                  |

## 开源致谢

本应用捆绑使用了以下开源组件，详见 [`THIRD_PARTY_NOTICES.md`](./THIRD_PARTY_NOTICES.md)：

- **Mihomo (Clash Meta)**：<https://github.com/MetaCubeX/mihomo>（GPL-3.0）
- **Meta Rules Data (`Country.mmdb`)**：<https://github.com/MetaCubeX/meta-rules-dat>
