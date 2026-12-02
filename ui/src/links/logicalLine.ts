// 归属：links 子任务。把 xterm buffer 里的一个「逻辑行」（含 isWrapped 折行）读成字符串，
// 并记下每个 UTF-16 码元对应的单元格，用于把正则命中的字符串区间换算回 buffer 坐标。
// 中文等双宽字符占两个单元格（第二格 width=0，跳过），所以不能按字符下标直接当列号用。
import type { IBuffer, IBufferRange } from "@xterm/xterm";

export interface CellPos {
  /** 1 起的列号（xterm IBufferRange 约定） */
  x: number;
  /** 1 起的行号 */
  y: number;
  /** 该字符占的单元格数（1 或 2） */
  w: number;
}

export interface LogicalLine {
  text: string;
  /** 与 text 的 UTF-16 下标一一对应 */
  map: CellPos[];
  /** 0 起：逻辑行的首 / 末物理行 */
  firstRow: number;
  lastRow: number;
}

/** 一个逻辑行最多拼多少物理行，防止超长输出（比如进度条刷屏）把这里拖慢 */
const MAX_ROWS = 16;

/** `row` 为 0 起的物理行号 */
export function readLogicalLine(buffer: IBuffer, row: number): LogicalLine {
  let first = row;
  while (first > 0 && row - first < MAX_ROWS && buffer.getLine(first)?.isWrapped) first--;
  let last = row;
  while (last - first < MAX_ROWS && buffer.getLine(last + 1)?.isWrapped) last++;

  let text = "";
  const map: CellPos[] = [];
  const cell = buffer.getNullCell();
  for (let y = first; y <= last; y++) {
    const line = buffer.getLine(y);
    if (!line) break;
    const row: { ch: string; x: number; w: number }[] = [];
    for (let x = 0; x < line.length; x++) {
      line.getCell(x, cell);
      const w = cell.getWidth();
      if (w === 0) continue; // 双宽字符的后半格
      row.push({ ch: cell.getChars(), x, w });
    }
    // 行尾空单元格：最后一行是空白；被折行的行尾空格多半是「双宽字符放不下」留的空位，
    // 两种情况都丢掉，否则折行处的路径会被一个假空格切断。
    while (row.length && row[row.length - 1].ch === "") row.pop();
    for (const c of row) {
      const ch = c.ch === "" ? " " : c.ch;
      for (let i = 0; i < ch.length; i++) map.push({ x: c.x + 1, y: y + 1, w: c.w });
      text += ch;
    }
  }
  return { text, map, firstRow: first, lastRow: last };
}

/** buffer 区间（1 起、两端都含）是否包含某单元格 */
export function rangeContains(r: IBufferRange, p: { x: number; y: number }): boolean {
  const key = (y: number, x: number) => y * 100000 + x;
  const k = key(p.y, p.x);
  return key(r.start.y, r.start.x) <= k && k <= key(r.end.y, r.end.x);
}

/**
 * 鼠标坐标 → buffer 单元格（1 起，y 已加上滚动偏移）。`rect` 是 `.xterm-screen` 的矩形，
 * 它的尺寸正好是 cols × rows 个单元格。落在屏幕外返回 null。
 */
export function cellFromPoint(
  rect: { left: number; top: number; width: number; height: number },
  cols: number,
  rows: number,
  viewportY: number,
  clientX: number,
  clientY: number,
): { x: number; y: number } | null {
  const dx = clientX - rect.left;
  const dy = clientY - rect.top;
  if (dx < 0 || dy < 0 || dx >= rect.width || dy >= rect.height || cols <= 0 || rows <= 0) return null;
  return {
    x: Math.floor(dx / (rect.width / cols)) + 1,
    y: viewportY + Math.floor(dy / (rect.height / rows)) + 1,
  };
}

/** 字符串区间 [start, end) → buffer 区间（两端都含，1 起） */
export function toBufferRange(ll: LogicalLine, start: number, end: number): IBufferRange {
  const s = ll.map[start];
  const e = ll.map[end - 1];
  return { start: { x: s.x, y: s.y }, end: { x: e.x + e.w - 1, y: e.y } };
}
