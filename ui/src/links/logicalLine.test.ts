import { describe, expect, it } from "vitest";
import { Terminal } from "@xterm/xterm";
import { cellFromPoint, rangeContains, readLogicalLine, toBufferRange } from "./logicalLine";

describe("cellFromPoint / rangeContains（右键定位）", () => {
  const rect = { left: 10, top: 20, width: 800, height: 160 }; // 100 列 × 10 行，每格 8×16
  it("坐标换算到 1 起的单元格并加上滚动偏移", () => {
    expect(cellFromPoint(rect, 100, 10, 0, 10, 20)).toEqual({ x: 1, y: 1 });
    expect(cellFromPoint(rect, 100, 10, 0, 17.9, 35.9)).toEqual({ x: 1, y: 1 });
    expect(cellFromPoint(rect, 100, 10, 0, 18, 36)).toEqual({ x: 2, y: 2 });
    expect(cellFromPoint(rect, 100, 10, 50, 809, 179)).toEqual({ x: 100, y: 60 });
  });
  it("屏幕外返回 null", () => {
    expect(cellFromPoint(rect, 100, 10, 0, 9, 30)).toBeNull();
    expect(cellFromPoint(rect, 100, 10, 0, 810, 30)).toBeNull();
    expect(cellFromPoint(rect, 100, 10, 0, 100, 180)).toBeNull();
  });
  it("跨行区间的包含判断", () => {
    const r = { start: { x: 90, y: 3 }, end: { x: 5, y: 4 } };
    expect(rangeContains(r, { x: 95, y: 3 })).toBe(true);
    expect(rangeContains(r, { x: 1, y: 4 })).toBe(true);
    expect(rangeContains(r, { x: 89, y: 3 })).toBe(false);
    expect(rangeContains(r, { x: 6, y: 4 })).toBe(false);
  });
});
import { extractCandidates } from "./extract";

function write(term: Terminal, data: string) {
  return new Promise<void>((r) => term.write(data, r));
}

describe("readLogicalLine / toBufferRange", () => {
  it("中文双宽：列号按单元格算，不按字符下标", async () => {
    const term = new Terminal({ cols: 80, rows: 5, allowProposedApi: true });
    await write(term, String.raw`中文 D:\资料\a.md 尾`);
    const ll = readLogicalLine(term.buffer.active, 0);
    expect(ll.text).toBe(String.raw`中文 D:\资料\a.md 尾`);
    const [c] = extractCandidates(ll.text);
    const r = toBufferRange(ll, c.start, c.end);
    // 「中文 」占 2+2+1 = 5 格，路径从第 6 列开始；「资料」各占 2 格
    expect(r.start).toEqual({ x: 6, y: 1 });
    // D:\ (3) + 资料 (4) + \a.md (5) = 12 格 → 6..17
    expect(r.end).toEqual({ x: 17, y: 1 });
  });

  it("折行拼接：从任一物理行读都得到完整逻辑行，区间跨行", async () => {
    const term = new Terminal({ cols: 20, rows: 5, allowProposedApi: true });
    const path = String.raw`D:\git\devdock\target\release\devdock.exe`; // 41 字符，折成 3 行
    await write(term, "x " + path + "\r\nnext");
    for (const row of [0, 1, 2]) {
      const ll = readLogicalLine(term.buffer.active, row);
      expect(ll.text).toBe("x " + path);
      expect([ll.firstRow, ll.lastRow]).toEqual([0, 2]);
    }
    const ll = readLogicalLine(term.buffer.active, 1);
    const [c] = extractCandidates(ll.text);
    expect(c.text).toBe(path);
    expect(toBufferRange(ll, c.start, c.end)).toEqual({ start: { x: 3, y: 1 }, end: { x: 3, y: 3 } });
    expect(readLogicalLine(term.buffer.active, 3).text).toBe("next");
  });

  it("双宽字符在折行处放不下时留的空位不切断路径", async () => {
    const term = new Terminal({ cols: 10, rows: 5, allowProposedApi: true });
    // 9 个 ASCII 后接双宽字符：第 10 格放不下「资」，留空并折到下一行
    await write(term, "ab/cdefgh资料.md");
    const ll = readLogicalLine(term.buffer.active, 1);
    expect(ll.text).toBe("ab/cdefgh资料.md");
    const [c] = extractCandidates(ll.text);
    expect(c.text).toBe("ab/cdefgh资料.md");
    const r = toBufferRange(ll, c.start, c.end);
    expect(r.start).toEqual({ x: 1, y: 1 });
    expect(r.end).toEqual({ x: 7, y: 2 }); // 资料 4 格 + .md 3 格
  });
});
