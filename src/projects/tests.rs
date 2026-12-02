use super::*;
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant, UNIX_EPOCH};

fn touch(p: &Path) {
    if let Some(d) = p.parent() {
        fs::create_dir_all(d).unwrap();
    }
    fs::write(p, "").unwrap();
}

fn mkgit(dir: &Path) {
    // 伪 .git 目录：只供识别 / 读分支，算 mtime 时 git 命令会失败从而退回扫文件
    fs::create_dir_all(dir.join(".git")).unwrap();
    fs::write(dir.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
}

fn norm(p: &Path) -> String {
    path::normalize(&p.to_string_lossy()).unwrap()
}

fn cfg_root(root: &Path) -> ProjectsConfig {
    ProjectsConfig {
        roots: vec![root.to_string_lossy().into_owned()],
        ..Default::default()
    }
}

fn names(list: &[Project]) -> Vec<String> {
    let mut v: Vec<String> = list.iter().map(|p| p.name.clone()).collect();
    v.sort();
    v
}

fn by_name<'a>(list: &'a [Project], name: &str) -> &'a Project {
    list.iter()
        .find(|p| p.name == name)
        .unwrap_or_else(|| panic!("缺 {name}"))
}

/// 造一棵典型的根目录：
/// - big/        Cargo.toml + .git + crates/a/Cargo.toml（嵌套只算外层）
/// - mk/         只有 Makefile.toml
/// - plain/      只有 .git
/// - group/deep/ 第 2 层的 Cargo 项目
/// - nothing/    无特征
/// - .hidden/x/  点开头目录（跳过）
/// - node_modules/pkg/、target/foo/ （跳过）
/// - a/b/c/d/e/  第 5 层（超深度）
/// - a/b/c/d4/   第 4 层（刚好够得着）
fn fixture() -> tempfile::TempDir {
    let t = tempfile::tempdir().unwrap();
    let r = t.path();
    touch(&r.join("big/Cargo.toml"));
    touch(&r.join("big/Makefile.toml"));
    mkgit(&r.join("big"));
    touch(&r.join("big/crates/a/Cargo.toml"));
    touch(&r.join("mk/Makefile.toml"));
    mkgit(&r.join("plain"));
    touch(&r.join("group/deep/Cargo.toml"));
    fs::create_dir_all(r.join("nothing/sub")).unwrap();
    touch(&r.join(".hidden/x/Cargo.toml"));
    touch(&r.join("node_modules/pkg/Cargo.toml"));
    touch(&r.join("target/foo/Cargo.toml"));
    touch(&r.join("a/b/c/d/e/Cargo.toml"));
    touch(&r.join("a/b/c/d4/Cargo.toml"));
    t
}

#[test]
fn detection_rules() {
    let t = fixture();
    let list = build(&cfg_root(t.path()));
    assert_eq!(names(&list), vec!["big", "d4", "deep", "mk", "plain"]);

    let big = by_name(&list, "big");
    assert_eq!(big.kind, ProjectKind::Cargo);
    assert!(big.has_makefile);
    assert_eq!(big.git_branch.as_deref(), Some("main"));
    assert_eq!(big.path, norm(&t.path().join("big")));

    let mk = by_name(&list, "mk");
    assert_eq!(mk.kind, ProjectKind::CargoMake);
    assert!(mk.has_makefile);
    assert_eq!(mk.git_branch, None);

    assert_eq!(by_name(&list, "plain").kind, ProjectKind::Git);
    assert_eq!(by_name(&list, "deep").kind, ProjectKind::Cargo);
}

#[test]
fn root_itself_can_be_a_project() {
    let t = fixture();
    let list = build(&cfg_root(&t.path().join("big")));
    assert_eq!(names(&list), vec!["big"]);
}

#[test]
fn hidden_is_skipped_and_still_stops_descent() {
    let t = fixture();
    let mut cfg = cfg_root(t.path());
    // 大小写、斜杠形式与扫描结果不同也要命中
    cfg.hidden = vec![t.path().join("BIG").to_string_lossy().replace('\\', "/")];
    let list = build(&cfg);
    assert_eq!(names(&list), vec!["d4", "deep", "mk", "plain"]);
}

#[test]
fn manual_projects_and_dedupe() {
    let t = fixture();
    let mut cfg = cfg_root(t.path());
    // 无特征目录 + 一个本来就会被扫到的目录 + 一个不存在的目录
    cfg.manual = vec![
        t.path().join("nothing").to_string_lossy().into_owned(),
        t.path().join("mk").to_string_lossy().into_owned(),
        t.path().join("gone").to_string_lossy().into_owned(),
    ];
    // 根目录重复（形式不同）也不能出重复项目
    cfg.roots.push(t.path().to_string_lossy().to_uppercase());
    let list = build(&cfg);
    assert_eq!(
        names(&list),
        vec!["big", "d4", "deep", "gone", "mk", "nothing", "plain"]
    );
    assert_eq!(by_name(&list, "nothing").kind, ProjectKind::Manual);
    assert_eq!(by_name(&list, "mk").kind, ProjectKind::Manual);
    assert!(by_name(&list, "mk").has_makefile);
    assert_eq!(by_name(&list, "gone").last_modified, None);
    // 手动项目不受 hidden 影响
    cfg.hidden = vec![t.path().join("nothing").to_string_lossy().into_owned()];
    assert!(build(&cfg).iter().any(|p| p.name == "nothing"));
}

#[test]
fn sorted_by_last_modified_desc_none_last() {
    let t = tempfile::tempdir().unwrap();
    let set = |rel: &str, secs: u64| {
        let p = t.path().join(rel);
        touch(&p);
        let f = fs::OpenOptions::new().write(true).open(&p).unwrap();
        f.set_modified(UNIX_EPOCH + Duration::from_secs(secs))
            .unwrap();
    };
    set("old/Cargo.toml", 1_000);
    set("new/Makefile.toml", 3_000);
    set("mid/Cargo.toml", 2_000);
    set("mid/src/lib.rs", 2_500);
    // 被跳过目录里的新文件不算
    set("old/target/x.bin", 9_000);
    let mut cfg = cfg_root(t.path());
    cfg.manual = vec![t.path().join("missing").to_string_lossy().into_owned()];
    let list = build(&cfg);
    let order: Vec<&str> = list.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(order, vec!["new", "mid", "old", "missing"]);
    assert_eq!(list[1].last_modified, Some(2_500_000));
}

#[test]
fn sort_ties_by_name() {
    let mk = |name: &str, t: Option<i64>| Project {
        path: format!(r"D:\{name}"),
        name: name.into(),
        kind: ProjectKind::Git,
        last_modified: t,
        git_branch: None,
        has_makefile: false,
    };
    let mut v = vec![
        mk("b", Some(1)),
        mk("z", None),
        mk("A", Some(1)),
        mk("c", Some(5)),
    ];
    sort(&mut v);
    let order: Vec<&str> = v.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(order, vec!["c", "A", "b", "z"]);
}

#[test]
fn config_add_and_remove_rules() {
    let t = fixture();
    let file = t.path().join("cfgdir/projects.json");
    assert!(config::load(&file).unwrap().roots.is_empty());

    let mut cfg = ProjectsConfig::default();
    let root = config::add_root(&mut cfg, &t.path().to_string_lossy().replace('\\', "/")).unwrap();
    assert_eq!(root, norm(t.path()));
    config::add_root(&mut cfg, &format!("{}\\", t.path().display())).unwrap();
    assert_eq!(cfg.roots.len(), 1, "重复根目录不应再加");
    assert!(config::add_root(&mut cfg, &t.path().join("nope").to_string_lossy()).is_err());

    // 扫描出的项目 → hidden
    config::remove(&mut cfg, &t.path().join("plain").to_string_lossy()).unwrap();
    assert_eq!(cfg.hidden, vec![norm(&t.path().join("plain"))]);

    // 手动项目（不在扫描范围）→ 只从 manual 删
    config::add_manual(&mut cfg, &t.path().join("nothing").to_string_lossy()).unwrap();
    config::remove(&mut cfg, &t.path().join("nothing").to_string_lossy()).unwrap();
    assert!(cfg.manual.is_empty());
    assert_eq!(cfg.hidden.len(), 1);

    // 手动加一个本来就会被扫到的 → 删除时两件都做，否则会从扫描里冒回来
    config::add_manual(&mut cfg, &t.path().join("mk").to_string_lossy()).unwrap();
    config::remove(&mut cfg, &t.path().join("mk").to_string_lossy()).unwrap();
    assert!(cfg.manual.is_empty());
    assert!(cfg.hidden.contains(&norm(&t.path().join("mk"))));

    // 手动添加被隐藏过的 → 从 hidden 拿掉
    config::add_manual(&mut cfg, &t.path().join("plain").to_string_lossy()).unwrap();
    assert!(!cfg.hidden.contains(&norm(&t.path().join("plain"))));

    config::save(&file, &cfg).unwrap();
    let back = config::load(&file).unwrap();
    assert_eq!(back.roots, cfg.roots);
    assert_eq!(back.manual, cfg.manual);
    assert_eq!(back.hidden, cfg.hidden);
    // 线格式是 camelCase 的三个字段
    let raw: serde_json::Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
    assert!(
        raw.get("roots").is_some() && raw.get("manual").is_some() && raw.get("hidden").is_some()
    );

    fs::write(&file, "{ broken").unwrap();
    assert!(config::load(&file).is_err(), "坏配置要报错而不是当空配置");
}

#[test]
fn would_discover_matches_walk() {
    let t = fixture();
    let root = norm(t.path());
    let all: Vec<String> = scan::discover(&root, &HashSet::new())
        .into_iter()
        .map(|(p, _)| p)
        .collect();
    for p in &all {
        assert!(scan::would_discover(&root, p), "{p}");
        assert!(scan::would_discover(&root, &p.to_uppercase()), "大小写 {p}");
    }
    for rel in [
        "big/crates/a",
        ".hidden/x",
        "node_modules/pkg",
        "target/foo",
        "a/b/c/d/e",
        "nothing",
        "elsewhere",
    ] {
        assert!(
            !scan::would_discover(&root, &norm(&t.path().join(rel))),
            "{rel}"
        );
    }
    assert!(!scan::would_discover(&root, r"Z:\unrelated"));
}

#[test]
fn par_map_keeps_order() {
    let v: Vec<usize> = (0..100).collect();
    assert_eq!(
        par_map(v.clone(), |x| x * 2),
        v.iter().map(|x| x * 2).collect::<Vec<_>>()
    );
}

/// 真实数据：`cargo test real_scan -- --ignored --nocapture`，根目录默认 `D:\git`，
/// 可用 DEVDOCK_SCAN_ROOT 改。不读写用户的 projects.json。
#[test]
#[ignore]
fn real_scan() {
    let root = std::env::var("DEVDOCK_SCAN_ROOT").unwrap_or_else(|_| r"D:\git".into());
    let cfg = cfg_root(&PathBuf::from(&root));
    let t0 = Instant::now();
    let list = build(&cfg);
    let cold = t0.elapsed();
    let t1 = Instant::now();
    let again = build(&cfg);
    let warm = t1.elapsed();
    assert_eq!(list.len(), again.len());
    println!(
        "root={root} 共 {} 个项目，首次 {cold:?}，再扫 {warm:?}",
        list.len()
    );
    let t2 = Instant::now();
    let found = scan::discover(&path::normalize(&root).unwrap(), &HashSet::new());
    println!("其中目录识别 {:?}（{} 个）", t2.elapsed(), found.len());
    let mut slow: Vec<(Duration, String)> = found
        .iter()
        .map(|(p, _)| {
            let t = Instant::now();
            let _ = mtime::last_modified(Path::new(p));
            (t.elapsed(), p.clone())
        })
        .collect();
    slow.sort_by(|a, b| b.0.cmp(&a.0));
    let serial: Duration = slow.iter().map(|x| x.0).sum();
    println!("串行算 mtime 合计 {serial:?}，最慢 5 个：");
    for (d, p) in slow.iter().take(5) {
        println!("  {d:?}  {p}");
    }
    for p in &list {
        let t = p
            .last_modified
            .and_then(chrono::DateTime::from_timestamp_millis)
            .map(|d| {
                d.with_timezone(&chrono::Local)
                    .format("%Y-%m-%d %H:%M")
                    .to_string()
            })
            .unwrap_or_else(|| "-".into());
        println!(
            "{t}  {:<10} {:<28} {:<40} {}",
            format!("{:?}", p.kind),
            p.git_branch.as_deref().unwrap_or("-"),
            p.path,
            if p.has_makefile { "Makefile.toml" } else { "" }
        );
    }
    let toolkit = list
        .iter()
        .filter(|p| p.name.eq_ignore_ascii_case("toolkit"))
        .count();
    assert!(toolkit <= 1, "toolkit 出现 {toolkit} 次");
}
