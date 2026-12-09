# 开发环境配置指南

本项目使用 **Tauri v2 + DuckDB + Vite + React/Svelte** 技术栈，以下是各平台的开发环境配置说明。

---

## 目录

- [通用要求](#通用要求)
- [Windows](#windows)
- [macOS](#macos)
- [Debian / Ubuntu](#debian--ubuntu)
- [安装 Tauri CLI](#安装-tauri-cli)
- [Official website](#official-website)
- [Portable build](#portable-build)
- [DuckDB 集成说明](#duckdb-集成说明)
- [验证环境](#验证环境)
- [推荐的开发工具](#推荐的开发工具)

---

## 通用要求

| 工具 | 最低版本 |
|------|----------|
| Rust (rustc) | ≥ 1.77.2 |
| Node.js | ≥ 20.x LTS |
| npm | ≥ 10.x |
| Tauri CLI | ≥ 2.0 |

---

## Windows

### 1. Microsoft Visual Studio C++ Build Tools

Tauri v2 在 Windows 上需要 MSVC 编译器和 Windows SDK。

1. 下载 [Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/)
2. 安装时勾选 **"Desktop development with C++"** 工作负载
3. 确保以下组件被选中：
   - MSVC v143 (或更新版本) C++ 生成工具
   - Windows 10/11 SDK

### 2. WebView2

- Windows 10 (1803+) 和 Windows 11 通常已预装
- 如未安装，从 [Microsoft 官网](https://developer.microsoft.com/en-us/microsoft-edge/webview2/) 下载 Evergreen Bootstrapper

### 3. Rust 工具链

```powershell
# 通过 winget 安装
winget install Rustlang.Rustup

# 或从 https://rustup.rs 下载 rustup-init.exe 并运行

# 验证
rustc --version
cargo --version
```

### 4. Node.js

```powershell
winget install OpenJS.NodeJS.LTS

# 验证
node --version
npm --version
```

### 5. 可选：安装 pnpm

```powershell
npm install -g pnpm
```

### 6. 可选：本地连接与 Windows ODBC

DataLink 的命名连接元数据存放于当前用户目录的
`.statsplayground\connections.json`，启动时只读取本地设置，不连接数据库。
项目保留连接设置及可选的本地配置 ID；跨机器找不到该 ID 时，可以选择匹配的
本地连接重新关联，或者重新输入密码。密码不写入项目、草稿或连接 JSON。
Windows Credential Manager 保存为显式勾选功能，可通过保存连接替换密码，
也可单独移除；非 Windows 平台仍可使用连接元数据和手动输入密码。

ODBC 仅在 Windows 启用，枚举与应用架构相同的 USER/SYSTEM DSN。
首期适配 **Microsoft ODBC Driver 17/18 for SQL Server**，支持 SQL 用户名/密码
及 Windows 集成验证，不支持 Entra ID。其他 DSN 仍显示，但不可连接；
同名 USER DSN 覆盖 SYSTEM DSN 时不会静默连接到另一来源。
DSN 决定服务器和数据库。仅生成表/视图只读快照查询，不提供 PostgreSQL
自定义 SQL、筛选或 JOIN。`SQL_ATTR_ACCESS_MODE` 为建议属性，并非数据库级写入隔离；
请使用最小权限账户。连接及查询使用 1–300 秒超时，预览最多 100 行。
TLS 支持禁用、加密但不验证证书、完整验证（Windows 信任库），
不支持自定义 PEM 或仅验证 CA。十进制以文本精确保留，二进制以 BLOB 导入。

自动化纯模块测试位于 `src-tauri\tests\connection_profiles.rs`、
`connection_credentials.rs`、`odbc_contracts.rs` 及 `odbc_adapter.rs`；
使用临时目录、假凭据库与假数据源，不读取真实密码或 DSN 清单。
重启、跨机器迁移、真实驱动/DSN、集成验证和远程数据库导入仍需在目标
Windows 设备进行原生验收。不要将密码或真实 DSN 清单附加到问题或 PR。

---

## macOS

### 1. Xcode Command Line Tools

Tauri v2 在 macOS 上需要 Clang 编译器和 macOS SDK。

```bash
xcode-select --install
```

> 如果已安装 Xcode，此步骤可跳过。

### 2. Rust 工具链

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh

# 安装完成后加载环境变量
source "$HOME/.cargo/env"

# 验证
rustc --version
cargo --version
```

### 3. Node.js

推荐使用 [Homebrew](https://brew.sh/) 安装：

```bash
# 如果还没有 Homebrew
/bin/bash -c "$(curl -fsSL https://raw.githubusercontent.com/Homebrew/install/HEAD/install.sh)"

# 安装 Node.js LTS
brew install node@20

# 验证
node --version
npm --version
```

### 4. 可选：安装 pnpm

```bash
npm install -g pnpm
```

---

## Debian / Ubuntu

### 1. 系统依赖

Tauri v2 在 Linux 上需要一系列系统库。运行以下命令一次性安装：

```bash
sudo apt update
sudo apt install -y \
    build-essential \
    curl \
    wget \
    file \
    libssl-dev \
    libgtk-3-dev \
    libayatana-appindicator3-dev \
    librsvg2-dev \
    libwebkit2gtk-4.1-dev \
    libjavascriptcoregtk-4.1-dev \
    libsoup-3.0-dev \
    libglib2.0-dev \
    patchelf
```

> **注意**：Tauri v2 使用 `webkit2gtk-4.1` 和 `libsoup-3.0`，与 Tauri v1 的依赖不同。确保安装的是 `-4.1` 版本而非 `-4.0`。

### 2. Rust 工具链

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh

# 安装完成后加载环境变量
source "$HOME/.cargo/env"

# 验证
rustc --version
cargo --version
```

### 3. Node.js

推荐使用 [NodeSource](https://github.com/nodesource/distributions) 安装 LTS 版本：

```bash
# 安装 Node.js 20.x LTS
curl -fsSL https://deb.nodesource.com/setup_20.x | sudo -E bash -
sudo apt install -y nodejs

# 验证
node --version
npm --version
```

### 4. 可选：安装 pnpm

```bash
npm install -g pnpm
```

---

## 安装 Tauri CLI

所有平台通用，二选一：

```bash
# 方式一：通过 Cargo 安装（推荐）
cargo install tauri-cli --version "^2"

# 方式二：通过 npm 安装
npm install -g @tauri-apps/cli@latest
```

验证：

```bash
cargo tauri --version   # ≥ 2.0
```

---

## Official website

官方站点位于 `website/`，是独立于桌面应用的 Astro 静态站点包。它拥有自己的依赖和构建输出，不会改变根目录 Vite/Tauri 应用的命令或构建语义。

在仓库根目录运行：

```bash
npm --prefix website install
npm --prefix website run dev
npm --prefix website run check
npm --prefix website run build
npm --prefix website run test
```

生产文件生成在 `website/dist/`。推送到 `dev` 且变更 `website/**` 或 `.github/workflows/website.yml` 时，GitHub Pages workflow 会通过 `.github/workflows/website.yml` 构建并部署站点。

当前产品画面使用经过隐私检查的真实截图：`website/public/images/statsplayground-workspace.webp` 和 `website/public/images/statsplayground-analysis.webp`。更换截图时，运行 `npm --prefix website run test` 并检查桌面及移动版页面。若使用 `website/public/images/PLACEHOLDER_MEDIA.md` 标记临时资源，Pages workflow 会主动阻止部署，只有在生产截图完成检查后才能删除该 marker。

首次启用部署时，仓库所有者需要完成以下一次性配置：

1. 在 **Settings → Pages → Build and deployment** 中，将 **Source** 设为 **GitHub Actions**。
2. 按 [GitHub Pages 自定义域名文档](https://docs.github.com/pages/configuring-a-custom-domain-for-your-github-pages-site) 在 DNS 服务商处配置并验证根域名 `statsplayground.org`，等待 DNS 生效后确认记录指向 GitHub Pages。
3. 在 **Settings → Pages → Custom domain** 中填写 `statsplayground.org`，确认域名验证成功；HTTPS 可用后启用 **Enforce HTTPS**。

仓库中的 `website/public/CNAME` 会将 `statsplayground.org` 写入每次静态构建。DNS 和仓库 Pages 设置属于外部部署配置，不由 workflow 自动修改。

---

## Portable build

便携构建使用仓库内置脚本，输出目录固定为 `release/portable/`。

```bash
npm install
npm run build:portable
```

构建完成后，`release/portable/` 中应只包含一个与当前宿主平台匹配的产物：

- Windows：生成 `StatsPlayground-<version>-windows-<arch>.zip`，解压后直接得到 `StatsPlayground.exe`。该构建是宿主机原生构建，运行时仍依赖系统已安装的 WebView2。
- macOS：生成 `StatsPlayground-<version>-macos-<arch>.zip`，解压后直接得到未签名的 `StatsPlayground.app`。

当前便携构建流程不包含代码签名、notarization 或跨平台交叉编译。也就是说，Windows 构建需要在 Windows 主机上完成，macOS 构建需要在 macOS 主机上完成。

### GitHub Release

推送 `v` 开头的语义化版本 tag 后，`.github/workflows/release.yml` 会在 Windows 和 macOS runner 上并行执行便携构建，并把两个平台的产物发布到同一个 GitHub Release。workflow 会从 tag 提取版本号并在 runner 内临时同步 npm、Cargo 和 Tauri manifest，因此发布产物名称与 tag 一致。

用户应从 **Releases → Assets** 下载版本化的平台 ZIP；每个 ZIP 只需解压一次，内部应用名称固定，便于直接替换旧版本。Actions run 页面底部的 `ci-transfer-*` Artifacts 仅用于 job 之间传输，GitHub 会为其额外添加一层 ZIP，不作为用户下载入口。

对于早于 workflow 创建的既有 tag，在 GitHub Actions 中手动运行 **Release Portable**，并将 `tag` 输入设为完整 tag（例如 `v0.0.0-alpha.1`）。workflow 会使用当前分支的发布脚本构建该 tag 的应用源码，因此旧 tag 本身不需要包含这些脚本。包含连字符的版本会发布为 prerelease。

发布权限只授予最终的 `release` job；两个构建 job 保持 `contents: read`。当前流程不执行 Windows 代码签名或 macOS signing/notarization。

---

## DuckDB 集成说明

根据架构需求，DuckDB 有两种集成方式：

| 方式 | 说明 | 集成方法 |
|------|------|----------|
| **Rust 后端（推荐）** | 在 Tauri 后端通过 Rust crate 调用，性能更好，适合大数据量 | 在 `src-tauri/Cargo.toml` 中添加 `duckdb = "1.x"` 依赖 |
| **WASM 前端** | 在浏览器端通过 WebAssembly 运行 | `npm install @duckdb/duckdb-wasm` |

选择 Rust 后端集成时无需额外安装，Cargo 会在构建时自动下载编译。

---

## 验证环境

全部安装完成后，运行以下命令确认环境就绪：

```bash
rustc --version        # ≥ 1.77.2
cargo --version
node --version         # ≥ 20.x
npm --version          # ≥ 10.x
cargo tauri --version  # ≥ 2.0
```

---

## 推荐的开发工具

| 工具 | 用途 |
|------|------|
| [VS Code](https://code.visualstudio.com/) | 主编辑器 |
| [rust-analyzer](https://marketplace.visualstudio.com/items?itemName=rust-lang.rust-analyzer) | Rust 语言智能提示与错误检查 |
| [Tauri](https://marketplace.visualstudio.com/items?itemName=tauri-apps.tauri-vscode) | Tauri 项目调试支持 |
| [ESLint](https://marketplace.visualstudio.com/items?itemName=dbaeumer.vscode-eslint) | 前端代码质量检查 |
| [Prettier](https://marketplace.visualstudio.com/items?itemName=esbenp.prettier-vscode) | 代码格式化 |

---

## MCP Command Layer 开发与联调

### 启动方式

- MCP 服务默认关闭，不会随应用自动启动。
- 在应用内 MCP 管理面板手动启动后，服务会绑定随机 loopback 端点：
    - `http://127.0.0.1:<random-port>/mcp`
- 每次启动都会轮换新的 bearer token；停止服务后 token 立即失效。

### Streamable HTTP 客户端最小配置

- URL: 使用面板显示的 endpoint。
- Header:
    - `Authorization: Bearer <token>`
    - `MCP-Protocol-Version: 2025-11-25`
- 仅支持本机 loopback 调试，默认不对局域网或公网开放。

### 文件输出与授权模型

- CSV 导出必须先在应用内授权根目录，客户端只传 `rootId + relativePath`。
- 绝对路径会在命令层被拒绝。
- 覆盖已有目标时必须走应用内确认流程（confirmation）。

### Phase 1 范围说明

- 已支持：MCP tools over Streamable HTTP（命令层）。
- 明确不支持：resources / prompts / sampling / tasks，以及自动远程暴露。

### 推荐本地验证命令

```bash
npm run test:mcp
```

该命令会聚合 MCP runtime/bridge/domain/component/CT 与 Rust HTTP/E2E/parity 核心验证。

### Launch VS Code 工作流

MCP Server 面板提供“启动 VS Code”：选择一个已有本地目录，检查配置预览，确认后配置并打开 Stable Visual Studio Code。首次启动会先绑定可用的 loopback 端口，再将实际端口和令牌保存到用户设置；以后重启应用并启动 MCP 服务时复用该端点。

新工作区默认写入根目录 `.mcp.json`，使用可移植格式 `mcpServers`。已有 `.mcp.json` 时优先使用；只有 `.vscode/mcp.json` 时继续使用原文件的 `servers` 格式，避免自动迁移或重复创建。根目录配置与旧文件中的 `sp-mcp` 或 `StatsPlayground` 并存时先拒绝配置，请通过 VS Code 完成迁移或解决重复定义。预览和结果显示实际使用的相对文件路径。两种格式都仅插入或经确认替换 `sp-mcp`；单个旧 `StatsPlayground` 条目经确认后原位改名为 `sp-mcp`。同一文件中两个名称并存时拒绝配置，需先解决冲突。MCP 握手名称同样为 `sp-mcp`，现有 `statsplayground_*` 工具名称保持兼容。其他服务器、`inputs`、未知属性和无关注释保留。文件包含本地 Bearer 凭据，请勿分享或提交。Git 已跟踪该文件时拒绝写入；未跟踪文件通过 Git 解析的本地 `info/exclude` 保护，不修改仓库 `.gitignore`。在 Git linked worktree 中，Git 的 `info/exclude` 可能位于共享 Git 元数据目录，排除规则以仓库根为基准。

后端计划仅在内存中保留五分钟，使用一次后失效；文件、目录、Git 跟踪状态或 MCP 设置发生变化后需要重新选择目录。配置成功但编辑器缺失或启动失败时，配置保留，并提示在 Stable VS Code 中手动打开所选目录。此操作不安装 VS Code，不支持 Insiders、远程目录、WSL、Dev Containers，也不创建 VS Code Chat 会话。

平台发现规则：macOS 检查系统和用户 Applications 下的 Stable 应用；Windows 检查用户和 Program Files 安装目录及 PATH 中的可执行文件；Linux 检查 PATH 中的 Stable `code` 可执行文件。命令参数直接传给进程，不经过 shell。

配置格式依据：[VS Code MCP configuration reference](https://code.visualstudio.com/docs/agents/reference/mcp-configuration)、[Migrate Copilot customizations](https://code.visualstudio.com/docs/agent-customization/migrate-customizations)。

## Built-in AI skills

The Skills page lists SP MCP Guide and Distribution Analyze under Build-in. Their source files live in `built-in-skills/` and are bundled into the app; the page and Launch VS Code publish the same content. The guide documents all current MCP tools with contract-checked examples. Distribution Analyze uses user-provided data and writes interpretations from returned statistical evidence.

Launch VS Code synchronizes these skill folders into the selected workspace's `.github/skills/` before opening the editor. `.github/skills/.sp-built-in.json` records the hashes of files published by the app. Subsequent launches update unmodified managed files and preserve unrelated skills. If a managed file contains user edits, launching stops with its relative path so the user can back it up or move it. The preview lists the skill files that will be synchronized. Skill files contain no MCP credentials; the generated MCP configuration retains its separate credential protection.

## 大型项目原生持久化（默认 v5）

普通开发、发行和 portable 构建默认启用 `project-v5`。显式兼容构建可用
`--no-default-features` 关闭 v5；常规构建不应传入此参数。v5 项目
自动保存增量更改；Ctrl+S 等待已接受的更改完成持久化。状态栏显示等待、
保存中、已保存或失败；失败时可以重试。只读项目不执行自动写入。旧格式
通过显式转换生成新文件，原文件保留。Save As 是显式创建项目副本的操作。

项目回归入口包含协调器、目录、生命周期、文档与表格适配器，以及实际原生
数据库进程和界面检查；缺少原生测试程序时会失败，不会跳过。测试需要支持
`node:sqlite` 的 Node.js（当前验证使用 Node.js 24）：

```sh
cargo build --manifest-path src-tauri/Cargo.toml --features perf-harness --example project_persistence_contract
STATSPG_PERSISTENCE_HARNESS="$PWD/src-tauri/target/debug/examples/project_persistence_contract" npm run test:project-persistence
```

设置了 `CARGO_TARGET_DIR` 时，将上述可执行文件路径指向该目录；Windows
可执行文件带 `.exe` 后缀。Rust 回归、性能采集与平台验收分别执行，不能用
界面模拟测试替代真实数据库或原生窗口验收。当前原生窗口和缓存校准证据来自
macOS；尚未据此声明 Windows/Linux 的 v5 发布支持。性能采集方法与限制见
[性能说明](performance.md)。

### 表中心项目目录

原生目录使用对象的逻辑名称，不添加内部文件扩展名。Graph、Graph Builder-new、Analysis 和 Tabulate 位于所属表下。Transform 的所有输入、输出及派生链用括号呈现为一个关联组；Join 的输入表只显示一次。移动任意成员或表下对象、复制、项目对象导出均覆盖完整关联组。新建文件夹后可立即改名并拖入整组，也可拖回根目录。文件夹删除将内容提升到父目录，保留表与关联。

删除遵循向下依赖：A → B → C 删除 B 会删除 B、C 及其表下内容，保留 A；共享输入 Join 的另一输入不会被反向删除。确认框列出实际删除范围。表下对象可独立删除；Transform 不可单独移除来拆分关联组。关联组复制与原生 `.spprj` 导入创建独立对象及绑定，可以整体撤销。CSV/SQLite 等数据交换导出保留其原有含义，链接组的项目对象转移使用原生组导出。
