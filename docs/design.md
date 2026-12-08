# devdock 一期设计与模块契约

按项目组织的「命令入口 + 终端」桌面程序（二期再加 markdown 文档查看）。
技术栈：Tauri 2 + React 18 + Vite + Tailwind 3 + xterm.js；Rust 侧 portable-pty（ConPTY）。

## 界面（上下分栏，中间横条可拖动）

**上半部分三列：**

| 项目 | 命令 | 内容区 |
|---|---|---|
| 扫描根目录 / 手动添加；按最近修改倒序 | 上：cargo-make 任务；下：本项目 PowerShell 历史；各按最近执行倒序；**单击 = 在内容区查看，双击 = 在新终端标签执行** | 选中项的内容：任务在 Makefile.toml 里的原文（`CargoTask.source`）/ 历史命令详情；**二期在这里看 Markdown** |

cargo-make 任务的右键菜单提供“定位到文件”，使用任务定义的行号（`CargoTask.sourceLine`，从 1 开始）在右侧内容区打开完整的 `Makefile.toml` 并高亮定义行。单击项目切换当前项目，双击项目展开或收起文件树。项目列表每分钟重新扫描一次。搜索按钮按文件名、相对路径或绝对路径搜索列表中的项目，选中结果后切换到所属项目、展开父目录、高亮文件并在右侧预览。

命令列可切换到“所有项目 PowerShell”，按执行时间显示最近的命令。点击执行中的记录会选中对应项目和终端标签。右侧显示内置终端保存的输出，可以点击输出里的文件路径，也可以在资源管理器中定位原始日志。

**下半部分：终端**，每项目多标签；切项目不杀进程；输出里路径可点。

底栏：活动终端的 cwd + git 分支。

## 模块归属（并行开发时只改自己的文件）

| 模块 | Rust | 前端 | 其它 |
|---|---|---|---|
| projects | `src/projects/` | — | — |
| tasks | `src/tasks/` | — | — |
| history | `src/history/` | — | `shell/devdock-hook.ps1` |
| terminal | `src/terminal/` | `ui/src/terminal/` | — |
| links | `src/links/` | `ui/src/links/` | — |
| 集成（主会话） | `src/main.rs` | `ui/src/App.tsx`、`ui/src/panels/` | — |

共享文件：`src/model.rs` ⇄ `ui/src/api/types.ts`（线格式，两边逐字段一致）、`ui/src/api/index.ts`
（invoke 包装）、`Cargo.toml`、`ui/package.json`。**骨架已预先放好全部预期依赖与命令注册**；
确需改共享文件时只做最小追加，并在交付说明里列出来，方便合并。

命令名、参数、返回类型以骨架里的签名为准，不要改名。时间一律 Unix 毫秒。
Tauri 命令返回 `Result<T, String>`，库内部用 `anyhow`。

## projects

- 配置：`%APPDATA%\devdock\projects.json` = `ProjectsConfig { roots, manual, hidden }`。
- **识别**：目录下有 `Cargo.toml` → `cargo`；否则有 `Makefile.toml` → `cargo_make`；否则有 `.git` → `git`。
  **命中即不再往下钻**（toolkit 的 `crates/*/Cargo.toml` 不算独立项目）。跳过 `target`、`node_modules`、
  `.git` 及点开头目录；深度上限 4。手动项目 kind = `manual`，不看特征。
- **最近修改**：git 仓库取 `max(最后一次 commit 时间, 未提交改动文件的 mtime)`
  （`git log -1 --format=%ct` + `git status --porcelain` 后 stat 那些文件）；非 git 目录扫文件 mtime
  （同样跳过上述目录，文件数上限防卡死）。多项目并行算。
- 路径规范化：绝对路径、反斜杠、去掉尾部分隔符、盘符大写；作为项目唯一键，与 history/terminal 一致。
- `projects_list` 可返回内存缓存；`projects_rescan` 强制重扫。

## tasks

- 用 `toml` 解析 `<project>/Makefile.toml` 的 `[tasks.<name>]`：取 `description`、`category`、`alias`、
  `private`。**`private = true` 的不返回**；不解释 `command`/`script`/`args`（执行一律交给
  `cargo make <name>`）。没有文件 → 空列表；解析失败 → Err 带原因。
- 执行时间：`history::entries_under(project)` 里匹配 `^cargo\s+make\s+(?:--\S+\s+)*<name>(\s|$)`（容忍
  `cargo make --profile x name` 这类前置参数），取最大 ts 与次数。别名任务单独统计它自己的名字。
- 排序：有 `last_run` 的倒序在前；其余保持文件内顺序。
- `source`：任务原文，按行切片（不重新序列化）：从 `[tasks.<name>]` 到下一个不属于 `[tasks.<name>.` 子表的表头，
  含表头上方紧挨的连续注释行，去掉末尾空行。内容区直接展示。

## history

- **hook**（`shell/devdock-hook.ps1`，幂等）：
  - `Set-PSReadLineOption -AddToHistoryHandler`：保留原有 handler 的返回值语义，另外把
    `{"ts":<ms>,"cwd":"<当前目录>","cmd":"<命令>"}` 追加一行到 `%LOCALAPPDATA%\devdock\history.jsonl`
    （UTF-8 无 BOM，多个 pwsh 并发追加要安全：用 FileShare.ReadWrite 打开、整行一次写入）。
    跳过空命令和以空格开头的命令（与 bash 习惯一致，便于不留痕）。
  - 包装 `prompt`：在原 prompt 输出前加 OSC 7（`ESC ]7;file://<host>/<D:/path> ESC \`）和
    OSC 9;9（`ESC ]9;9;"D:\path" ESC \`）。
  - 用一个全局变量防重复挂钩。
- **读取**：`entries_under(root)` = cwd 等于 root 或在 root 之下（按规范化路径前缀 + 分隔符边界判断，
  大小写不敏感）的全部记录。`history_list` 按命令文本合并（count、最大 ts、对应 cwd），倒序截断
  （默认 200）。JSONL 坏行跳过。文件不存在 → 空。
- 内置 PowerShell 的历史记录另带 `runId` 和 `projectPath`。ConPTY 捕获每次执行的输出，保存在历史文件同级的 `logs/<runId>.log`，单次最多 4 MiB。历史文件默认在 `%LOCALAPPDATA%\devdock`。
- `history_install_hook`：仅界面按钮触发；往 `$PROFILE`（CurrentUserCurrentHost，用
  `pwsh -NoProfile -Command $PROFILE` 取路径）追加 dot-source 行，加载
  `%LOCALAPPDATA%\devdock\shell\devdock-hook.ps1`。仍可用的旧版本 hook 也会被识别。
  `installed_in_profile` 按 profile 里是否含 hook 路径判断。

## terminal

- Rust：`portable-pty` 起 `pwsh.exe`（找不到则 `powershell.exe`），参数
  `-NoLogo -NoExit -Command ". '<history::hook_script_path()>'"`，cwd = 传入目录，环境变量加
  `DEVDOCK=1`。读线程把字节经 `Channel<TermEvent>` 推前端（攒批，别逐字节发）；进程退出发 `Exit`。
  `TermState` 持有 id → (writer, master, child)。
- 前端：`TerminalArea` 维护 `projectPath → 标签列表`，每标签一个 xterm（fit + webgl 插件，WebGL 失败回退）。
  `parser.registerOscHandler(7 / 9)` 解析 cwd，更新该终端的 cwd 并经 `onCwdChange` 上报活动终端。
  每个 xterm 创建后调用 `attachLinks(term, { getCwd, runInTerminal })`。
  `run(cmd)`：在当前项目下启动新终端，命令由 PowerShell 启动脚本执行。窗口尺寸变化 → fit → `term_resize`。
- **必须实测**：ConPTY 是否原样透传 OSC 7 / 9;9 / 8。不透传要写进交付说明（后续考虑随包带新版 conpty.dll）。
- 中文：pwsh 输出编码要是 UTF-8（hook 或启动参数里设 `[Console]::OutputEncoding`）。

## links

- 前端 `attachLinks`：`term.registerLinkProvider`。逐行（含 `isWrapped` 折行拼接）用正则找候选：
  Windows 绝对路径、`./` `../` 或含 `/`、`\` 的相对路径、rustc 的 `--> path:line:col`、`path:line[:col]`、
  `path(line,col)`。候选交 `api.linksResolve(cwd, candidates)` 校验，**只给存在的加下划线**；结果按
  (cwd, 文本) 缓存。列号换算用 xterm 的 buffer API，别按字节算（中文双宽）。
- 交互：Ctrl+左键 → executable：`ctx.runInTerminal("& '<path>'")`；dir：reveal；其它：open（带行号）。
  右键 → 菜单：运行（仅 executable）/ 打开 / 打开所在目录 / 复制路径。菜单可用原生 DOM 实现。
  从链接启动可执行文件时保留终端标签和输出，自动生成的 `& '<path>'` 不写入 PowerShell 历史。
- Rust：`links_resolve` 解析 `:line:col` / `(line,col)` 后缀，相对路径按 cwd 拼接，canonicalize 校验存在，
  按扩展名定 kind（exe/bat/cmd/ps1 → executable，md → markdown）。`links_reveal` = `explorer /select,<path>`
  （目录直接 `explorer <path>`）。`links_open`：有 line 且是源码 → `code -g <path>:<line>[:<col>]`
  （找不到 code 则退回默认程序）；否则默认程序打开。

## 验证

- `cargo test`（各模块单测：识别规则、mtime、Makefile 解析、JSONL 合并、路径解析）、`npm --prefix ui test`。
- `cargo tauri dev` 真机跑通自己负责的部分。
