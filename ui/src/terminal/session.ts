// 一个终端标签 = 一个 TermSession：xterm 实例 + 后端 PTY 会话。
// 生命周期刻意不挂在 React effect 上（StrictMode 会双跑 effect，那样会起两个 pwsh），
// 由 TerminalArea 显式创建 / dispose；React 只负责给它一个挂载点。
import { Channel } from "@tauri-apps/api/core";
import { FitAddon } from "@xterm/addon-fit";
import { WebglAddon } from "@xterm/addon-webgl";
import { Terminal, type IDisposable, type ITheme } from "@xterm/xterm";
import { api, type TermEvent } from "../api";
import { attachLinks } from "../links/attachLinks";
import type { Theme } from "../theme";
import { parseOsc7, parseOsc9 } from "./osc";

export interface SessionCallbacks {
  onCwd(session: TermSession, cwd: string): void;
  /** 每出一次提示符（hook 每次 prompt 都发 OSC 7/9;9，不论目录变没变）——上一条命令已进历史 */
  onPrompt?(session: TermSession): void;
  onRun?(session: TermSession, id: string | null): void;
  onExit(session: TermSession, code: number | null): void;
  onRunLink?(session: TermSession, cmd: string): void;
}

export interface StartupCommand {
  cmd: string;
  cwd: string;
  skipHistory?: boolean;
}

const terminalThemes: Record<Theme, ITheme> = {
  dark: { background: "#0a0a0a", foreground: "#d4d4d4", selectionBackground: "#264f78" },
  light: {
    background: "#ffffff", foreground: "#262626", cursor: "#262626", selectionBackground: "#cce5ff",
    black: "#262626", red: "#b91c1c", green: "#166534", yellow: "#854d0e", blue: "#1d4ed8",
    magenta: "#86198f", cyan: "#0e7490", white: "#525252", brightBlack: "#737373",
    brightRed: "#be123c", brightGreen: "#047857", brightYellow: "#92400e", brightBlue: "#0369a1",
    brightMagenta: "#7e22ce", brightCyan: "#155e75", brightWhite: "#404040",
  },
};

export class TermSession {
  readonly term: Terminal;
  private readonly fit = new FitAddon();
  private ptyId: number | null = null;
  private pending: string[] = [];
  private writing = false;
  private disposables: IDisposable[] = [];
  private ro: ResizeObserver | null = null;
  private host: HTMLElement | null = null;
  private fitFrame = 0;
  private disposed = false;
  cwd: string;
  exited = false;

  constructor(
    readonly key: string,
    readonly projectPath: string,
    private readonly cb: SessionCallbacks,
    private readonly startup?: StartupCommand,
  ) {
    this.cwd = startup?.cwd ?? projectPath;
    this.term = new Terminal({
      fontFamily: "'Cascadia Mono', Consolas, 'Microsoft YaHei Mono', 'Microsoft YaHei', monospace",
      fontSize: 13,
      lineHeight: 1.15,
      cursorBlink: true,
      scrollback: 10000,
      allowProposedApi: true,
      theme: terminalThemes.dark,
    });
    this.term.loadAddon(this.fit);

    this.disposables.push(
      this.term.parser.registerOscHandler(7, (data) => {
        const p = parseOsc7(data);
        if (p) this.setCwd(p);
        return true;
      }),
      this.term.parser.registerOscHandler(9, (data) => {
        const p = parseOsc9(data);
        if (!p) return false; // 9;4 进度条等其它子命令不归我们管
        this.setCwd(p);
        return true;
      }),
      this.term.onData((d) => this.write(d)),
      this.term.onResize(({ cols, rows }) => {
        if (this.ptyId != null && !this.exited) void api.termResize(this.ptyId, cols, rows).catch(() => {});
      }),
    );

    this.term.attachCustomKeyEventHandler((e) => this.handleKey(e));
  }

  setTheme(theme: Theme) {
    this.term.options.theme = terminalThemes[theme];
  }

  /** 挂到 DOM。首次挂载时 open + 起 PTY；再次挂载（换了容器节点）只搬 DOM。 */
  attach(el: HTMLElement) {
    if (this.disposed || this.host === el) return;
    this.ro?.disconnect();
    this.host = el;
    if (!this.term.element) {
      this.term.open(el);
      this.loadWebgl();
      this.disposables.push(
        attachLinks(this.term, {
          getCwd: () => this.cwd,
          runInTerminal: (cmd) => this.cb.onRunLink?.(this, cmd),
        }),
      );
      this.fitNow();
      void this.spawn();
    } else {
      el.appendChild(this.term.element);
    }
    this.ro = new ResizeObserver(() => this.scheduleFit());
    this.ro.observe(el);
  }

  write(data: string) {
    if (this.exited || this.disposed) return;
    this.pending.push(data);
    void this.flushInput();
  }

  private async flushInput() {
    const id = this.ptyId;
    if (id == null || this.writing) return;
    this.writing = true;
    try {
      while (!this.disposed && !this.exited && this.pending.length > 0) {
        const data = this.pending.splice(0).join("");
        await api.termWrite(id, data);
      }
    } catch (e) {
      this.pending.length = 0;
      if (!this.disposed && !this.exited) {
        this.term.write(`\r\n\x1b[31m[输入发送失败] ${String(e)}\x1b[0m\r\n`);
      }
    } finally {
      this.writing = false;
    }
  }

  focus() {
    this.term.focus();
  }

  /** 由可见性变化触发（隐藏时尺寸为 0，fit 会被跳过，显示时重算）。 */
  scheduleFit() {
    cancelAnimationFrame(this.fitFrame);
    this.fitFrame = requestAnimationFrame(() => this.fitNow());
  }

  dispose() {
    if (this.disposed) return;
    this.disposed = true;
    this.pending.length = 0;
    cancelAnimationFrame(this.fitFrame);
    this.ro?.disconnect();
    if (this.ptyId != null && !this.exited) void api.termKill(this.ptyId).catch(() => {});
    for (const d of this.disposables) d.dispose();
    this.term.dispose();
  }

  private fitNow() {
    const el = this.host;
    if (!el || el.clientWidth === 0 || el.clientHeight === 0) return;
    try {
      this.fit.fit();
    } catch {
      // 渲染器尚未就绪
    }
  }

  private loadWebgl() {
    try {
      const gl = new WebglAddon();
      gl.onContextLoss(() => gl.dispose()); // 上下文丢失（GPU 重置 / 标签太多）→ 退回 DOM 渲染
      this.term.loadAddon(gl);
    } catch (e) {
      console.warn("[terminal] WebGL 不可用，退回 DOM 渲染", e);
    }
  }

  private async spawn() {
    const ch = new Channel<TermEvent>();
    ch.onmessage = (ev) => {
      if (this.disposed) return;
      if (ev.type === "data") {
        this.term.write(new Uint8Array(ev.bytes));
      } else if (ev.type === "run") {
        this.cb.onRun?.(this, ev.id);
      } else {
        this.exited = true;
        this.pending.length = 0;
        this.term.write(`\r\n\x1b[90m[进程已退出${ev.code != null ? `，代码 ${ev.code}` : ""}]\x1b[0m\r\n`);
        this.cb.onExit(this, ev.code);
      }
    };
    try {
      const id = await api.termSpawn(
        this.cwd, this.term.cols, this.term.rows, ch, this.startup?.cmd, this.projectPath, this.startup?.skipHistory,
      );
      if (this.disposed) {
        void api.termKill(id).catch(() => {});
        return;
      }
      this.ptyId = id;
      void this.flushInput();
    } catch (e) {
      if (this.disposed) return;
      this.exited = true;
      this.pending.length = 0;
      this.term.write(`\x1b[31m[启动终端失败] ${String(e)}\x1b[0m\r\n`);
      this.cb.onExit(this, null);
    }
  }

  private setCwd(p: string) {
    this.cb.onPrompt?.(this);
    if (p === this.cwd) return;
    this.cwd = p;
    this.cb.onCwd(this, p);
  }

  /** Ctrl+C：有选区复制、否则照常发 ^C；Ctrl+V / Ctrl+Shift+V：交给浏览器原生 paste 事件。 */
  private handleKey(e: KeyboardEvent): boolean {
    if (e.type !== "keydown" || !e.ctrlKey || e.altKey || e.metaKey) return true;
    const k = e.key.toLowerCase();
    if (k === "c" && (e.shiftKey || this.term.hasSelection())) {
      const text = this.term.getSelection();
      if (text) void copyText(text);
      this.term.clearSelection();
      e.preventDefault();
      return false;
    }
    if (k === "v") {
      // 返回 false = xterm 不发 ^V；不 preventDefault，textarea 上的原生 paste 事件照常触发，
      // xterm 自己处理（含 bracketed paste）。手动 readText + paste 会粘两遍。
      return false;
    }
    return true;
  }
}

async function copyText(text: string) {
  try {
    await navigator.clipboard.writeText(text);
  } catch {
    const ta = document.createElement("textarea");
    ta.value = text;
    document.body.appendChild(ta);
    ta.select();
    document.execCommand("copy");
    ta.remove();
  }
}
