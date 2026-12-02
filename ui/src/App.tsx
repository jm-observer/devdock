// 归属：主会话（布局与集成）。各面板在 src/panels/，终端在 src/terminal/。
import { useRef, useState } from "react";
import { TerminalArea, type TerminalAreaHandle } from "./terminal/TerminalArea";

export default function App() {
  const termRef = useRef<TerminalAreaHandle>(null);
  const [projectPath] = useState<string | null>(null);
  return (
    <div className="grid h-full grid-cols-[220px_280px_minmax(0,1fr)]">
      <aside className="border-r border-neutral-800 p-2 text-neutral-500">项目</aside>
      <section className="border-r border-neutral-800 p-2 text-neutral-500">命令</section>
      <main className="min-w-0">
        <TerminalArea ref={termRef} projectPath={projectPath} />
      </main>
    </div>
  );
}
