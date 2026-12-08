// 归属：主会话（布局与集成）。各面板在 src/panels/，终端在 src/terminal/。
import { useCallback, useEffect, useRef, useState } from "react";
import { Folder, GitBranch } from "lucide-react";
import { api, type CargoTask, type FileMatch, type HistoryDeletion, type HistoryItem, type HookStatus, type Project, type RecentRun } from "./api";
import { CommandPanel } from "./panels/CommandPanel";
import { ContentPane } from "./panels/ContentPane";
import type { Selection } from "./panels/selection";
import { SplitV } from "./panels/SplitV";
import { ProjectList } from "./panels/ProjectList";
import { TerminalArea, type TerminalAreaHandle } from "./terminal/TerminalArea";
import type { Theme } from "./theme";

const SELECTED_KEY = "devdock.selectedProject";
const THEME_KEY = "devdock.theme";
const RECENT_FILES_KEY = "devdock.recentFiles";
const RECENT_FILES_LIMIT = 50;
const EMPTY_COMMANDS = { tasks: [], tasksError: null, history: [] };

export default function App() {
  const termRef = useRef<TerminalAreaHandle>(null);
  const [projects, setProjects] = useState<Project[]>([]);
  const [scanning, setScanning] = useState(false);
  const scanInFlight = useRef(false);
  const [selected, setSelected] = useState<string | null>(() => localStorage.getItem(SELECTED_KEY));
  const [commands, setCommands] = useState<{
    path: string;
    tasks: CargoTask[];
    tasksError: string | null;
    history: HistoryItem[];
  } | null>(null);
  const { tasks, tasksError, history } = commands?.path === selected ? commands : EMPTY_COMMANDS;
  const selectedPath = useRef(selected);
  selectedPath.current = selected;
  const requestId = useRef(0);
  const [hook, setHook] = useState<HookStatus | null>(null);
  const [cwd, setCwd] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [selection, setSelection] = useState<Selection>(null);
  const [recentFiles, setRecentFiles] = useState<FileMatch[]>(() => {
    try {
      const stored: unknown = JSON.parse(localStorage.getItem(RECENT_FILES_KEY) ?? "[]");
      if (Array.isArray(stored)) {
        return stored.filter((entry): entry is FileMatch => entry && typeof entry.path === "string"
          && typeof entry.projectPath === "string" && typeof entry.relativePath === "string").slice(0, RECENT_FILES_LIMIT);
      }
    } catch {
      return [];
    }
    return [];
  });
  const [editorMaximized, setEditorMaximized] = useState(false);
  const [theme, setTheme] = useState<Theme>(() => localStorage.getItem(THEME_KEY) === "light" ? "light" : "dark");
  const [showRecent, setShowRecent] = useState(false);
  const [recent, setRecent] = useState<RecentRun[]>([]);
  const [historyRevision, setHistoryRevision] = useState(0);
  const [running, setRunning] = useState<Record<string, { id: string; project: string }>>({});

  const report = useCallback((e: unknown) => setError(String(e)), []);
  useEffect(() => {
    document.documentElement.dataset.theme = theme;
    localStorage.setItem(THEME_KEY, theme);
  }, [theme]);

  useEffect(() => {
    if (!editorMaximized) return;
    const restore = (event: KeyboardEvent) => {
      if (event.key === "Escape" && !event.defaultPrevented) setEditorMaximized(false);
    };
    window.addEventListener("keydown", restore);
    return () => window.removeEventListener("keydown", restore);
  }, [editorMaximized]);

  useEffect(() => {
    localStorage.setItem(RECENT_FILES_KEY, JSON.stringify(recentFiles));
  }, [recentFiles]);

  const openFile = (file: Extract<Selection, { kind: "file" }>, projectPath?: string) => {
    setSelection(file);
    const path = file.path.replace(/\\/g, "/");
    const root = projects.reduce<string | undefined>((best, project) => {
      const prefix = project.path.replace(/\\/g, "/").replace(/\/$/, "") + "/";
      if (!path.toLowerCase().startsWith(prefix.toLowerCase())) return best;
      if (projectPath === project.path || (!best || (best !== projectPath && project.path.length > best.length))) return project.path;
      return best;
    }, undefined);
    if (!root) return;
    const relativePath = path.slice(root.replace(/[\\/]$/, "").length + 1);
    setRecentFiles((previous) => [
      { path: file.path, projectPath: root, relativePath },
      ...previous.filter((entry) => entry.path.replace(/\\/g, "/").toLowerCase() !== path.toLowerCase()),
    ].slice(0, RECENT_FILES_LIMIT));
  };
  const selectProject = (path: string) => {
    if (path !== selected || showRecent) setSelection(null);
    setSelected(path);
    setShowRecent(false);
  };

  // 项目列表：先拿缓存，空则扫一遍
  const rescan = useCallback(async () => {
    if (scanInFlight.current) return;
    scanInFlight.current = true;
    setScanning(true);
    try {
      setProjects(await api.projectsRescan());
    } catch (e) {
      report(e);
    } finally {
      scanInFlight.current = false;
      setScanning(false);
    }
  }, [report]);

  useEffect(() => {
    api
      .projectsList()
      .then((list) => (list.length > 0 ? setProjects(list) : rescan()))
      .catch(report);
    api.historyHookStatus().then(setHook).catch(report);
  }, [rescan, report]);

  useEffect(() => {
    const timer = window.setInterval(rescan, 60_000);
    return () => window.clearInterval(timer);
  }, [rescan]);

  useEffect(() => {
    if (!showRecent) return;
    let active = true;
    let pending = false;
    const refresh = async () => {
      if (pending) return;
      pending = true;
      try {
        const rows = await api.historyRecent(projects.map((project) => project.path));
        if (active) setRecent(rows);
      } catch (error) {
        if (active) report(error);
      } finally {
        pending = false;
      }
    };
    void refresh();
    const timer = window.setInterval(refresh, 2_000);
    return () => { active = false; window.clearInterval(timer); };
  }, [showRecent, projects, running, historyRevision, report]);

  // 选中项目失效（被移除 / 首次启动）时落到第一个
  useEffect(() => {
    if (projects.length && (!selected || !projects.some((p) => p.path === selected))) {
      setSelected(projects[0].path);
      setSelection(null);
    }
  }, [projects, selected]);

  useEffect(() => {
    if (selected) localStorage.setItem(SELECTED_KEY, selected);
    setCwd(null);
  }, [selected]);

  const refreshCommands = useCallback(async () => {
    if (!selected || selected !== selectedPath.current) return;
    const id = ++requestId.current;
    const [t, h] = await Promise.allSettled([api.tasksList(selected), api.historyList(selected, 200)]);
    if (id !== requestId.current || selected !== selectedPath.current) return;
    setCommands((previous) => ({
      path: selected,
      tasks: t.status === "fulfilled" ? t.value : [],
      tasksError: t.status === "rejected" ? String(t.reason) : null,
      history: h.status === "fulfilled" ? h.value : previous?.path === selected ? previous.history : [],
    }));
    if (h.status === "rejected") report(h.reason);
  }, [selected, report]);

  useEffect(() => {
    setCommands(null);
    void refreshCommands();
    return () => { requestId.current++; };
  }, [refreshCommands, historyRevision]);

  const deleteHistory = async (deletion: HistoryDeletion) => {
    await api.historyDelete(deletion);
    setSelection((current) => {
      if (current?.kind !== "history" || current.cmd !== deletion.cmd) return current;
      if (deletion.kind === "project") {
        const matches = current.run
          ? current.run.projectPath === deletion.projectPath && current.run.lastRun <= deletion.through
          : selectedPath.current === deletion.projectPath;
        return matches ? null : current;
      }
      const item = current.run ?? history.find((entry) => entry.cmd === current.cmd);
      const matches = deletion.runId
        ? item?.runId === deletion.runId
        : !item?.runId && item?.lastRun === deletion.ts && item?.lastCwd === deletion.cwd;
      return matches ? null : current;
    });
    setHistoryRevision((revision) => revision + 1);
  };

  // 历史由 hook 在命令提交时写入：窗口回到前台时刷新一次
  useEffect(() => {
    const onFocus = () => refreshCommands();
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  }, [refreshCommands]);

  const run = useCallback(
    (cmd: string) => {
      if (selected !== selectedPath.current) return;
      termRef.current?.run(cmd);
      // hook 在回车时写历史，稍等再刷新排序
      setTimeout(refreshCommands, 800);
    },
    [selected, refreshCommands],
  );

  // 终端每出一次提示符，上一条命令已由 hook 写进历史：刷新当前项目的命令面板（合并 300ms 内的多次）
  const promptTimer = useRef<number | undefined>(undefined);
  const onPrompt = useCallback(
    (path: string) => {
      if (path !== selected) return;
      window.clearTimeout(promptTimer.current);
      promptTimer.current = window.setTimeout(refreshCommands, 300);
    },
    [selected, refreshCommands],
  );

  useEffect(() => () => window.clearTimeout(promptTimer.current), []);

  const onTerminalRun = (path: string, key: string, id: string | null) => {
    setRunning((previous) => {
      if (id) return { ...previous, [key]: { id, project: path } };
      if (!(key in previous)) return previous;
      const next = { ...previous };
      delete next[key];
      return next;
    });
    onPrompt(path);
  };
  const runningIds = new Set(Object.values(running).map((entry) => entry.id));
  const selectCommand = (next: Selection) => {
    if (next?.kind === "file") {
      openFile(next, selected ?? undefined);
      return;
    }
    if (next?.kind === "history") {
      const runId = (next.run ?? history.find((item) => item.cmd === next.cmd))?.runId;
      const tab = Object.entries(running).find(([, entry]) => entry.id === runId);
      if (tab) {
        const [key, { project }] = tab;
        setSelected(project);
        termRef.current?.activate(project, key);
      }
    }
    setSelection(next);
  };

  const withList = (p: Promise<Project[]>) => p.then(setProjects).catch(report);
  const project = projects.find((p) => p.path === selected) ?? null;

  return (
    <div className="flex h-full flex-col">
      <div className="min-h-0 flex-1">
        <SplitV
          storageKey="devdock.splitTop"
          defaultRatio={0.5}
          topMaximized={editorMaximized}
          top={
            <div className={`grid h-full ${editorMaximized ? "grid-cols-1" : "grid-cols-[220px_300px_minmax(0,1fr)]"}`}>
              <aside hidden={editorMaximized} className="min-h-0 border-r border-neutral-800">
                <ProjectList
                  projects={projects}
                  selected={selected}
                  loading={scanning}
                  recentFiles={recentFiles}
                  onOpenFile={(path, projectPath) => openFile({ kind: "file", path }, projectPath)}
                  onSelect={selectProject}
                  onAddRoot={(p) => withList(api.projectsAddRoot(p))}
                  onAddManual={(p) => withList(api.projectsAddManual(p)).then(() => selectProject(p))}
                  onRemove={(p) => withList(api.projectsRemove(p))}
                  onRescan={rescan}
                />
              </aside>
              <section hidden={editorMaximized} className="min-h-0 border-r border-neutral-800">
                {project ? (
                  <CommandPanel
                    projectPath={project.path}
                    hasMakefile={project.hasMakefile}
                    tasks={tasks}
                    tasksError={tasksError}
                    history={history}
                    recent={recent}
                    showRecent={showRecent}
                    onShowRecent={setShowRecent}
                    runningIds={runningIds}
                    hook={hook}
                    selection={selection}
                    onSelect={selectCommand}
                    onRunRecent={(entry) => termRef.current?.run(entry.cmd, entry.projectPath, entry.lastCwd)}
                    onDeleteHistory={deleteHistory}
                    onRun={run}
                    onInstallHook={() => api.historyInstallHook().then(setHook).catch(report)}
                  />
                ) : (
                  <div className="p-4 text-xs text-neutral-500">先在左边选一个项目</div>
                )}
              </section>
              <section className="min-h-0 min-w-0">
                <ContentPane selection={selection} tasks={tasks} history={history} runningIds={runningIds} onRun={run}
                  onOpenFile={(path, fragment) => openFile({ kind: "file", path, fragment })}
                  maximized={editorMaximized} onToggleMaximized={() => setEditorMaximized((value) => !value)}
                  onRunRecent={(entry) => termRef.current?.run(entry.cmd, entry.projectPath, entry.lastCwd)} />
              </section>
            </div>
          }
          bottom={<TerminalArea ref={termRef} projectPath={selected} theme={theme} onCwdChange={setCwd} onPrompt={onPrompt} onRun={onTerminalRun} />}
        />
      </div>
      <footer className="flex items-center gap-4 border-t border-neutral-800 bg-neutral-900 px-3 py-1 text-[11px] text-neutral-500">
        <span className="flex items-center gap-1">
          <Folder size={12} />
          {cwd ?? project?.path ?? "—"}
        </span>
        {project?.gitBranch && (
          <span className="flex items-center gap-1">
            <GitBranch size={12} />
            {project.gitBranch}
          </span>
        )}
        <div className="ml-auto flex min-w-0 items-center gap-3">
          {error && <button className="truncate text-red-400" title="点击关闭" onClick={() => setError(null)}>{error}</button>}
          <label className="flex shrink-0 items-center gap-1.5">
            皮肤
            <select value={theme} onChange={(event) => setTheme(event.target.value === "light" ? "light" : "dark")}
              className="rounded border border-neutral-800 bg-neutral-950 px-1 py-0.5 text-neutral-200">
              <option value="dark">深色</option>
              <option value="light">白色</option>
            </select>
          </label>
        </div>
      </footer>
    </div>
  );
}
