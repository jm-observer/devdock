//! Makefile.toml 解析：只取 `[tasks.<name>]` 的展示用字段，不解释 command/script/args。

use std::collections::BTreeMap;

use anyhow::{Context, Result};
use serde::Deserialize;
use toml::Spanned;

/// 文件里的一个任务（已剔除 private）。顺序 = 在文件里出现的先后。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskDef {
    pub name: String,
    pub description: Option<String>,
    pub category: Option<String>,
    pub alias_of: Option<String>,
    /// 任务在文件里的原文，见 `source.rs`
    pub source: String,
    pub source_line: usize,
}

#[derive(Deserialize)]
struct MakefileRaw {
    #[serde(default)]
    tasks: BTreeMap<String, Spanned<toml::Value>>,
}

/// 解析 Makefile.toml 文本。
///
/// - `toml` 未开 `preserve_order`，表是 BTreeMap（按名字排序），所以用 `Spanned` 记下每个任务在
///   源文件里的位置来恢复文件内顺序——这样不必为此改共享的 Cargo.toml。
/// - 字段类型不对（如 `private = "yes"`）一律按缺省处理，不让一个怪字段拖垮整份列表。
/// - 别名：cargo-make 在 Windows 上 `windows_alias` 优先于 `alias`，这里照此取。
pub fn parse_makefile(text: &str) -> Result<Vec<TaskDef>> {
    let raw: MakefileRaw = toml::from_str(text).context("Makefile.toml 不是合法的 TOML")?;
    let index = super::source::SourceIndex::new(text);

    let mut tasks: Vec<(usize, TaskDef)> = Vec::new();
    for (name, spanned) in raw.tasks {
        let pos = spanned.span().start;
        let value = spanned.into_inner();
        let Some(table) = value.as_table() else {
            // `[tasks] foo = 1` 这种不是任务定义，跳过
            continue;
        };
        let str_field = |key: &str| {
            table
                .get(key)
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
        };
        if table.get("private").and_then(|v| v.as_bool()) == Some(true) {
            continue;
        }
        tasks.push((
            pos,
            TaskDef {
                description: str_field("description"),
                category: str_field("category"),
                alias_of: str_field("windows_alias").or_else(|| str_field("alias")),
                source: index.task_source(&name),
                source_line: 1 + text.as_bytes()[..pos]
                    .iter()
                    .filter(|&&b| b == b'\n')
                    .count(),
                name,
            },
        ));
    }
    tasks.sort_by_key(|(pos, _)| *pos);
    Ok(tasks.into_iter().map(|(_, t)| t).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(v: &[TaskDef]) -> Vec<&str> {
        v.iter().map(|t| t.name.as_str()).collect()
    }

    #[test]
    fn keeps_file_order_not_alphabetical() {
        let text = r#"
[tasks.zeta]
description = "z"

[tasks.alpha]
command = "cargo"

[tasks.mid]
script = "echo"
"#;
        let v = parse_makefile(text).unwrap();
        assert_eq!(names(&v), ["zeta", "alpha", "mid"]);
        assert_eq!(
            v.iter().map(|t| t.source_line).collect::<Vec<_>>(),
            [2, 5, 8]
        );
    }

    #[test]
    fn fields_alias_private_category_and_missing_description() {
        let text = r#"
[config]
skip_core_tasks = true

[env]
FOO = "1"

[tasks.default]
alias = "game"

[tasks.build-game]
private = true
command = "cargo"

[tasks.game]
description = "主游戏"
category = "play"
dependencies = ["build-game"]

[tasks.plain]
command = "cargo"
args = ["build"]

[tasks.not-private]
private = false

[tasks.win]
alias = "linux-thing"
windows_alias = "win-thing"

[tasks.weird]
private = "yes"
description = "   "
category = 3
"#;
        let v = parse_makefile(text).unwrap();
        assert_eq!(
            names(&v),
            ["default", "game", "plain", "not-private", "win", "weird"]
        );

        let default = &v[0];
        assert_eq!(default.alias_of.as_deref(), Some("game"));
        assert_eq!(default.description, None);

        let game = &v[1];
        assert_eq!(game.description.as_deref(), Some("主游戏"));
        assert_eq!(game.category.as_deref(), Some("play"));
        assert_eq!(game.alias_of, None);

        let plain = &v[2];
        assert_eq!(plain.description, None);
        assert_eq!(plain.category, None);

        assert_eq!(v[4].alias_of.as_deref(), Some("win-thing"));

        let weird = &v[5];
        assert_eq!(weird.description, None, "空白描述当作没有");
        assert_eq!(weird.category, None, "非字符串 category 忽略");
    }

    #[test]
    fn inline_tasks_table_and_quoted_names() {
        let text = r#"
[tasks]
b = { description = "inline b" }
"a.dotted" = { category = "c" }
"#;
        let v = parse_makefile(text).unwrap();
        assert_eq!(names(&v), ["b", "a.dotted"]);
        assert_eq!((v[0].source_line, v[1].source_line), (3, 4));
        assert_eq!(v[0].description.as_deref(), Some("inline b"));
    }

    #[test]
    fn no_tasks_section_is_empty() {
        assert!(parse_makefile("[env]\nA = \"1\"\n").unwrap().is_empty());
        assert!(parse_makefile("").unwrap().is_empty());
    }

    #[test]
    fn invalid_toml_is_error_with_reason() {
        let err = parse_makefile("[tasks.x\ndescription = 1").unwrap_err();
        let msg = format!("{err:#}");
        assert!(msg.contains("Makefile.toml"), "{msg}");
    }
}
