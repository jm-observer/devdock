# devdock

devdock 是一个 Windows 桌面开发工具，把项目文件、cargo-make 任务、PowerShell 历史和终端放在同一个窗口里。

## 使用

1. 在左栏添加扫描根目录（例如 `D:\git`），自动发现包含 `Cargo.toml`、`Makefile.toml` 或 `.git` 的项目，也可以手动添加单个项目。
2. 单击项目切换当前项目，双击项目展开或收起文件树。单击文件夹展开或收起子目录，双击文件在右侧打开。文件搜索结果和「最近打开」也支持双击打开。用键盘聚焦文件后，按 Enter 或空格同样可以打开。
3. 在中栏单击 cargo-make 任务或 PowerShell 历史命令查看详情，双击在该项目的新终端标签里运行。右键单击任务，再选择「定位到文件」，可以跳到 `Makefile.toml` 里的任务定义。
4. 在右侧阅读文本文件。Markdown 支持预览和源码切换，预览可显示 Mermaid 图表。

内置终端会记录 PowerShell 命令。要把外部 PowerShell 会话的命令也纳入项目历史，可以在界面中安装 PowerShell hook。

## 本地开发

需要 Windows、Rust 和 Cargo、MSVC C++ 构建工具、WebView2、Node.js 和 npm。安装 Tauri CLI 和 cargo-make 后，在仓库根目录执行下列命令。

```powershell
cargo install tauri-cli --version "^2" --locked
cargo install cargo-make --locked
npm --prefix ui ci
cargo make dev
```

| 命令 | 用途 |
| --- | --- |
| `npm --prefix ui test` | 运行前端测试 |
| `cargo test` | 运行 Rust 测试 |
| `cargo make build` | 构建 release 可执行文件 |
| `cargo make package` | 生成 Windows NSIS 安装程序 |

## 本地数据

- 项目列表配置保存在 `%APPDATA%\devdock\projects.json`。
- 命令历史保存在 `%LOCALAPPDATA%\devdock\history.jsonl`，内置终端的命令输出保存在同目录的 `logs\` 下。
