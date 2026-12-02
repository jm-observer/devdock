// 归属：主会话（布局与集成）。各面板在 src/panels/，终端在 src/terminal/。
import { useCallback, useEffect, useRef, useState } from "react";
import { Folder, GitBranch } from "lucide-react";
import { api, type CargoTask, type HistoryItem, type HookStatus, type Project } from "./api";
import { CommandPanel } from "./panels/CommandPanel";
import { ContentPane } from "./panels/ContentPane";
import type { Selection } from "./panels/selection";
import { SplitV } from "./panels/SplitV";
import { ProjectList } from "./panels/ProjectList";
import { TerminalArea, type TerminalAreaHandle } from "./terminal/TerminalArea";

const SELECTED_KEY = "devdock.selectedProject";
const EMPTY_COMMANDS = { tasks: [], tasksError: null, history: [] };

export default function App() {
  const termRef = useRef<TerminalAreaHandle>(null);
  const [projects, setProjects] = useState<Project[]>([]);
  const [scanning, setScanning] = useState(false);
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

  const report = useCallback((e: unknown) => setError(String(e)), []);

  // 项目列表：先拿缓存，空则扫一遍
  const rescan = useCallback(async () => {
    setScanning(true);
    try {
      setProjects(await api.projectsRescan());
    } catch (e) {
      report(e);
    } finally {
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

  // 选中项目失效（被移除 / 首次启动）时落到第一个
  useEffect(() => {
    if (projects.length === 0) return;
    if (!selected || !projects.some((p) => p.path === selected)) setSelected(projects[0].path);
  }, [projects, selected]);

  useEffect(() => {
    if (selected) localStorage.setItem(SELECTED_KEY, selected);
    setCwd(null);
    setSelection(null);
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
  }, [refreshCommands]);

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

  const withList = (p: Promise<Project[]>) => p.then(setProjects).catch(report);
  const project = projects.find((p) => p.path === selected) ?? null;

  return (
    <div className="flex h-full flex-col">
      <div className="min-h-0 flex-1">
        <SplitV
          storageKey="devdock.splitTop"
          defaultRatio={0.5}
          top={
            <div className="grid h-full grid-cols-[220px_300px_minmax(0,1fr)]">
              <aside className="min-h-0 border-r border-neutral-800">
                <ProjectList
                  projects={projects}
                  selected={selected}
                  loading={scanning}
                  onSelect={setSelected}
                  onAddRoot={(p) => withList(api.projectsAddRoot(p))}
                  onAddManual={(p) => withList(api.projectsAddManual(p)).then(() => setSelected(p))}
                  onRemove={(p) => withList(api.projectsRemove(p))}
                  onRescan={rescan}
                />
              </aside>
              <section className="min-h-0 border-r border-neutral-800">
                {project ? (
                  <CommandPanel
                    hasMakefile={project.hasMakefile}
                    tasks={tasks}
                    tasksError={tasksError}
                    history={history}
                    hook={hook}
                    selection={selection}
                    onSelect={setSelection}
                    onRun={run}
                    onInstallHook={() => api.historyInstallHook().then(setHook).catch(report)}
                  />
                ) : (
                  <div className="p-4 text-xs text-neutral-500">先在左边选一个项目</div>
                )}
              </section>
              <section className="min-h-0 min-w-0">
                <ContentPane selection={selection} tasks={tasks} history={history} onRun={run} />
              </section>
            </div>
          }
          bottom={<TerminalArea ref={termRef} projectPath={selected} onCwdChange={setCwd} onPrompt={onPrompt} />}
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
        {error && (
          <button className="ml-auto truncate text-red-400" title="点击关闭" onClick={() => setError(null)}>
            {error}
          </button>
        )}
      </footer>
    </div>
  );
}
