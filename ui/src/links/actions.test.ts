import { describe, expect, it, vi } from "vitest";
import { activate, menuItems, psRunCommand, type LinkActionDeps } from "./actions";
import type { ResolvedLink } from "../api/types";

function deps() {
  return {
    runInTerminal: vi.fn(),
    open: vi.fn(async () => {}),
    reveal: vi.fn(async () => {}),
    copy: vi.fn(async () => {}),
  } satisfies LinkActionDeps;
}

const L = (path: string, kind: ResolvedLink["kind"], line: number | null = null, col: number | null = null) =>
  ({ path, kind, line, col }) satisfies ResolvedLink;

describe("psRunCommand", () => {
  it("单引号转义成两个", () => {
    expect(psRunCommand(String.raw`D:\a b\x.exe`)).toBe(String.raw`& 'D:\a b\x.exe'`);
    expect(psRunCommand(String.raw`D:\it's\x.exe`)).toBe(String.raw`& 'D:\it''s\x.exe'`);
  });
});

describe("activate（Ctrl+左键）", () => {
  it("executable → 终端执行；dir → reveal；其它 → open 带行列", async () => {
    const d = deps();
    await activate(L(String.raw`D:\t\a.exe`, "executable"), d);
    expect(d.runInTerminal).toHaveBeenCalledWith(String.raw`& 'D:\t\a.exe'`);
    await activate(L(String.raw`D:\t`, "dir"), d);
    expect(d.reveal).toHaveBeenCalledWith(String.raw`D:\t`);
    await activate(L(String.raw`D:\t\a.rs`, "file", 42, 5), d);
    expect(d.open).toHaveBeenCalledWith(String.raw`D:\t\a.rs`, 42, 5);
  });
});

describe("menuItems（右键）", () => {
  const labels = (l: ResolvedLink) => menuItems(l, deps()).map((i) => i.label);
  it("按 kind 给不同菜单", () => {
    expect(labels(L("D:\\a.exe", "executable"))).toEqual(["运行", "打开所在目录", "复制路径"]);
    expect(labels(L("D:\\a.ps1", "executable"))).toEqual(["运行", "打开", "打开所在目录", "复制路径"]);
    expect(labels(L("D:\\a.rs", "file", 3))).toEqual(["打开（第 3 行）", "打开所在目录", "复制路径"]);
    expect(labels(L("D:\\x", "dir"))).toEqual(["打开", "打开所在目录", "复制路径"]);
  });
  it("目录的「打开所在目录」打开父目录，盘符根保留反斜杠", async () => {
    const d = deps();
    await menuItems(L("D:\\x\\y", "dir"), d)[1].run();
    expect(d.reveal).toHaveBeenLastCalledWith("D:\\x");
    await menuItems(L("D:\\x", "dir"), d)[1].run();
    expect(d.reveal).toHaveBeenLastCalledWith("D:\\");
  });
  it("复制的是规范化绝对路径（不带行号）", async () => {
    const d = deps();
    const items = menuItems(L("D:\\a.rs", "file", 3, 1), d);
    await items[items.length - 1].run();
    expect(d.copy).toHaveBeenCalledWith("D:\\a.rs");
  });
});
