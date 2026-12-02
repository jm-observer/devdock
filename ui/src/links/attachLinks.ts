// 归属：links 子任务。终端模块在每个 xterm 实例创建后调用一次。
//   - 识别输出里的路径（正则找候选 → api.linksResolve 校验存在 → 下划线）
//   - Ctrl+左键：可执行文件 → ctx.runInTerminal(`& '<path>'`)；目录 → reveal；其它文件 → open
//   - 右键路径：弹菜单（运行 / 打开 / 打开所在目录 / 复制路径）
import type { IDisposable, Terminal } from "@xterm/xterm";

export interface LinkContext {
  /** 该终端当前 cwd（OSC 7 / 9;9 上报），未知为 null */
  getCwd(): string | null;
  /** 在这个终端里执行一行命令 */
  runInTerminal(cmd: string): void;
}

export function attachLinks(term: Terminal, ctx: LinkContext): IDisposable {
  void term;
  void ctx;
  return { dispose() {} };
}
