//! 按行从 Makefile.toml 原文里切出某个任务的源码（保留注释与原格式，不经 toml 重新序列化）。
//!
//! 规则：
//! - 从 `[tasks.<name>]` 表头开始，到下一个**不属于** `[tasks.<name>.…]` 子表的表头为止；
//! - 表头上方紧挨着的连续注释行（中间无空行）算这个任务的；
//! - 反过来，下一个表头紧挨着的注释块归下一个表头，不留在本任务末尾；
//! - 末尾空行去掉；末尾被空行隔开的注释块（多是下一段的分隔标题）也去掉。
//! - 多行字符串（`'''` / `"""`）里出现的 `[...]` 行不当表头。
//! - `[tasks] name = { ... }` 这种内联写法退回到那一行本身。

#[derive(Debug)]
struct Line<'a> {
    text: &'a str,
    /// 这一行开头时处于多行字符串内部
    in_string: bool,
    /// 是表头时为其键路径（`[tasks."a.b".windows]` → `["tasks", "a.b", "windows"]`）
    header: Option<Vec<String>>,
}

impl Line<'_> {
    fn is_blank(&self) -> bool {
        !self.in_string && self.text.trim().is_empty()
    }
    fn is_comment(&self) -> bool {
        !self.in_string && self.text.trim_start().starts_with('#')
    }
}

/// 一份文件切好行，供逐个任务取原文。
pub struct SourceIndex<'a> {
    lines: Vec<Line<'a>>,
}

impl<'a> SourceIndex<'a> {
    pub fn new(text: &'a str) -> Self {
        let mut lines = Vec::new();
        let mut open: Option<&'static str> = None;
        for text in text.lines() {
            let in_string = open.is_some();
            let header = if in_string { None } else { parse_header(text) };
            open = advance_multiline(text, open);
            lines.push(Line {
                text,
                in_string,
                header,
            });
        }
        Self { lines }
    }

    /// 任务 `name` 的原文；找不到返回空串。
    pub fn task_source(&self, name: &str) -> String {
        match self.header_range(name).or_else(|| self.inline_range(name)) {
            Some((s, e)) => self.lines[s..e]
                .iter()
                .map(|l| l.text)
                .collect::<Vec<_>>()
                .join("\n"),
            None => String::new(),
        }
    }

    fn header_range(&self, name: &str) -> Option<(usize, usize)> {
        let is_task = |h: &[String]| h.len() >= 2 && h[0] == "tasks" && h[1] == name;
        let head = self.lines.iter().position(|l| {
            l.header
                .as_deref()
                .is_some_and(|h| h.len() == 2 && is_task(h))
        })?;

        let start = self.comment_block_start(head);
        let mut end = self.lines.len();
        for (j, l) in self.lines.iter().enumerate().skip(head + 1) {
            if let Some(h) = &l.header {
                if !is_task(h) {
                    end = self.comment_block_start(j);
                    break;
                }
            }
        }
        Some((start, self.trim_tail(head + 1, end)))
    }

    /// `[tasks]` 段里的 `name = { ... }` 一行。
    fn inline_range(&self, name: &str) -> Option<(usize, usize)> {
        let mut in_tasks = false;
        for (i, l) in self.lines.iter().enumerate() {
            if let Some(h) = &l.header {
                in_tasks = h.len() == 1 && h[0] == "tasks";
                continue;
            }
            if !in_tasks || l.in_string {
                continue;
            }
            let Some((key, _)) = split_key_value(l.text) else {
                continue;
            };
            if parse_key_path(key).is_some_and(|k| k.len() == 1 && k[0] == name) {
                return Some((self.comment_block_start(i), i + 1));
            }
        }
        None
    }

    /// `idx` 行上方紧挨着的连续注释行的起点（没有则就是 `idx`）。
    fn comment_block_start(&self, idx: usize) -> usize {
        let mut s = idx;
        while s > 0 && self.lines[s - 1].is_comment() {
            s -= 1;
        }
        s
    }

    /// 去掉末尾空行，以及被空行隔开的末尾注释块；`floor` 之前的行不动。
    fn trim_tail(&self, floor: usize, mut end: usize) -> usize {
        loop {
            while end > floor && self.lines[end - 1].is_blank() {
                end -= 1;
            }
            let block = self.comment_block_start(end).max(floor);
            if block < end && block > floor && self.lines[block - 1].is_blank() {
                end = block;
                continue;
            }
            return end;
        }
    }
}

/// 处理完这一行后的多行字符串状态。只看 `'''` / `"""`，单行字符串里的引号不影响表头判断。
fn advance_multiline(line: &str, mut open: Option<&'static str>) -> Option<&'static str> {
    let mut rest = line;
    loop {
        match open {
            Some(delim) => match rest.find(delim) {
                Some(p) => {
                    rest = &rest[p + 3..];
                    open = None;
                }
                None => return open,
            },
            None => {
                // 注释后面的东西不算
                let code = strip_comment(rest);
                let next = ["'''", "\"\"\""]
                    .into_iter()
                    .filter_map(|d| code.find(d).map(|p| (p, d)))
                    .min_by_key(|(p, _)| *p);
                match next {
                    Some((p, d)) => {
                        rest = &code[p + 3..];
                        open = Some(d);
                    }
                    None => return None,
                }
            }
        }
    }
}

/// 粗略去掉行尾注释：只跳过单行 `"..."` / `'...'` 里的 `#`。
fn strip_comment(s: &str) -> &str {
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for (i, c) in s.char_indices() {
        match quote {
            Some('"') if escaped => escaped = false,
            Some('"') if c == '\\' => escaped = true,
            Some(q) if c == q => quote = None,
            Some(_) => {}
            None if c == '"' || c == '\'' => quote = Some(c),
            None if c == '#' => return &s[..i],
            None => {}
        }
    }
    s
}

/// `[a.b]` / `[[a.b]]`（后面可跟注释）→ 键路径；不是表头返回 None。
fn parse_header(line: &str) -> Option<Vec<String>> {
    let t = line.trim();
    let (inner, rest) = if let Some(r) = t.strip_prefix("[[") {
        let close = find_unquoted(r, "]]")?;
        (&r[..close], &r[close + 2..])
    } else {
        let r = t.strip_prefix('[')?;
        let close = find_unquoted(r, "]")?;
        (&r[..close], &r[close + 1..])
    };
    let rest = rest.trim_start();
    if !(rest.is_empty() || rest.starts_with('#')) {
        return None;
    }
    parse_key_path(inner)
}

/// 在引号外找 `pat` 的位置。
fn find_unquoted(s: &str, pat: &str) -> Option<usize> {
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for (i, c) in s.char_indices() {
        match quote {
            Some('"') if escaped => escaped = false,
            Some('"') if c == '\\' => escaped = true,
            Some(q) if c == q => quote = None,
            Some(_) => {}
            None if c == '"' || c == '\'' => quote = Some(c),
            None if s[i..].starts_with(pat) => return Some(i),
            None => {}
        }
    }
    None
}

/// `key = value` 拆出键部分（引号外的第一个 `=`）。
fn split_key_value(line: &str) -> Option<(&str, &str)> {
    let p = find_unquoted(line, "=")?;
    Some((&line[..p], &line[p + 1..]))
}

/// 点分键：`tasks . "a.b" . 'c'` → `["tasks", "a.b", "c"]`。裸键只允许 `A-Za-z0-9_-`。
fn parse_key_path(s: &str) -> Option<Vec<String>> {
    let mut parts = Vec::new();
    let mut chars = s.trim().chars().peekable();
    loop {
        while chars.peek().is_some_and(|c| c.is_whitespace()) {
            chars.next();
        }
        let part = match chars.peek()? {
            '"' => {
                chars.next();
                let mut out = String::new();
                loop {
                    match chars.next()? {
                        '"' => break,
                        '\\' => match chars.next()? {
                            'n' => out.push('\n'),
                            't' => out.push('\t'),
                            c => out.push(c),
                        },
                        c => out.push(c),
                    }
                }
                out
            }
            '\'' => {
                chars.next();
                let mut out = String::new();
                loop {
                    match chars.next()? {
                        '\'' => break,
                        c => out.push(c),
                    }
                }
                out
            }
            _ => {
                let mut out = String::new();
                while let Some(&c) = chars.peek() {
                    if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                        out.push(c);
                        chars.next();
                    } else {
                        break;
                    }
                }
                if out.is_empty() {
                    return None;
                }
                out
            }
        };
        parts.push(part);
        while chars.peek().is_some_and(|c| c.is_whitespace()) {
            chars.next();
        }
        match chars.next() {
            None => return Some(parts),
            Some('.') => continue,
            Some(_) => return None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn src(text: &str, name: &str) -> String {
        SourceIndex::new(text).task_source(name)
    }

    const FILE: &str = r#"[config]
skip_core_tasks = true

# ── 分隔标题 ──

# a 的说明第一行
# a 的说明第二行
[tasks.a]
description = "A"
command = "cargo"
# 体内注释留着

# 子表上方的注释，子表属于 a 所以一并带上
[tasks.a.windows]
command = "cargo.exe"

[tasks.ab]
alias = "a"
[tasks."quoted.name"]
description = "引号名"

# ── 第二段 ──

[ tasks . "spaced" ]   # 表头后的注释
script = '''
[not.a.header]
echo hi
'''
args = [
  "x",
]

# 紧贴下一个任务的注释
[tasks.last]
description = "最后一个"
script = """
[tasks.fake]
"""


"#;

    #[test]
    fn comment_attaches_and_subtable_included() {
        let s = src(FILE, "a");
        assert!(
            s.starts_with("# a 的说明第一行\n# a 的说明第二行\n[tasks.a]\n"),
            "{s}"
        );
        assert!(s.contains("# 体内注释留着"), "{s}");
        assert!(
            s.contains("# 子表上方的注释，子表属于 a 所以一并带上\n[tasks.a.windows]\ncommand = \"cargo.exe\""),
            "{s}"
        );
        assert!(
            s.ends_with("command = \"cargo.exe\""),
            "末尾空行要去掉：{s:?}"
        );
        assert!(!s.contains("分隔标题"), "{s}");
    }

    #[test]
    fn prefix_name_does_not_swallow_neighbour() {
        // `ab` 与 `a` 的子表无关；`a` 也不会因前缀把 `ab` 吞进去
        assert_eq!(src(FILE, "ab"), "[tasks.ab]\nalias = \"a\"");
        assert!(!src(FILE, "a").contains("[tasks.ab]"));
    }

    #[test]
    fn quoted_names_and_trailing_separator_trimmed() {
        assert_eq!(
            src(FILE, "quoted.name"),
            "[tasks.\"quoted.name\"]\ndescription = \"引号名\"",
            "末尾被空行隔开的分隔标题不算本任务"
        );
    }

    #[test]
    fn multiline_strings_are_not_headers_and_next_comment_goes_to_next() {
        let s = src(FILE, "spaced");
        assert!(s.starts_with("[ tasks . \"spaced\" ]"), "{s}");
        assert!(s.contains("[not.a.header]\necho hi\n'''"), "{s}");
        assert!(s.ends_with("  \"x\",\n]"), "{s:?}");
        assert!(!s.contains("紧贴下一个任务"), "{s}");
    }

    #[test]
    fn last_task_runs_to_eof_without_trailing_blanks() {
        let s = src(FILE, "last");
        assert!(s.starts_with("# 紧贴下一个任务的注释\n[tasks.last]"), "{s}");
        assert!(s.ends_with("[tasks.fake]\n\"\"\""), "{s:?}");
        assert_eq!(src(FILE, "fake"), "", "多行字符串里的假表头不是任务");
    }

    #[test]
    fn crlf_and_inline_tasks() {
        let text = "# c\r\n[tasks.x]\r\ncommand = \"a\"\r\n\r\n[tasks]\r\n# inline\r\ny = { description = \"d\" }\r\n";
        assert_eq!(src(text, "x"), "# c\n[tasks.x]\ncommand = \"a\"");
        assert_eq!(src(text, "y"), "# inline\ny = { description = \"d\" }");
        assert_eq!(src(text, "nope"), "");
    }

    #[test]
    fn header_parsing() {
        assert_eq!(
            parse_header("[tasks.a]"),
            Some(vec!["tasks".into(), "a".into()])
        );
        assert_eq!(
            parse_header("[[tasks.'x.y'.z]] # c"),
            Some(vec!["tasks".into(), "x.y".into(), "z".into()])
        );
        assert_eq!(parse_header("[\"x\"],"), None, "数组元素行不是表头");
        assert_eq!(parse_header("x = [1]"), None);
    }
}
