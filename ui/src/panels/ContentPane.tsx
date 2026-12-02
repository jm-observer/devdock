// 内容区：展示中栏选中项的内容。一期 = cargo-make 任务原文 / 历史命令详情；
// 二期在这里加 Markdown 文档查看（同一块区域，按 Selection 的 kind 分派）。
import { FileText, Play, SquarePlus } from "lucide-react";
import type { CargoTask, HistoryItem } from "../api";
import type { Selection } from "./selection";
import { relativeTime } from "./time";

interface Props {
  selection: Selection;
  tasks: CargoTask[];
  history: HistoryItem[];
  onRun(cmd: string, opts?: { newTab?: boolean }): void;
}

export function ContentPane({ selection, tasks, history, onRun }: Props) {
  if (selection?.kind === "task") {
    const t = tasks.find((x) => x.name === selection.name);
    if (t) return <TaskView task={t} onRun={onRun} />;
  }
  if (selection?.kind === "history") {
    const h = history.find((x) => x.cmd === selection.cmd);
    if (h) return <HistoryView item={h} onRun={onRun} />;
  }
  return (
    <div className="flex h-full flex-col items-center justify-center gap-2 text-xs text-neutral-500">
      <FileText size={22} className="text-neutral-700" />
      单击中栏的命令查看内容
    </div>
  );
}

function Header(props: { title: React.ReactNode; sub?: React.ReactNode; cmd: string; onRun: Props["onRun"] }) {
  return (
    <div className="flex items-start gap-3 border-b border-neutral-800 px-4 py-2.5">
      <div className="min-w-0 flex-1">
        <div className="truncate text-sm text-neutral-100">{props.title}</div>
        {props.sub && <div className="mt-0.5 text-[11px] text-neutral-500">{props.sub}</div>}
      </div>
      <button
        onClick={() => props.onRun(props.cmd)}
        className="flex items-center gap-1 rounded border border-neutral-700 px-2 py-1 text-xs hover:bg-neutral-800"
      >
        <Play size={12} className="text-emerald-500" />
        执行
      </button>
      <button
        onClick={() => props.onRun(props.cmd, { newTab: true })}
        className="flex items-center gap-1 rounded border border-neutral-700 px-2 py-1 text-xs hover:bg-neutral-800"
      >
        <SquarePlus size={12} />
        新标签执行
      </button>
    </div>
  );
}

function TaskView({ task: t, onRun }: { task: CargoTask; onRun: Props["onRun"] }) {
  const sub = [
    t.aliasOf && `别名 → ${t.aliasOf}`,
    t.category,
    t.lastRun != null ? `最近执行 ${relativeTime(t.lastRun)} · 共 ${t.runCount} 次` : "还没执行过",
  ]
    .filter(Boolean)
    .join(" · ");
  return (
    <div className="flex h-full min-h-0 flex-col">
      <Header
        title={
          <>
            <span className="font-mono">cargo make {t.name}</span>
            {t.description && <span className="ml-2 text-neutral-400">{t.description}</span>}
          </>
        }
        sub={sub}
        cmd={`cargo make ${t.name}`}
        onRun={onRun}
      />
      <pre className="min-h-0 flex-1 overflow-auto px-4 py-3 font-mono text-[12px] leading-5">
        {(t.source ?? "").split("\n").map((line, i) => (
          <div key={i} className={tomlLineClass(line)}>
            {line || " "}
          </div>
        ))}
      </pre>
    </div>
  );
}

/** 极简着色：注释灰、表头蓝，其余默认。够用即可，不引语法高亮库。 */
export function tomlLineClass(line: string): string {
  const s = line.trimStart();
  if (s.startsWith("#")) return "text-neutral-500";
  if (s.startsWith("[")) return "text-sky-400";
  return "text-neutral-200";
}

function HistoryView({ item: h, onRun }: { item: HistoryItem; onRun: Props["onRun"] }) {
  return (
    <div className="flex h-full min-h-0 flex-col">
      <Header title={<span className="font-mono">{h.cmd}</span>} sub={`共 ${h.count} 次 · 最近 ${relativeTime(h.lastRun)}`} cmd={h.cmd} onRun={onRun} />
      <dl className="grid grid-cols-[90px_minmax(0,1fr)] gap-y-1.5 px-4 py-3 text-xs">
        <dt className="text-neutral-500">最近执行目录</dt>
        <dd className="truncate font-mono">{h.lastCwd}</dd>
        <dt className="text-neutral-500">最近执行时间</dt>
        <dd>{new Date(h.lastRun).toLocaleString()}</dd>
      </dl>
      <pre className="mx-4 whitespace-pre-wrap break-all rounded border border-neutral-800 bg-neutral-900 p-3 font-mono text-[12px]">
        {h.cmd}
      </pre>
    </div>
  );
}
