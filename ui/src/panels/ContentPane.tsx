// 内容区：项目文件、任务原文和命令详情。
import { useEffect, useMemo, useRef, useState } from "react";
import { api } from "../api";
import { FileText, Maximize2, Minimize2, Play } from "lucide-react";
import type { CargoTask, HistoryItem, HistoryOutput, RecentRun, ResolvedLink } from "../api";
import { extractCandidates } from "../links/extract";
import { toast } from "../links/menu";
import { LinkResolver } from "../links/resolver";
import { isMarkdown, MarkdownPreview } from "./MarkdownPreview";
import type { Selection } from "./selection";
import { relativeTime } from "./time";

const MARKDOWN_SCALE_KEY = "devdock.markdownScale";
const MARKDOWN_SCALES = ["90", "100", "115", "130", "150"];

interface Props {
  selection: Selection;
  tasks: CargoTask[];
  history: HistoryItem[];
  runningIds: ReadonlySet<string>;
  onRun(cmd: string): void;
  onRunRecent(entry: RecentRun): void;
  maximized?: boolean;
  onToggleMaximized?(): void;
  onOpenFile?(path: string, fragment?: string): void;
}

export function ContentPane({ selection, tasks, history, onRun, onRunRecent, runningIds,
  maximized = false, onToggleMaximized, onOpenFile }: Props) {
  const resizeLabel = maximized ? "还原编辑区" : "最大化编辑区";
  const layoutToggle = onToggleMaximized && <button type="button" title={resizeLabel} aria-label={resizeLabel}
    aria-pressed={maximized} onClick={onToggleMaximized}
    className="shrink-0 rounded border border-neutral-800 p-1.5 text-neutral-400 hover:bg-neutral-800 hover:text-neutral-100">
    {maximized ? <Minimize2 size={13} /> : <Maximize2 size={13} />}
  </button>;
  if (selection?.kind === "file") return <FileView key={JSON.stringify([selection.path, selection.line])}
    selection={selection} layoutToggle={layoutToggle} onOpenFile={onOpenFile} />;
  if (selection?.kind === "task") {
    const t = tasks.find((x) => x.name === selection.name);
    if (t) return <TaskView task={t} onRun={onRun} layoutToggle={layoutToggle} />;
  }
  if (selection?.kind === "history") {
    const recent = selection.run;
    const item = recent ?? history.find((x) => x.cmd === selection.cmd);
    if (item) return <HistoryView item={item} onRun={recent ? () => onRunRecent(recent) : onRun}
      running={!!item.runId && runningIds.has(item.runId)} layoutToggle={layoutToggle} />;
  }
  return (
    <div className="relative flex h-full flex-col items-center justify-center gap-2 text-xs text-neutral-500">
      {maximized && <div className="absolute right-3 top-2">{layoutToggle}</div>}
      <FileText size={22} className="text-neutral-700" />
      单击中栏的命令查看内容
    </div>
  );
}

function FileView({ selection, layoutToggle, onOpenFile }: {
  selection: Extract<Selection, { kind: "file" }>;
  layoutToggle: React.ReactNode;
  onOpenFile: Props["onOpenFile"];
}) {
  const markdown = isMarkdown(selection.path);
  const [source, setSource] = useState(Boolean(selection.line));
  const [markdownScale, setMarkdownScale] = useState(() => {
    const saved = localStorage.getItem(MARKDOWN_SCALE_KEY);
    return saved && MARKDOWN_SCALES.includes(saved) ? saved : "100";
  });
  const preview = markdown && !source;
  const [content, setContent] = useState<string | null>(null);
  const [error, setError] = useState("");
  const target = useRef<HTMLSpanElement>(null);
  useEffect(() => {
    let current = true;
    api.projectReadFile(selection.path)
      .then((text) => { if (current) setContent(text); })
      .catch((e) => { if (current) setError(String(e)); });
    return () => { current = false; };
  }, [selection.path]);
  useEffect(() => {
    target.current?.scrollIntoView({ block: "center" });
  }, [content, selection, preview]);

  const lines = selection.line && content ? content.split(/\r?\n/) : [];
  const index = (selection.line ?? 0) - 1;
  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="flex shrink-0 items-center gap-2 border-b border-neutral-800 px-3 py-1.5 text-xs">
        <div title={selection.path} className="min-w-0 flex-1 truncate">{selection.path}</div>
        {markdown && <div role="group" aria-label="Markdown 显示方式"
          className="flex shrink-0 rounded border border-neutral-800 p-0.5">
          {[{ isSource: true, label: "源码" }, { isSource: false, label: "预览" }].map(({ isSource, label }) => (
            <button key={label} type="button" title={`查看${label}`} aria-pressed={source === isSource}
              onClick={() => setSource(isSource)} className={`rounded px-2 py-0.5 ${source === isSource
                ? "bg-neutral-800 text-neutral-100" : "text-neutral-400 hover:bg-neutral-900"}`}>
              {label}
            </button>
          ))}
        </div>}
        {preview && (
          <select aria-label="Markdown 字号" title="Markdown 字号" value={markdownScale}
            className="shrink-0 rounded border border-neutral-800 bg-neutral-900 px-1.5 py-1"
            onChange={(event) => {
              const scale = event.target.value;
              setMarkdownScale(scale);
              localStorage.setItem(MARKDOWN_SCALE_KEY, scale);
            }}>
            {MARKDOWN_SCALES.map((scale) => <option key={scale} value={scale}>{scale}%</option>)}
          </select>
        )}
        {layoutToggle}
      </div>
      {content === null ? <div className="p-4 text-xs text-neutral-400">{error || "读取中…"}</div> : (
        preview ? <MarkdownPreview content={content} path={selection.path} fragment={selection.fragment}
          fontScale={Number(markdownScale) / 100} onOpenFile={onOpenFile} /> :
        <pre tabIndex={0} className="min-h-0 flex-1 overflow-auto px-4 py-3 font-mono text-xs leading-5">
          {lines[index] === undefined ? content : <>
            {index > 0 && lines.slice(0, index).join("\n") + "\n"}
            <span ref={target} aria-current="location" className="bg-sky-900 text-sky-100">{lines[index] || " "}</span>
            {index + 1 < lines.length && "\n" + lines.slice(index + 1).join("\n")}
          </>}
        </pre>
      )}
    </div>
  );
}

function Header(props: { title: React.ReactNode; sub?: React.ReactNode; cmd: string; onRun: Props["onRun"]; layoutToggle: React.ReactNode }) {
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
        新标签执行
      </button>
      {props.layoutToggle}
    </div>
  );
}

function TaskView({ task: t, onRun, layoutToggle }: { task: CargoTask; onRun: Props["onRun"]; layoutToggle: React.ReactNode }) {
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
        layoutToggle={layoutToggle}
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

function HistoryView({ item: h, onRun, running, layoutToggle }: {
  item: HistoryItem; onRun: Props["onRun"]; running: boolean; layoutToggle: React.ReactNode;
}) {
  return (
    <div className="flex h-full min-h-0 flex-col">
      <Header title={<span className="font-mono">{h.cmd}</span>} sub={`共 ${h.count} 次 · 最近 ${relativeTime(h.lastRun)}`} cmd={h.cmd} onRun={onRun} layoutToggle={layoutToggle} />
      <dl className="grid grid-cols-[90px_minmax(0,1fr)] gap-y-1.5 px-4 py-3 text-xs">
        <dt className="text-neutral-500">最近执行目录</dt>
        <dd className="truncate font-mono">{h.lastCwd}</dd>
        <dt className="text-neutral-500">最近执行时间</dt>
        <dd>{new Date(h.lastRun).toLocaleString()}</dd>
      </dl>
      <OutputLog key={h.runId ?? ""} id={h.runId} cwd={h.lastCwd} running={running} />
    </div>
  );
}

function OutputLog({ id, cwd, running }: { id?: string | null; cwd: string; running: boolean }) {
  const [output, setOutput] = useState<HistoryOutput | null>(null);
  const [error, setError] = useState("");
  useEffect(() => {
    if (!id) return;
    let active = true;
    let pending = false;
    const update = async () => {
      if (pending) return;
      pending = true;
      try {
        const value = await api.historyOutput(id);
        if (active) { setOutput(value); setError(""); }
      } catch (e) {
        if (active) setError(String(e));
      } finally {
        pending = false;
      }
    };
    void update();
    const timer = running ? window.setInterval(update, 1_500) : undefined;
    return () => { active = false; window.clearInterval(timer); };
  }, [id, running]);

  return (
    <div className="flex min-h-0 flex-1 flex-col border-t border-neutral-800">
      <div className="flex items-center justify-between px-4 py-2 text-xs text-neutral-400">
        <span>{running ? "执行中" : "执行输出"}</span>
        {output && <button title={output.path} className="text-sky-400 hover:underline"
          onClick={() => api.linksReveal(output.path).catch((e) => toast(String(e)))}>定位日志文件</button>}
      </div>
      {!error && output?.text ? <LogText text={output.text} cwd={cwd} /> : (
        <div className="px-4 pb-3 font-mono text-xs leading-5">
          {error || (output ? "没有输出" : running ? "等待输出…" : "这次执行没有保存日志")}
        </div>
      )}
    </div>
  );
}

const LOG_LINE_HEIGHT = 20;
const LOG_OVERSCAN = 30;

function LogText({ text, cwd }: { text: string; cwd: string }) {
  // ConPTY 用单独的 CR 重绘进度行。预览里把这些更新分行，避免连成一条超长的文本。
  const lines = useMemo(() => text
    .replace(/\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)|\x1b\[[0-?]*[ -/]*[@-~]/g, "")
    .replace(/[\x00-\x08\x0b-\x0c\x0e-\x1f]/g, "")
    .split(/\r\n|\r|\n/), [text]);
  const scrollArea = useRef<HTMLDivElement>(null);
  const [scrollTop, setScrollTop] = useState(0);
  const [height, setHeight] = useState(0);
  const [resolved, setResolved] = useState<Record<string, ResolvedLink>>({});
  const resolver = useMemo(() => new LinkResolver(api.linksResolve), []);
  useEffect(() => {
    const area = scrollArea.current!;
    const measure = () => setHeight(area.clientHeight);
    const observer = new ResizeObserver(measure);
    observer.observe(area);
    measure();
    return () => observer.disconnect();
  }, []);

  const top = Math.min(scrollTop, Math.max(0, lines.length * LOG_LINE_HEIGHT - height));
  const first = Math.max(0, Math.floor(top / LOG_LINE_HEIGHT) - LOG_OVERSCAN);
  const end = Math.min(lines.length, Math.ceil((top + height) / LOG_LINE_HEIGHT) + LOG_OVERSCAN);
  const visible = useMemo(() => lines.slice(first, end).map((line, offset) => ({
    line, index: first + offset, candidates: extractCandidates(line),
  })), [lines, first, end]);
  useEffect(() => {
    let active = true;
    const paths = [...new Set(visible.flatMap(({ candidates }) => candidates.map((match) => match.text)))];
    const resolve = async () => {
      const links: Record<string, ResolvedLink> = Object.create(null);
      for (let start = 0; active && start < paths.length; start += 100) {
        const batch = paths.slice(start, start + 100);
        const results = await resolver.resolve(cwd, batch);
        results.forEach((link, index) => { if (link) links[batch[index]] = link; });
      }
      if (active) setResolved(links);
    };
    void resolve().catch(() => {});
    return () => { active = false; };
  }, [visible, cwd, resolver]);

  return (
    <div ref={scrollArea} tabIndex={0} role="region" aria-label="执行输出"
      onScroll={(event) => setScrollTop(event.currentTarget.scrollTop)}
      className="min-h-0 flex-1 overflow-auto overscroll-contain [overflow-anchor:none] font-mono text-xs">
      <div className="w-max min-w-full px-4"
        style={{ paddingTop: first * LOG_LINE_HEIGHT, paddingBottom: (lines.length - end) * LOG_LINE_HEIGHT }}>
        {visible.map(({ line, index, candidates }) => {
          let offset = 0;
          const segments = candidates.flatMap((match) => {
            const link = Object.prototype.hasOwnProperty.call(resolved, match.text) ? resolved[match.text] : undefined;
            if (!link) return [];
            const before = line.slice(offset, match.start);
            offset = match.end;
            return [before, <button key={match.start} title={link.path} className="inline text-sky-400 underline"
              onClick={() => api.linksOpen(link.path, link.line, link.col).catch((e) => toast(String(e)))}>{match.text}</button>];
          });
          return <div key={index} className="whitespace-pre"
            style={{ height: LOG_LINE_HEIGHT, lineHeight: `${LOG_LINE_HEIGHT}px` }}>{segments}{line.slice(offset)}</div>;
        })}
      </div>
    </div>
  );
}
