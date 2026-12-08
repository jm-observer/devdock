// 归属：terminal 子任务。对外契约（App 只依赖这些）：
//   <TerminalArea ref projectPath onCwdChange />
//   ref.run(cmd)  在当前项目的新终端里执行命令
// 切换项目时，其它项目的终端标签不卸载（隐藏），进程保持。
// 每个 xterm 实例创建后必须调用 links 模块的 attachLinks(term, ctx)（在 session.ts 里调）。
import { forwardRef, useCallback, useEffect, useImperativeHandle, useRef, useState } from "react";
import { Plus, SquareTerminal, X } from "lucide-react";
import clsx from "clsx";
import type { Theme } from "../theme";
import { baseName } from "./osc";
import { TermSession, type StartupCommand } from "./session";

export interface TerminalAreaHandle {
  run(cmd: string, project?: string, cwd?: string): void;
  activate(project: string, key: string): void;
}

export interface TerminalAreaProps {
  projectPath: string | null;
  theme?: Theme;
  /** 活动终端上报的 cwd 变化（OSC 7 / 9;9），用于底栏显示 */
  onCwdChange?(cwd: string): void;
  /** 某个终端出了提示符（上一条命令已由 hook 写进历史），用于刷新命令面板 */
  onPrompt?(projectPath: string): void;
  onRun?(project: string, key: string, id: string | null): void;
}

interface TabInfo {
  key: string;
  /** 项目内序号，标签上显示 */
  no: number;
  cwd: string;
  exited: boolean;
}

interface ProjectTabs {
  tabs: TabInfo[];
  active: string | null;
  nextNo: number;
}

let keySeq = 0;

export const TerminalArea = forwardRef<TerminalAreaHandle, TerminalAreaProps>(function TerminalArea(
  { projectPath, theme = "dark", onCwdChange, onPrompt, onRun },
  ref,
) {
  const [byProject, setByProject] = useState<Record<string, ProjectTabs>>({});
  const sessions = useRef(new Map<string, TermSession>());
  // 开发态调试入口：WebView2 远程调试（CDP）时可直接读各终端的 xterm 缓冲区
  if ((import.meta as { env?: { DEV?: boolean } }).env?.DEV) (window as unknown as { __devdockTerms?: unknown }).__devdockTerms = sessions.current;
  // 回调里要读最新值（session 的回调是创建时绑定的）
  const latest = useRef({ projectPath, byProject, onCwdChange, onPrompt, onRun });
  latest.current = { projectPath, byProject, onCwdChange, onPrompt, onRun };

  const isActive = (s: TermSession) => {
    const { projectPath: pp, byProject: bp } = latest.current;
    return s.projectPath === pp && bp[pp]?.active === s.key;
  };

  const patchTab = useCallback((project: string, key: string, patch: Partial<TabInfo>) => {
    setByProject((prev) => {
      const pt = prev[project];
      if (!pt) return prev;
      return { ...prev, [project]: { ...pt, tabs: pt.tabs.map((t) => (t.key === key ? { ...t, ...patch } : t)) } };
    });
  }, []);

  /** 新建标签并设为活动。PTY 在挂载到 DOM 后启动。 */
  const newTab = useCallback(
    function openTab(project: string, startup?: StartupCommand) {
      const key = `t${++keySeq}`;
      const s = new TermSession(key, project, {
        onCwd: (sess, cwd) => {
          patchTab(sess.projectPath, sess.key, { cwd });
          if (isActive(sess)) latest.current.onCwdChange?.(cwd);
        },
        onPrompt: (sess) => latest.current.onPrompt?.(sess.projectPath),
        onRun: (sess, id) => latest.current.onRun?.(sess.projectPath, sess.key, id),
        onExit: (sess) => {
          latest.current.onRun?.(sess.projectPath, sess.key, null);
          patchTab(sess.projectPath, sess.key, { exited: true });
        },
        onRunLink: (sess, cmd) => openTab(sess.projectPath, { cmd, cwd: sess.cwd, skipHistory: true }),
      }, startup);
      sessions.current.set(key, s);
      setByProject((prev) => {
        const pt = prev[project] ?? { tabs: [], active: null, nextNo: 1 };
        return {
          ...prev,
          [project]: {
            tabs: [...pt.tabs, { key, no: pt.nextNo, cwd: s.cwd, exited: false }],
            active: key,
            nextNo: pt.nextNo + 1,
          },
        };
      });
    },
    [patchTab],
  );

  const closeTab = useCallback((project: string, key: string) => {
    sessions.current.get(key)?.dispose();
    sessions.current.delete(key);
    latest.current.onRun?.(project, key, null);
    setByProject((prev) => {
      const pt = prev[project];
      if (!pt) return prev;
      const idx = pt.tabs.findIndex((t) => t.key === key);
      const tabs = pt.tabs.filter((t) => t.key !== key);
      let active = pt.active;
      if (active === key) active = tabs[Math.min(idx, tabs.length - 1)]?.key ?? null;
      return { ...prev, [project]: { ...pt, tabs, active } };
    });
  }, []);

  const activate = useCallback((project: string, key: string) => {
    setByProject((prev) => {
      const pt = prev[project];
      if (!pt || pt.active === key) return prev;
      return { ...prev, [project]: { ...pt, active: key } };
    });
  }, []);

  useImperativeHandle(
    ref,
    () => ({
      run(cmd, project, cwd) {
        const path = project ?? latest.current.projectPath;
        if (path) newTab(path, { cmd, cwd: cwd ?? path });
      },
      activate,
    }),
    [newTab, activate],
  );

  const current = projectPath ? byProject[projectPath] : undefined;
  const activeKey = current?.active ?? null;

  // 活动终端变了（切项目 / 切标签）：重新 fit、聚焦、上报它的 cwd
  useEffect(() => {
    if (!activeKey) return;
    const s = sessions.current.get(activeKey);
    if (!s) return;
    s.scheduleFit();
    s.focus();
    latest.current.onCwdChange?.(s.cwd);
  }, [activeKey]);

  const allTabs = Object.entries(byProject).flatMap(([project, pt]) =>
    pt.tabs.map((t) => ({ project, tab: t, visible: project === projectPath && pt.active === t.key })),
  );

  return (
    <div className="flex h-full min-h-0 flex-col bg-neutral-950">
      {projectPath && (
        <div className="flex h-8 shrink-0 items-stretch border-b border-neutral-800 text-xs">
          <div className="flex min-w-0 items-stretch overflow-x-auto">
            {current?.tabs.map((t) => (
              <div
                key={t.key}
                title={t.cwd}
                onMouseDown={(e) => {
                  if (e.button === 1) {
                    e.preventDefault();
                    closeTab(projectPath, t.key);
                  }
                }}
                onClick={() => activate(projectPath, t.key)}
                className={clsx(
                  "group flex max-w-[200px] cursor-pointer items-center gap-1 border-r border-neutral-800 px-2",
                  t.key === activeKey ? "bg-neutral-800 text-neutral-100" : "text-neutral-400 hover:bg-neutral-900",
                  t.exited && "italic text-neutral-500",
                )}
              >
                <SquareTerminal size={13} className="shrink-0" />
                <span className="truncate">
                  {t.no} · {baseName(t.cwd)}
                </span>
                <button
                  className="ml-1 rounded p-0.5 opacity-50 hover:bg-neutral-700 hover:opacity-100"
                  title="关闭终端"
                  onClick={(e) => {
                    e.stopPropagation();
                    closeTab(projectPath, t.key);
                  }}
                >
                  <X size={12} />
                </button>
              </div>
            ))}
          </div>
          <button
            className="px-2 text-neutral-400 hover:bg-neutral-900 hover:text-neutral-100"
            title="新建终端"
            onClick={() => newTab(projectPath)}
          >
            <Plus size={14} />
          </button>
        </div>
      )}
      <div className="relative min-h-0 flex-1">
        {allTabs.map(({ tab, visible }) => {
          const s = sessions.current.get(tab.key);
          return s ? <TermHost key={tab.key} session={s} visible={visible} theme={theme} /> : null;
        })}
        {(!projectPath || !current?.tabs.length) && (
          <div className="absolute inset-0 flex items-center justify-center text-sm text-neutral-500">
            {projectPath ? (
              <button
                className="flex items-center gap-2 rounded border border-neutral-700 px-3 py-2 hover:bg-neutral-900 hover:text-neutral-200"
                onClick={() => newTab(projectPath)}
              >
                <Plus size={14} /> 新建终端
              </button>
            ) : (
              "选择左侧项目后打开终端"
            )}
          </div>
        )}
      </div>
    </div>
  );
});

function TermHost({ session, visible, theme }: { session: TermSession; visible: boolean; theme: Theme }) {
  const el = useRef<HTMLDivElement>(null);
  useEffect(() => session.setTheme(theme), [session, theme]);
  useEffect(() => {
    if (el.current) session.attach(el.current);
    // 不在 cleanup 里 dispose：StrictMode 会假卸载一次；真正关闭由 closeTab 负责
  }, [session]);
  return <div ref={el} className={clsx("absolute inset-0 px-1 pt-1", !visible && "hidden")} />;
}
