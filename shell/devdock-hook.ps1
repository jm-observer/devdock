# devdock PowerShell hook（归属：history 子任务）
# 职责：① 每条命令连同 cwd 追加写入 %LOCALAPPDATA%\devdock\history.jsonl
#      ② prompt 里输出 OSC 7 / OSC 9;9 上报当前目录（终端据此解析相对路径）
# 必须幂等：被 $PROFILE 和 devdock 终端各 dot-source 一次也不能重复挂钩。
