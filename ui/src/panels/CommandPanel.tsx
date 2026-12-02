import clsx from "clsx";
import { CornerDownRight, Play, SquarePlus, TerminalSquare } from "lucide-react";
import type { CargoTask, HistoryItem, HookStatus } from "../api";
import type { Selection } from "./selection";
import { relativeTime } from "./time";

interface Props {
  hasMakefile: boolean;
  tasks: CargoTask[];
  tasksError: string | null;
  history: HistoryItem[];
  hook: HookStatus | null;
  selection: Selection;
  onSelect(sel: Selection): void;
  onRun(cmd: string, opts?: { newTab?: boolean }): void;
  onInstallHook(): void;
}

export function CommandPanel(props: Props) {
  const { tasks, history, onRun, selection, onSelect } = props;
  return (
    <div className="flex h-full min-h-0 flex-col">
      <Section title="cargo make" hint="按最近执行">
        {props.tasksError && <div className="px-2 py-1 text-xs text-red-400">Makefile.toml 解析失败：{props.tasksError}</div>}
        {!props.tasksError && tasks.length === 0 && (
          <div className="px-2 py-2 text-xs text-neutral-500">{props.hasMakefile ? "没有公开任务" : "这个项目没有 Makefile.toml"}</div>
        )}
        {tasks.map((t) => {
          const cmd = `cargo make ${t.name}`;
          return (
            <Row
              key={t.name}
              title={`${cmd}\n单击查看内容 · 双击执行`}
              active={selection?.kind === "task" && selection.name === t.name}
              onClick={() => onSelect({ kind: "task", name: t.name })}
              onDoubleClick={() => onRun(cmd)}
            >
              {t.aliasOf ? (
                <CornerDownRight size={13} className="mt-0.5 shrink-0 text-neutral-600" />
              ) : (
                <Play size={13} className="mt-0.5 shrink-0 text-emerald-500" />
              )}
              <div className="min-w-0 flex-1">
                <div className="truncate">
                  {t.name}
                  {t.aliasOf && <span className="text-neutral-500"> → {t.aliasOf}</span>}
                  {t.category && <span className="ml-1.5 text-[10px] text-neutral-600">{t.category}</span>}
                </div>
                {t.description && <div className="truncate text-[11px] text-neutral-500">{t.description}</div>}
              </div>
              <NewTabBtn onClick={() => onRun(cmd, { newTab: true })} />
              <Ago ms={t.lastRun} />
            </Row>
          );
        })}
      </Section>

      <Section title="PowerShell 历史" hint="本项目及子目录" grow>
        {props.hook && !props.hook.installedInProfile && (
          <div className="mx-2 mb-1 rounded border border-neutral-800 px-2 py-1.5 text-[11px] leading-5 text-neutral-400">
            devdock 自己的终端会自动记录。要让 Windows Terminal 里执行的命令也记下来，
            <button className="text-sky-400 hover:underline" onClick={props.onInstallHook}>
              在 PowerShell profile 里加载 hook
            </button>
            。
          </div>
        )}
        {history.length === 0 && <div className="px-2 py-2 text-xs text-neutral-500">还没有记录。在这个项目目录下执行过的命令会出现在这里。</div>}
        {history.map((h) => (
          <Row
            key={h.cmd}
            title={`${h.cmd}\n单击查看 · 双击执行`}
            active={selection?.kind === "history" && selection.cmd === h.cmd}
            onClick={() => onSelect({ kind: "history", cmd: h.cmd })}
            onDoubleClick={() => onRun(h.cmd)}
          >
            <TerminalSquare size={13} className="mt-0.5 shrink-0 text-neutral-600" />
            <span className="min-w-0 flex-1 truncate font-mono text-[12px]">{h.cmd}</span>
            <NewTabBtn onClick={() => onRun(h.cmd, { newTab: true })} />
            <Ago ms={h.lastRun} />
          </Row>
        ))}
      </Section>
    </div>
  );
}

function Section(props: { title: string; hint: string; grow?: boolean; children: React.ReactNode }) {
  return (
    <div className={props.grow ? "flex min-h-0 flex-1 flex-col" : "flex max-h-[45%] min-h-0 flex-col"}>
      <div className="flex items-center justify-between px-3 pb-1 pt-2 text-[11px] text-neutral-500">
        <span className="text-neutral-400">{props.title}</span>
        <span>{props.hint}</span>
      </div>
      <div className="min-h-0 flex-1 overflow-y-auto px-1 pb-1">{props.children}</div>
    </div>
  );
}

function Row(props: { title: string; active: boolean; onClick(): void; onDoubleClick(): void; children: React.ReactNode }) {
  return (
    <div
      title={props.title}
      onClick={props.onClick}
      onDoubleClick={props.onDoubleClick}
      className={clsx(
        "group flex cursor-default select-none items-start gap-1.5 rounded px-2 py-1",
        props.active ? "bg-sky-900/50 text-sky-100" : "hover:bg-neutral-800/70",
      )}
    >
      {props.children}
    </div>
  );
}

function NewTabBtn({ onClick }: { onClick(): void }) {
  return (
    <button
      title="在新终端标签里执行"
      onClick={onClick}
      onDoubleClick={(e) => e.stopPropagation()}
      className="hidden shrink-0 text-neutral-500 hover:text-neutral-200 group-hover:block"
    >
      <SquarePlus size={13} />
    </button>
  );
}

function Ago({ ms }: { ms: number | null }) {
  return <span className="shrink-0 text-[11px] text-neutral-500">{relativeTime(ms)}</span>;
}
