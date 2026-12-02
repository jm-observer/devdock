// 归属：links 子任务。终端模块在每个 xterm 实例创建后调用一次。
//   - 识别输出里的路径（正则找候选 → api.linksResolve 校验存在 → 下划线）
//   - Ctrl+左键：可执行文件 → ctx.runInTerminal(`& '<path>'`)；目录 → reveal；其它文件 → open
//   - 右键路径：弹菜单（运行 / 打开 / 打开所在目录 / 复制路径）
import type { IDisposable, ILink, Terminal } from "@xterm/xterm";
import { api } from "../api";
import { activate, menuItems, type LinkActionDeps } from "./actions";
import { extractCandidates } from "./extract";
import { cellFromPoint, rangeContains, readLogicalLine, toBufferRange } from "./logicalLine";
import { closeMenu, showMenu, toast } from "./menu";
import { LinkResolver } from "./resolver";

export interface LinkContext {
  /** 该终端当前 cwd（OSC 7 / 9;9 上报），未知为 null */
  getCwd(): string | null;
  /** 在这个终端里执行一行命令 */
  runInTerminal(cmd: string): void;
}

// 所有终端共用一份缓存：同一个 cwd 下的同一段文本，结果一样
const resolver = new LinkResolver((cwd, cs) => api.linksResolve(cwd, cs));

export function attachLinks(term: Terminal, ctx: LinkContext): IDisposable {
  const deps: LinkActionDeps = {
    runInTerminal: (cmd) => ctx.runInTerminal(cmd),
    open: (p, line, col) => api.linksOpen(p, line, col),
    reveal: (p) => api.linksReveal(p),
    copy: (t) => navigator.clipboard.writeText(t),
  };

  const provider = term.registerLinkProvider({
    provideLinks(y, callback) {
      let ll;
      try {
        ll = readLogicalLine(term.buffer.active, y - 1);
      } catch {
        return callback(undefined);
      }
      const cands = extractCandidates(ll.text);
      if (!cands.length) return callback(undefined);
      resolver.resolve(ctx.getCwd() ?? "", cands.map((c) => c.text)).then(
        (res) => {
          const links: ILink[] = [];
          cands.forEach((c, i) => {
            const target = res[i];
            if (!target) return;
            const range = toBufferRange(ll, c.start, c.end);
            if (range.start.y > y || range.end.y < y) return; // 只给覆盖本行的
            links.push({
              range,
              text: c.text,
              decorations: { underline: true, pointerCursor: true },
              activate(event) {
                if (event.button !== 0 || !(event.ctrlKey || event.metaKey)) return;
                activate(target, deps).catch((e) => toast(`打开失败：${String(e)}`));
              },
            });
          });
          callback(links.length ? links : undefined);
        },
        () => callback(undefined),
      );
    },
  });

  // 右键：xterm 不把 contextmenu 交给链接，自己在捕获阶段拦。
  //   - 挂在 document 上而不是 term.element：attachLinks 可能在 term.open() 之前被调用。
  //   - 不能靠 ILink.hover/leave 记「当前悬停的链接」：右键按下时 xterm 会把输入用的 textarea
  //     挪到鼠标底下，Linkifier 随即判定鼠标离开、触发 leave，等 contextmenu 到达时已经清空了
  //     （真机踩过：弹出的是 WebView2 原生菜单）。所以按鼠标坐标自己换算单元格重新找。
  const onContextMenu = (e: MouseEvent) => {
    const el = term.element;
    if (!el || !el.contains(e.target as Node)) return;
    const screen = el.querySelector<HTMLElement>(".xterm-screen");
    if (!screen) return;
    const buf = term.buffer.active;
    const pos = cellFromPoint(screen.getBoundingClientRect(), term.cols, term.rows, buf.viewportY, e.clientX, e.clientY);
    if (!pos) return;
    const ll = readLogicalLine(buf, pos.y - 1);
    const hit = extractCandidates(ll.text).find((c) => rangeContains(toBufferRange(ll, c.start, c.end), pos));
    if (!hit) return;
    // 只要点在「像路径」的文本上就拦掉原生菜单（终端里 WebView 的后退/刷新/检查菜单没用）；
    // 校验不存在时就什么都不弹。
    e.preventDefault();
    e.stopPropagation();
    const { clientX, clientY } = e;
    resolver.resolve(ctx.getCwd() ?? "", [hit.text]).then(([link]) => {
      if (link) showMenu(clientX, clientY, link.path, menuItems(link, deps));
    });
  };
  document.addEventListener("contextmenu", onContextMenu, true);

  return {
    dispose() {
      provider.dispose();
      document.removeEventListener("contextmenu", onContextMenu, true);
      closeMenu();
    },
  };
}
