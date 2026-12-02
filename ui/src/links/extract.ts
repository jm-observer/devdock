// 归属：links 子任务。从一行终端文本里找「像路径」的候选（纯函数，不碰 xterm / IPC）。
//
// 取舍：
//   - 这里只负责「宽进」，是否真的是路径由 Rust 侧 links_resolve 做存在性校验兜底。
//     所以 `a/b`、`2026/12/02`、`1/2` 这类会被当作候选也没关系——不存在就不加下划线。
//     唯一的预过滤是「每一段都是纯数字」（日期 / 比例），省一次 IPC，不影响正确性。
//   - URL（`scheme://...`）整段排除，免得 `//host/path` 被当成相对路径。
//   - 路径里**不允许空格**：终端输出里无法区分 `Program Files` 和两个词，硬猜误伤更多。
//     带空格的路径基本只出现在引号里，留待以后按引号整体匹配。
//   - 括号、逗号、分号、引号、反引号、中文全角标点都视为边界，
//     这样 `Compiling x (D:\git\x)`、`` `target\debug\x.exe` ``、`见 D:\资料\a.md，` 都能干净切出来。

export interface Candidate {
  /** 交给 links_resolve 的完整文本（含 `:行:列` / `(行,列)` 后缀） */
  text: string;
  /** 在原字符串里的 UTF-16 起点（含） */
  start: number;
  /** UTF-16 终点（不含） */
  end: number;
}

// 路径段允许的字符：排除空白、Windows 非法字符、以及常见的边界标点（含中文全角）。
const SEG = String.raw`[^\s"'\x60<>|*?:;,()\[\]{}\\/，。；：！？（）【】「」『』、《》“”‘’]`;
const SEP = String.raw`[\\/]`;

// 前缀：盘符绝对路径 | ./ ../ | / \ 开头 | 无前缀
// 主体：段 (分隔符 段)*，允许以分隔符结尾（目录）
// 后缀：:行[:列] | (行[,列])
const CANDIDATE_RE = new RegExp(
  String.raw`(?<![\w.\\/:])` +
    String.raw`(?<drive>[A-Za-z]:${SEP})?` +
    String.raw`(?<lead>\.{1,2}${SEP}|${SEP})?` +
    String.raw`(?<body>${SEG}+(?:${SEP}${SEG}+)*${SEP}?)` +
    String.raw`(?<suffix>:\d+(?::\d+)?|\(\d+(?:,\s*\d+)?\))?`,
  "gu",
);

const URL_RE = /\b[a-zA-Z][\w+.-]*:\/\/\S+/g;

// 行尾常见的「句末标点」，不属于路径
const TRAILING_PUNCT = /[.~!]+$/;

export function extractCandidates(line: string): Candidate[] {
  const urlRanges: [number, number][] = [];
  for (const m of line.matchAll(URL_RE)) {
    urlRanges.push([m.index!, m.index! + m[0].length]);
  }
  const inUrl = (s: number, e: number) => urlRanges.some(([a, b]) => s < b && e > a);

  const out: Candidate[] = [];
  for (const m of line.matchAll(CANDIDATE_RE)) {
    const g = m.groups!;
    const drive = g.drive ?? "";
    const lead = g.lead ?? "";
    const suffix = g.suffix ?? "";
    const start = m.index!;

    // 句末的 `.` / `!`：只在没有行号后缀时剥（有后缀时正则已在后缀处截断）
    let body = g.body;
    if (!suffix) body = body.replace(TRAILING_PUNCT, "");
    if (!body) continue;

    const pathPart = drive + lead + body;
    const hasSep = /[\\/]/.test(pathPart);
    const hasExt = /[^.\\/]\.[A-Za-z0-9_]+$/.test(body);

    // 判定：有盘符 / 有分隔符 / 「文件名.扩展名 + 行号后缀」（rustc 的 `--> main.rs:3:5`）
    if (!drive && !hasSep && !(suffix && hasExt)) continue;

    // 每段都是纯数字：日期 / 比例，不可能是要点的路径（省一次 IPC）
    const segs = pathPart.split(/[\\/]/).filter(Boolean);
    if (!drive && segs.length > 0 && segs.every((s) => /^[\d.]+$/.test(s))) continue;

    const text = pathPart + suffix;
    const end = start + text.length;
    if (inUrl(start, end)) continue;
    out.push({ text, start, end });
  }
  return out;
}
