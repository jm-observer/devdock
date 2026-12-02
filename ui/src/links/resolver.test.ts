import { describe, expect, it, vi } from "vitest";
import { LinkResolver } from "./resolver";
import type { ResolvedLink } from "../api/types";

const link = (path: string): ResolvedLink => ({ path, kind: "file", line: null, col: null });

describe("LinkResolver", () => {
  it("按 (cwd, 文本) 缓存，命中不再发 IPC；不同 cwd 分开", async () => {
    const fn = vi.fn(async (_cwd: string, cs: string[]) => cs.map((c) => (c === "a/b" ? link("X") : null)));
    const r = new LinkResolver(fn);
    expect(await r.resolve("D:\\p", ["a/b", "c/d"])).toEqual([link("X"), null]);
    expect(await r.resolve("D:\\p", ["a/b"])).toEqual([link("X")]);
    expect(fn).toHaveBeenCalledTimes(1);
    await r.resolve("D:\\q", ["a/b"]);
    expect(fn).toHaveBeenCalledTimes(2);
  });

  it("同批重复与并发请求合并", async () => {
    let release!: () => void;
    const gate = new Promise<void>((r) => (release = r));
    const fn = vi.fn(async (_cwd: string, cs: string[]) => {
      await gate;
      return cs.map((c) => link(c));
    });
    const r = new LinkResolver(fn);
    const p1 = r.resolve("", ["a/b", "a/b"]);
    const p2 = r.resolve("", ["a/b"]);
    release();
    expect(await p1).toEqual([link("a/b"), link("a/b")]);
    expect(await p2).toEqual([link("a/b")]);
    expect(fn).toHaveBeenCalledTimes(1);
    expect(fn.mock.calls[0][1]).toEqual(["a/b"]);
  });

  it("负缓存有 TTL，过期重查（刚生成的文件能点）", async () => {
    let now = 0;
    let exists = false;
    const fn = vi.fn(async (_cwd: string, cs: string[]) => cs.map((c) => (exists ? link(c) : null)));
    const r = new LinkResolver(fn, { negativeTtlMs: 1000, now: () => now });
    expect(await r.resolve("", ["t/x.exe"])).toEqual([null]);
    exists = true;
    now = 500;
    expect(await r.resolve("", ["t/x.exe"])).toEqual([null]);
    now = 1500;
    expect(await r.resolve("", ["t/x.exe"])).toEqual([link("t/x.exe")]);
  });

  it("IPC 失败返回 null 且不缓存", async () => {
    let fail = true;
    const fn = vi.fn(async (_cwd: string, cs: string[]) => {
      if (fail) throw new Error("boom");
      return cs.map((c) => link(c));
    });
    const r = new LinkResolver(fn);
    vi.spyOn(console, "warn").mockImplementation(() => {});
    expect(await r.resolve("", ["a/b"])).toEqual([null]);
    fail = false;
    expect(await r.resolve("", ["a/b"])).toEqual([link("a/b")]);
  });
});
