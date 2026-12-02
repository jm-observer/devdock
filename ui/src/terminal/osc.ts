// 终端上报 cwd 的两种 OSC 序列解析（纯函数，单测见 osc.test.ts）。
//   OSC 7   ：ESC ] 7 ; file://<host>/<D:/path，URL 编码> ST
//   OSC 9;9 ：ESC ] 9 ; 9 ; "<D:\path>" ST   （ConEmu / Windows Terminal 约定）
// xterm 的 registerOscHandler(ident) 回调拿到的是 ident 之后、`;` 之后的部分：
//   OSC 7 → "file://host/D:/git"；OSC 9 → "9;\"D:\\git\""（OSC 9 还有别的子命令，如 4=进度）。

/**
 * 规范成项目键同款 Windows 形式：反斜杠、盘符大写、去尾部分隔符（盘根保留 `D:\`）。
 * 非 Windows 路径（`/home/x`，比如 WSL 里上报的）原样返回。
 */
export function normalizeWinPath(p: string): string {
  let s = p.trim();
  if (/^[A-Za-z]:([\\/]|$)/.test(s)) {
    s = s[0].toUpperCase() + s.slice(1);
    s = s.replace(/\//g, "\\").replace(/\\{2,}/g, "\\");
    s = s.replace(/\\+$/, "");
    if (s.length === 2) s += "\\";
    return s;
  }
  if (/^(\\\\|\/\/)[^\\/]/.test(s)) {
    // UNC：\\server\share\x
    s = "\\\\" + s.slice(2).replace(/\//g, "\\").replace(/\\{2,}/g, "\\");
    return s.replace(/\\+$/, "");
  }
  return s;
}

/** 解析 OSC 7 的负载（`file://host/D:/path`）。不是 file URL → null。 */
export function parseOsc7(data: string): string | null {
  const m = /^file:\/\/([^/]*)(\/.*)?$/i.exec(data.trim());
  if (!m) return null;
  let path = m[2] ?? "";
  if (!path) return null;
  try {
    path = decodeURIComponent(path);
  } catch {
    // 没编码且含裸 `%` 的路径：按原样用
  }
  if (/^\/[A-Za-z]:([\\/]|$)/.test(path)) {
    path = path.slice(1); // /D:/git → D:/git
  } else if (!path.startsWith("//")) {
    // 无盘符：POSIX 路径（如 WSL 里上报的 /home/x）原样返回。
    // host 一律忽略——不把 file://server/share 猜成 UNC，pwsh 的 hook 总带盘符。
    return path;
  }
  // 剩下 file:////server/share 这种 UNC 写法与带盘符的
  return normalizeWinPath(path);
}

/** 解析 OSC 9 的负载；只认 `9;<path>`（OSC 9;9），其它子命令返回 null 交给别的处理器。 */
export function parseOsc9(data: string): string | null {
  if (!data.startsWith("9;")) return null;
  let p = data.slice(2).trim();
  if (p.length >= 2 && p.startsWith('"') && p.endsWith('"')) p = p.slice(1, -1);
  if (!p) return null;
  return normalizeWinPath(p);
}

/** 标签标题用：路径最后一段（盘根返回 `D:`）。 */
export function baseName(p: string): string {
  const s = p.replace(/[\\/]+$/, "");
  const i = Math.max(s.lastIndexOf("\\"), s.lastIndexOf("/"));
  return i >= 0 ? s.slice(i + 1) || s : s;
}
