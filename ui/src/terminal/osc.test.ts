import { describe, expect, it } from "vitest";
import { baseName, normalizeWinPath, parseOsc7, parseOsc9 } from "./osc";

describe("parseOsc7", () => {
  it("带主机名与盘符", () => {
    expect(parseOsc7("file://DESKTOP-1/D:/git/toolkit")).toBe("D:\\git\\toolkit");
  });
  it("空主机名（file:///）", () => {
    expect(parseOsc7("file:///d:/git/")).toBe("D:\\git");
  });
  it("URL 编码的中文与空格", () => {
    const enc = "file://h/" + encodeURI("D:/资料/my docs");
    expect(enc).toContain("%E8%B5%84");
    expect(parseOsc7(enc)).toBe("D:\\资料\\my docs");
  });
  it("未编码的中文直接用", () => {
    expect(parseOsc7("file://h/D:/资料/笔记")).toBe("D:\\资料\\笔记");
  });
  it("含裸 % 无法解码时按原样", () => {
    expect(parseOsc7("file://h/D:/a%zz/b")).toBe("D:\\a%zz\\b");
  });
  it("盘根", () => {
    expect(parseOsc7("file://h/C:/")).toBe("C:\\");
    expect(parseOsc7("file://h/C:")).toBe("C:\\");
  });
  it("编码的反斜杠与 #", () => {
    expect(parseOsc7("file://h/D:/a%5Cb/c%23d")).toBe("D:\\a\\b\\c#d");
  });
  it("POSIX 路径原样", () => {
    expect(parseOsc7("file://wsl/home/fq/src")).toBe("/home/fq/src");
  });
  it("UNC（四斜杠写法）", () => {
    expect(parseOsc7("file:////nas/share/dir/")).toBe("\\\\nas\\share\\dir");
  });
  it("非 file URL / 空路径 → null", () => {
    expect(parseOsc7("http://x/D:/a")).toBeNull();
    expect(parseOsc7("file://host")).toBeNull();
    expect(parseOsc7("")).toBeNull();
  });
});

describe("parseOsc9", () => {
  it("带引号", () => {
    expect(parseOsc9('9;"D:\\git\\toolkit"')).toBe("D:\\git\\toolkit");
  });
  it("不带引号、中文、尾部分隔符", () => {
    expect(parseOsc9("9;d:\\资料\\")).toBe("D:\\资料");
  });
  it("其它 OSC 9 子命令（进度条 9;4）→ null", () => {
    expect(parseOsc9("4;1;50")).toBeNull();
    expect(parseOsc9("hello")).toBeNull();
    expect(parseOsc9('9;""')).toBeNull();
  });
});

describe("normalizeWinPath / baseName", () => {
  it("正斜杠、重复分隔符、盘符小写", () => {
    expect(normalizeWinPath("d:/git//toolkit/")).toBe("D:\\git\\toolkit");
  });
  it("baseName", () => {
    expect(baseName("D:\\git\\toolkit")).toBe("toolkit");
    expect(baseName("D:\\")).toBe("D:");
    expect(baseName("/home/fq/")).toBe("fq");
  });
});
