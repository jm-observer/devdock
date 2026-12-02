// 归属：links 子任务。链接的点击 / 右键动作（与 xterm 无关，依赖注入便于测试）。
import type { ResolvedLink } from "../api/types";
import type { MenuItem } from "./menu";

export interface LinkActionDeps {
  runInTerminal(cmd: string): void;
  open(path: string, line: number | null, col: number | null): Promise<unknown>;
  reveal(path: string): Promise<unknown>;
  copy(text: string): Promise<unknown>;
}

/** PowerShell 里运行一个路径：`& '<path>'`，单引号字符串里的 `'` 写成 `''` */
export function psRunCommand(path: string): string {
  return `& '${path.replace(/'/g, "''")}'`;
}

function parentDir(p: string): string {
  const s = p.replace(/[\\/]+$/, "");
  const i = Math.max(s.lastIndexOf("\\"), s.lastIndexOf("/"));
  if (i <= 0) return s;
  // `D:\x` 的父目录是 `D:\`，不是 `D:`
  return i === 2 && s[1] === ":" ? s.slice(0, 3) : s.slice(0, i);
}

/** Ctrl+左键 */
export function activate(link: ResolvedLink, d: LinkActionDeps): Promise<unknown> {
  switch (link.kind) {
    case "executable":
      d.runInTerminal(psRunCommand(link.path));
      return Promise.resolve();
    case "dir":
      return d.reveal(link.path);
    default:
      return d.open(link.path, link.line, link.col);
  }
}

/** 右键菜单项 */
export function menuItems(link: ResolvedLink, d: LinkActionDeps): MenuItem[] {
  const items: MenuItem[] = [];
  if (link.kind === "executable") {
    items.push({ label: "运行", run: () => d.runInTerminal(psRunCommand(link.path)) });
  }
  // exe/bat/cmd 交给默认程序 = 在终端外再跑一遍，容易误触，不给「打开」；
  // ps1 的默认程序通常是编辑器，给。
  const isRunnableBinary = link.kind === "executable" && !/\.ps1$/i.test(link.path);
  if (link.kind === "dir") {
    items.push({ label: "打开", run: () => d.reveal(link.path) });
    items.push({ label: "打开所在目录", run: () => d.reveal(parentDir(link.path)) });
  } else {
    if (!isRunnableBinary) {
      const at = link.line != null ? `（第 ${link.line} 行）` : "";
      items.push({ label: `打开${at}`, run: () => d.open(link.path, link.line, link.col) });
    }
    items.push({ label: "打开所在目录", run: () => d.reveal(link.path) });
  }
  items.push({ label: "复制路径", run: () => d.copy(link.path) });
  return items;
}
