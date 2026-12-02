// 归属：links 子任务。**开发用演示页**：terminal 模块未接入前，用一个独立 xterm 验证
// 路径识别 / Ctrl+点击 / 右键菜单。用法：在 App.tsx 里临时 `return <LinksDemo />`，`cargo tauri dev`。
// 不进正式界面。
import { useEffect, useRef, useState } from "react";
import { Terminal } from "@xterm/xterm";
import { FitAddon } from "@xterm/addon-fit";
import { attachLinks } from "./attachLinks";

const DEFAULT_CWD = String.raw`D:\git\devdock-worktrees\links`;

function sampleOutput(cwd: string, cols: number): string {
  const lines = [
    "\x1b[1;32m   Compiling\x1b[0m devdock v0.1.0 (" + cwd + ")",
    "\x1b[1;33mwarning\x1b[0m: unused variable: `x`",
    "  \x1b[1;34m-->\x1b[0m src/links/mod.rs:42:5",
    "   |",
    "\x1b[1;32m    Finished\x1b[0m `dev` profile [unoptimized + debuginfo] target(s) in 3.21s",
    "\x1b[1;32m     Running\x1b[0m `target\\debug\\devdock.exe`",
    "产物（相对）：target\\debug\\devdock.exe",
    "产物（绝对）：" + cwd + "\\target\\debug\\devdock.exe",
    "契约文档：docs/design.md:60  前端入口：ui/src/main.tsx:5:1",
    "MSVC 风格：ui\\src\\links\\extract.ts(30,3): note",
    "中文路径：ui/src/links/demo-fixtures/中文样例.md:3，全角逗号不算进路径",
    "目录：src/links/   绝对目录：" + cwd + "\\ui",
    "PowerShell 脚本：C:\\Windows\\System32\\WindowsPowerShell\\v1.0\\Modules",
    "不该有下划线：src/nope.rs:1:1  https://github.com/foo/bar.rs  2026/12/02  feat/links",
  ];
  // 折行测试：前面垫满，让路径跨两行
  const pad = Math.max(0, cols - 20);
  lines.push("折" + "·".repeat(pad) + " ui/src/links/attachLinks.ts:1");
  return lines.join("\r\n") + "\r\n";
}

export function LinksDemo() {
  const host = useRef<HTMLDivElement>(null);
  const [cwd, setCwd] = useState(DEFAULT_CWD);
  const cwdRef = useRef(cwd);
  cwdRef.current = cwd;
  const termRef = useRef<Terminal | null>(null);

  useEffect(() => {
    const term = new Terminal({
      fontFamily: "Cascadia Mono, Consolas, 'Microsoft YaHei UI', monospace",
      fontSize: 14,
      theme: { background: "#171717" },
      allowProposedApi: true,
    });
    const fit = new FitAddon();
    term.loadAddon(fit);
    // 故意在 open() 之前 attach：terminal 模块可能也这么调用
    const links = attachLinks(term, {
      getCwd: () => cwdRef.current,
      runInTerminal: (cmd) => {
        console.log("[LinksDemo] runInTerminal:", cmd);
        term.write("\r\n\x1b[30;43m runInTerminal \x1b[0m " + cmd + "\r\n");
      },
    });
    term.open(host.current!);
    fit.fit();
    term.write(sampleOutput(cwdRef.current, term.cols));
    termRef.current = term;
    const onResize = () => fit.fit();
    window.addEventListener("resize", onResize);
    return () => {
      window.removeEventListener("resize", onResize);
      links.dispose();
      term.dispose();
    };
  }, []);

  return (
    <div className="flex h-full flex-col bg-neutral-900 text-neutral-300">
      <div className="flex items-center gap-2 border-b border-neutral-800 p-2">
        <span>links 演示 · cwd</span>
        <input
          className="w-[420px] rounded bg-neutral-800 px-2 py-1"
          value={cwd}
          onChange={(e) => setCwd(e.target.value)}
        />
        <button
          className="rounded bg-neutral-700 px-2 py-1"
          onClick={() => {
            const t = termRef.current;
            if (t) t.write(sampleOutput(cwd, t.cols));
          }}
        >
          再输出一遍
        </button>
        <span className="text-neutral-500">Ctrl+左键 打开/运行，右键路径弹菜单</span>
      </div>
      <div ref={host} className="min-h-0 flex-1 p-1" />
    </div>
  );
}
