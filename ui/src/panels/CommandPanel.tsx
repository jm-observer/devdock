import clsx from "clsx";
import { CornerDownRight, Play, SquarePlus, TerminalSquare } from "lucide-react";
import { showMenu } from "../links/menu";
import type { CargoTask, HistoryDeletion, HistoryItem, HookStatus, RecentRun } from "../api";
import type { Selection } from "./selection";
import { relativeTime } from "./time";

interface Props {
  projectPath: string;
  hasMakefile: boolean;
  tasks: CargoTask[];
  tasksError: string | null;
  history: HistoryItem[];
  recent: RecentRun[];
  showRecent: boolean;
  runningIds: ReadonlySet<string>;
  onShowRecent(recent: boolean): void;
  onRunRecent(entry: RecentRun): void;
  onDeleteHistory(deletion: HistoryDeletion): Promise<void>;
  hook: HookStatus | null;
  selection: Selection;
  onSelect(sel: Selection): void;
  onRun(cmd: string): void;
  onInstallHook(): void;
}

export function CommandPanel(props: Props) {
  const { tasks, history, onRun, selection, onSelect } = props;
  const deleteMenu = (event: React.MouseEvent, deletion: HistoryDeletion) => {
    event.preventDefault();
    showMenu(event.clientX, event.clientY, deletion.cmd, [
      { label: "删除记录", run: () => props.onDeleteHistory(deletion) },
    ]);
  };
  return (
    <div className="flex h-full min-h-0 flex-col">
      <div role="tablist" aria-label="命令列表" className="flex gap-2 border-b border-neutral-800 px-2 py-1 text-xs">
        <button role="tab" aria-selected={!props.showRecent} onClick={() => props.onShowRecent(false)}
          className={props.showRecent ? "text-neutral-500" : "text-sky-400"}>项目命令</button>
        <button role="tab" aria-selected={props.showRecent} onClick={() => props.onShowRecent(true)}
          className={props.showRecent ? "text-sky-400" : "text-neutral-500"}>所有项目 PowerShell</button>
      </div>
      {props.showRecent ? (
        <Section title="PowerShell 历史" hint="所有项目 · 按最近执行" grow>
          {props.recent.length === 0 && <div className="px-2 py-2 text-xs text-neutral-500">还没有记录。</div>}
          {props.recent.map((entry, index) => {
            const live = !!entry.runId && props.runningIds.has(entry.runId);
            const selectedRun = selection?.kind === "history" ? selection.run : undefined;
            const active = !!selectedRun && (entry.runId
              ? entry.runId === selectedRun.runId
              : entry.projectPath === selectedRun.projectPath && entry.cmd === selectedRun.cmd && entry.lastRun === selectedRun.lastRun);
            return (
              <Row key={entry.runId ?? index} title={entry.lastCwd} active={active}
                onContextMenu={(event) => deleteMenu(event, {
                  kind: "run", cmd: entry.cmd, cwd: entry.lastCwd, ts: entry.lastRun, runId: entry.runId ?? null,
                })}
                onClick={() => onSelect({ kind: "history", cmd: entry.cmd, run: entry })}
                onDoubleClick={() => { if (!live) props.onRunRecent(entry); }}>
                <TerminalSquare size={13} className="mt-0.5 shrink-0 text-neutral-600" />
                <div className="min-w-0 flex-1">
                  <div className="truncate font-mono text-xs">{entry.cmd}</div>
                  <div className="truncate text-[11px] text-neutral-500">{entry.projectPath}</div>
                </div>
                {live ? <span className="shrink-0 text-[11px] text-emerald-400">执行中</span> : <Ago ms={entry.lastRun} />}
              </Row>
            );
          })}
        </Section>
      ) : <>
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
              title={`${cmd}\n单击查看内容 · 双击在新标签执行 · 右键定位到文件`}
              onContextMenu={(event) => {
                event.preventDefault();
                const path = props.projectPath.replace(/[\\/]+$/, "") + "\\Makefile.toml";
                showMenu(event.clientX, event.clientY, cmd, [
                  { label: "定位到文件", run: () => onSelect({ kind: "file", path, line: t.sourceLine }) },
                ]);
              }}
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
              <NewTabBtn onClick={() => onRun(cmd)} />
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
            title={`${h.cmd}\n单击查看 · 双击在新标签执行`}
            onContextMenu={(event) => deleteMenu(event, {
              kind: "project", projectPath: props.projectPath, cmd: h.cmd, through: h.lastRun,
            })}
            active={selection?.kind === "history" && selection.cmd === h.cmd}
            onClick={() => onSelect({ kind: "history", cmd: h.cmd })}
            onDoubleClick={() => {
              if (!h.runId || !props.runningIds.has(h.runId)) onRun(h.cmd);
            }}
          >
            <TerminalSquare size={13} className="mt-0.5 shrink-0 text-neutral-600" />
            <span className="min-w-0 flex-1 truncate font-mono text-[12px]">{h.cmd}</span>
            <NewTabBtn onClick={() => onRun(h.cmd)} />
            {h.runId && props.runningIds.has(h.runId)
              ? <span className="shrink-0 text-[11px] text-emerald-400">执行中</span>
              : <Ago ms={h.lastRun} />}
          </Row>
        ))}
      </Section>
      </>}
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

function Row(props: { title: string; active: boolean; onClick(): void; onDoubleClick(): void; onContextMenu?: React.MouseEventHandler<HTMLDivElement>; children: React.ReactNode }) {
  return (
    <div
      title={props.title}
      onContextMenu={props.onContextMenu}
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
