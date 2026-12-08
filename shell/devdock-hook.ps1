# devdock PowerShell hook（归属：history 子任务；契约见 docs/design.md §history）
# 职责：① 每条命令连同 cwd 追加写入 %LOCALAPPDATA%\devdock\history.jsonl
#      ② prompt 里输出 OSC 7 / OSC 9;9 上报当前目录（终端据此解析相对路径）
#      ③ 控制台输出编码设为 UTF-8（中文路径 / 输出不乱码）
# 必须幂等：被 $PROFILE 和 devdock 终端各 dot-source 一次也不能重复挂钩。
# 兼容 pwsh 7 与 Windows PowerShell 5.1；任何异常都吞掉，绝不能打断用户输入。
#
# 环境变量 DEVDOCK_HISTORY_FILE 可覆盖写入位置（测试用；Rust 侧 history_file() 同样认它）。

# 主体放进子作用域：dot-source 时不往调用方作用域漏临时变量；对外只有 global: 前缀的函数 / 变量
& {
    if (-not $global:__devdockHook) {
        $global:__devdockHook = @{ Encoding = $false; History = $false; Prompt = $false }
    }

    # ---------- ③ UTF-8 ----------
    if (-not $global:__devdockHook.Encoding) {
        try {
            $__dd_utf8 = [System.Text.UTF8Encoding]::new($false)
            [Console]::OutputEncoding = $__dd_utf8
            $global:OutputEncoding = $__dd_utf8
        } catch { }
        $global:__devdockHook.Encoding = $true
    }

    # ---------- ① 命令历史 ----------
    function global:__devdock_HistoryFile {
        if ($env:DEVDOCK_HISTORY_FILE) { return $env:DEVDOCK_HISTORY_FILE }
        $base = $env:LOCALAPPDATA
        if (-not $base) { $base = [Environment]::GetFolderPath('LocalApplicationData') }
        return (Join-Path (Join-Path $base 'devdock') 'history.jsonl')
    }

    # 当前目录的文件系统路径；不在文件系统 provider（如 HKLM:\）时返回 $null
    function global:__devdock_Cwd {
        $loc = $ExecutionContext.SessionState.Path.CurrentLocation
        if ($loc.Provider.Name -ne 'FileSystem') { return $null }
        return $loc.ProviderPath
    }

    # 整行一次写入；跨进程用命名互斥量串行化「定位到末尾 + 写」，避免并发追加互相覆盖
    function global:__devdock_AppendLine([string]$Line) {
        $path = __devdock_HistoryFile
        $dir = [System.IO.Path]::GetDirectoryName($path)
        if ($dir -and -not [System.IO.Directory]::Exists($dir)) {
            [void][System.IO.Directory]::CreateDirectory($dir)
        }
        $bytes = [System.Text.UTF8Encoding]::new($false).GetBytes($Line + "`n")
        if (-not $global:__devdockHook.Mutex) {
            $global:__devdockHook.Mutex = [System.Threading.Mutex]::new($false, 'Local\devdock-history-jsonl')
        }
        $mutex = $global:__devdockHook.Mutex
        $locked = $false
        try {
            try { $locked = $mutex.WaitOne(2000) } catch [System.Threading.AbandonedMutexException] { $locked = $true }
            # 超时时跳过该条，避免与持锁进程并发写入
            if (-not $locked) { return }
            $fs = [System.IO.FileStream]::new($path, [System.IO.FileMode]::Append, [System.IO.FileAccess]::Write,
                [System.IO.FileShare]::ReadWrite -bor [System.IO.FileShare]::Delete)
            try { $fs.Write($bytes, 0, $bytes.Length) } finally { $fs.Dispose() }
        } finally {
            if ($locked) { $mutex.ReleaseMutex() }
        }
    }

    # 原 handler 的返回值是否表示「要持久化」：bool $true，或 AddToHistoryOption.MemoryAndFile
    function global:__devdock_ShouldPersist($Result) {
        if ($null -eq $Result) { return $false }
        if ($Result -is [bool]) { return $Result }
        return ($Result.ToString() -eq 'MemoryAndFile')
    }

    function global:__devdock_WriteEntry([long]$Ts, [string]$Cwd, [string]$Cmd) {
        if (-not $Cwd) { return }
        $entry = [ordered]@{ ts = $Ts; cwd = $Cwd; cmd = $Cmd }
        if ($env:DEVDOCK -eq '1') {
            $entry.runId = [Guid]::NewGuid().ToString('N')
            if ($env:DEVDOCK_PROJECT_PATH) { $entry.projectPath = $env:DEVDOCK_PROJECT_PATH }
        }
        __devdock_AppendLine ($entry | ConvertTo-Json -Compress)
        if ($entry.runId) {
            $global:__devdockHook.ActiveRun = $entry.runId
            # ConPTY 直接转发 OSC，屏幕文本按帧发送。先让输入行完成绘制。
            [System.Threading.Thread]::Sleep(35)
            [Console]::Write("$([char]27)]6973;$($entry.runId)$([char]7)")
        }
    }

    # PSReadLine 的 HistoryNoDuplicates（默认开）让「与上一条相同」的命令根本不进 AddToHistoryHandler，
    # 连跑 3 次 cargo make build 只会记第 1 次。prompt 里拿引擎自己的 Get-History（每次执行都记、不去重）
    # 对账：有新执行而 handler 没触发、命令又和上一条相同且上一条允许持久化 → 补记一条，
    # cwd 用上一次 prompt 时的目录（= 命令执行前的目录，与 handler 路径一致）。
    function global:__devdock_CatchUp {
        $st = $global:__devdockHook
        $h = Get-History -Count 1
        if ($h -and $h.Id -ne $st.LastHistoryId) {
            if ($env:DEVDOCK -ne '1' -and -not $st.HandlerFired -and $st.LastAllowed -and $h.CommandLine -ceq $st.LastLine) {
                $ts = [DateTimeOffset]::new($h.StartExecutionTime).ToUnixTimeMilliseconds()
                __devdock_WriteEntry $ts $st.PromptCwd $h.CommandLine
            }
            $st.LastHistoryId = $h.Id
        }
        $st.HandlerFired = $false
        $st.PromptCwd = __devdock_Cwd
    }

    # 已安装的用户配置可能先加载旧版 hook。升级内置终端的处理器时沿用原始用户设置。
    $__dd_capture = $env:DEVDOCK -eq '1'
    if (-not $global:__devdockHook.History -or ($__dd_capture -and -not $global:__devdockHook.CaptureHistory)) {
        if (-not (Get-Command Set-PSReadLineOption -ErrorAction SilentlyContinue)) {
            # 交互式宿主里 PSReadLine 可能尚未加载（如 -NoExit -Command 启动）；输入被重定向时不加载
            try {
                if (-not [Console]::IsInputRedirected) { Import-Module PSReadLine -ErrorAction Stop }
            } catch { }
        }
        if (Get-Command Set-PSReadLineOption -ErrorAction SilentlyContinue) {
            try {
                if ($env:DEVDOCK -eq '1') { Set-PSReadLineOption -HistoryNoDuplicates:$false }
                if (-not $global:__devdockHook.History) {
                    $global:__devdockHook.OrigHistoryHandler = (Get-PSReadLineOption).AddToHistoryHandler
                }
                Set-PSReadLineOption -AddToHistoryHandler {
                    param([string]$line)
                    $orig = $global:__devdockHook.OrigHistoryHandler
                    # 原 handler 的返回值原样交回 PSReadLine（语义不变）；没有原 handler 时等同于默认「加入」
                    $result = $true
                    if ($orig) {
                        try { $result = $orig.Invoke($line) } catch { $result = $true }
                    }
                    try {
                        $allowed = [bool]($line -and -not $line.StartsWith(' ') -and $line.Trim() -and (__devdock_ShouldPersist $result))
                        $global:__devdockHook.HandlerFired = $true
                        $global:__devdockHook.LastLine = $line
                        $global:__devdockHook.LastAllowed = $allowed
                        if ($allowed) {
                            __devdock_WriteEntry ([DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()) (__devdock_Cwd) $line
                        }
                    } catch { }
                    return $result
                }
                $global:__devdockHook.History = $true
                $global:__devdockHook.CaptureHistory = $__dd_capture
                $h = Get-History -Count 1
                $global:__devdockHook.LastHistoryId = if ($h) { $h.Id } else { $null }
                $global:__devdockHook.PromptCwd = __devdock_Cwd
            } catch { }
        }
    }

    # ---------- ② prompt：OSC 7 + OSC 9;9 ----------
    function global:__devdock_Osc([string]$Path) {
        $esc = [char]27
        $st = "$esc\"
        # OSC 7：file://<host>/<D:/path>，各段按 RFC 3986 百分号编码（中文 / 空格 / # 等）
        if ($Path.StartsWith('\\')) {
            # UNC：\\server\share\x → file://server/share/x
            $parts = $Path.TrimStart('\').Split('\') | Where-Object { $_ -ne '' }
            $uriHost = $parts[0]
            $rest = ($parts | Select-Object -Skip 1 | ForEach-Object { [Uri]::EscapeDataString($_) }) -join '/'
            $uri = "file://$uriHost/$rest"
        } else {
            $parts = $Path.Split('\') | Where-Object { $_ -ne '' }
            $drive = $parts[0]  # 形如 D:，冒号不编码
            $rest = ($parts | Select-Object -Skip 1 | ForEach-Object { [Uri]::EscapeDataString($_) }) -join '/'
            $uri = "file://$($env:COMPUTERNAME)/$drive/$rest"
        }
        return "$esc]7;$uri$st$esc]9;9;`"$Path`"$st"
    }

    if (-not $global:__devdockHook.Prompt -or ($__dd_capture -and -not $global:__devdockHook.CapturePrompt)) {
        if (-not $global:__devdockHook.Prompt) { $global:__devdockHook.OrigPrompt = $function:prompt }
        function global:prompt {
            $__dd_code = $global:LASTEXITCODE
            $end = ''
            if ($global:__devdockHook.ActiveRun) {
                # 等输出帧提交后，再由宿主在提示符前写入结束标记。
                [System.Threading.Thread]::Sleep(35)
                $end = "$([char]27)]6973;end$([char]7)"
                $global:__devdockHook.ActiveRun = $null
            }
            if ($global:__devdockHook.History) { try { __devdock_CatchUp } catch { } }
            $orig = $global:__devdockHook.OrigPrompt
            if ($orig) {
                $out = -join @(& $orig)
            } else {
                $out = "PS $($ExecutionContext.SessionState.Path.CurrentLocation)$('>' * ($NestedPromptLevel + 1)) "
            }
            $osc = ''
            try {
                $cwd = __devdock_Cwd
                if ($cwd) { $osc = __devdock_Osc $cwd }
            } catch { }
            $global:LASTEXITCODE = $__dd_code
            return "$end$osc$out"
        }
        $global:__devdockHook.Prompt = $true
        $global:__devdockHook.CapturePrompt = $__dd_capture
    }
}
