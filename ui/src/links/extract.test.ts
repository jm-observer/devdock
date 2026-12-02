import { describe, expect, it } from "vitest";
import { extractCandidates } from "./extract";

const texts = (line: string) => extractCandidates(line).map((c) => c.text);

describe("extractCandidates", () => {
  it("Windows 绝对路径", () => {
    expect(texts(String.raw`D:\git\devdock\target\release\devdock.exe`)).toEqual([
      String.raw`D:\git\devdock\target\release\devdock.exe`,
    ]);
    expect(texts("open c:/Users/foo/a.txt now")).toEqual(["c:/Users/foo/a.txt"]);
  });

  it("带分隔符的相对路径（./ ../ 与裸相对）", () => {
    expect(texts(String.raw`Finished: target\release\xxx.exe`)).toEqual([
      String.raw`target\release\xxx.exe`,
    ]);
    expect(texts("run ./scripts/build.ps1 and ../other/x")).toEqual([
      "./scripts/build.ps1",
      "../other/x",
    ]);
    expect(texts(String.raw`.\a.bat`)).toEqual([String.raw`.\a.bat`]);
  });

  it("rustc --> path:line:col", () => {
    expect(texts("  --> src/lib.rs:42:5")).toEqual(["src/lib.rs:42:5"]);
    // 没有分隔符的文件名，但带行号后缀 + 扩展名，也认
    expect(texts("  --> main.rs:3:5")).toEqual(["main.rs:3:5"]);
    expect(texts(String.raw`   --> crates\foo\src\x.rs:1:1`)).toEqual([String.raw`crates\foo\src\x.rs:1:1`]);
  });

  it("path:line 与绝对路径带行列", () => {
    expect(texts("src/main.rs:10")).toEqual(["src/main.rs:10"]);
    expect(texts(String.raw`At D:\x\a.ps1:3 char:5`)).toEqual([String.raw`D:\x\a.ps1:3`]);
    expect(texts(String.raw`D:\x\a.rs:12:7: error`)).toEqual([String.raw`D:\x\a.rs:12:7`]);
  });

  it("path(line,col) 与 path(line)", () => {
    expect(texts(String.raw`src\foo.cpp(12,5): error C2065`)).toEqual([String.raw`src\foo.cpp(12,5)`]);
    expect(texts("src/a.cs(7)")).toEqual(["src/a.cs(7)"]);
  });

  it("中文路径与全角标点边界", () => {
    // 含空格的路径会被切成两个候选（取舍：不猜空格），两段都不存在就都不加下划线
    expect(texts(String.raw`见 D:\资料\笔记 一\a.md`)).toEqual([String.raw`D:\资料\笔记`, String.raw`一\a.md`]);
    expect(texts(String.raw`已保存到 D:\资料\设计稿.md，请查看。`)).toEqual([String.raw`D:\资料\设计稿.md`]);
    expect(texts("文件 文档/会议纪要.md:3 有错")).toEqual(["文档/会议纪要.md:3"]);
  });

  it("一行多个路径，位置正确", () => {
    const line = String.raw`copy target\debug\a.exe -> D:\out\a.exe (src/main.rs:1:1)`;
    const cs = extractCandidates(line);
    expect(cs.map((c) => c.text)).toEqual([
      String.raw`target\debug\a.exe`,
      String.raw`D:\out\a.exe`,
      "src/main.rs:1:1",
    ]);
    for (const c of cs) expect(line.slice(c.start, c.end)).toBe(c.text);
  });

  it("cargo 常见输出的边界：括号、反引号", () => {
    expect(texts(String.raw`   Compiling devdock v0.1.0 (D:\git\devdock)`)).toEqual([String.raw`D:\git\devdock`]);
    expect(texts(String.raw`     Running ` + "`" + String.raw`target\debug\devdock.exe` + "`")).toEqual([
      String.raw`target\debug\devdock.exe`,
    ]);
  });

  it("句末标点不算进路径", () => {
    expect(texts("see src/main.rs.")).toEqual(["src/main.rs"]);
    expect(texts("look at src/a.rs, then src/b.rs;")).toEqual(["src/a.rs", "src/b.rs"]);
  });

  it("不该匹配的：URL、纯数字日期/比例、无分隔符的单词", () => {
    expect(texts("see https://github.com/foo/bar.rs:12 for details")).toEqual([]);
    expect(texts("file:///D:/x/y")).toEqual([]);
    expect(texts("2026/12/02 1/2 3.5/4")).toEqual([]);
    expect(texts("hello world foo.rs version 1.2.3")).toEqual([]);
    expect(texts("// a comment")).toEqual([]);
    expect(texts("ratio a:b x:1")).toEqual([]);
  });

  it("形似路径但靠存在性兜底的（这里照样作为候选）", () => {
    // feat/links、a/b 是不是路径交给 links_resolve 判断
    expect(texts("branch feat/links a/b")).toEqual(["feat/links", "a/b"]);
  });
});
