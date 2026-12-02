# devdock 待办

## 需求

### 以管理员身份运行终端（2026-12-02 提出）

难点：Windows 上**非提权进程起不了提权的 ConPTY 子进程**（UAC 提权会新开控制台，ConPTY 接不上），
所以不能简单地在 `term_spawn` 里加个 runas。可选路线，待定：

| 路线 | 做法 | 代价 |
|---|---|---|
| A. 整个 devdock 以管理员启动 | 所有终端都是管理员 | 最简单；但 devdock 里所有终端都提权，拖拽文件进窗口等 UIPI 行为会变 |
| B. 外开提权窗口 | 右键标签 / 项目 →「以管理员打开」，`Start-Process pwsh -Verb RunAs -WorkingDirectory <项目>`（或 Windows Terminal） | 不在 devdock 里显示、不走 hook 的 cwd 上报（历史仍会记，前提是 profile 装了 hook） |
| C. 提权代理进程 | 首次需要时 UAC 拉起一个提权的 devdock-broker，由它持有 ConPTY，经命名管道把字节转给 devdock | 体验最好（标签内显示、带盾牌标记）；实现量最大，管道要做 ACL 防同用户其它进程冒用 |
| D. Windows 11 自带 `sudo`（inline 模式） | 终端里 `sudo <命令>` | 系统设置里要先开；能否在 ConPTY 里工作需实测；只是单条命令提权 |

## 联调发现（2026-12-02）

- **git worktree 也被当成独立项目**：`D:\git\devdock-worktrees\*` 五个 worktree 都列出来了。可考虑识别
  `.git` 是文件（worktree / submodule）时标注出来或归到主仓下。
- **`ls` 输出里的裸文件名点不了**：PowerShell 的 `ls target\debug` 只打印 `devdock.exe`，路径在上方
  「目录: D:\...」那一行。可以让 links 认出这个表头，把它下面的裸文件名按该目录解析。
- **前端重载后 PTY 没回收**：开发时热更新整页重载，旧终端标签消失但 Rust 侧的 pwsh 还活着（直到应用退出才
  `kill_all`）。正式版不会重载页面，影响小；可在前端加载时调一次「清理无主会话」。
- `code -g` 跳行未实测（本机没装 VS Code）；中文输入法打字未实测；往真实 `$PROFILE` 安装 hook 未实测。
