// Tauri 命令的类型化包装。命令名 / 参数与 src/main.rs 注册的一一对应。
import { Channel, invoke as tauriInvoke } from "@tauri-apps/api/core";
import { isTauri, mockInvoke } from "./mock";
import type {
  CargoTask,
  HistoryItem,
  HookStatus,
  Project,
  ProjectsConfig,
  ResolvedLink,
  TermEvent,
} from "./types";

export * from "./types";

/** 浏览器里预览布局时走假数据（见 mock.ts），Tauri 里走真命令。 */
const invoke: typeof tauriInvoke = isTauri ? tauriInvoke : (cmd) => mockInvoke(cmd);

export const api = {
  projectsList: () => invoke<Project[]>("projects_list"),
  projectsRescan: () => invoke<Project[]>("projects_rescan"),
  projectsConfig: () => invoke<ProjectsConfig>("projects_config"),
  projectsAddRoot: (path: string) => invoke<Project[]>("projects_add_root", { path }),
  projectsAddManual: (path: string) => invoke<Project[]>("projects_add_manual", { path }),
  projectsRemove: (path: string) => invoke<Project[]>("projects_remove", { path }),

  tasksList: (projectPath: string) => invoke<CargoTask[]>("tasks_list", { projectPath }),

  historyList: (projectPath: string, limit?: number) =>
    invoke<HistoryItem[]>("history_list", { projectPath, limit }),
  historyHookStatus: () => invoke<HookStatus>("history_hook_status"),
  historyInstallHook: () => invoke<HookStatus>("history_install_hook"),

  termSpawn: (cwd: string, cols: number, rows: number, onEvent: Channel<TermEvent>, command?: string) =>
    invoke<number>("term_spawn", { cwd, cols, rows, onEvent, command }),
  termWrite: (id: number, data: string) => invoke<void>("term_write", { id, data }),
  termResize: (id: number, cols: number, rows: number) =>
    invoke<void>("term_resize", { id, cols, rows }),
  termKill: (id: number) => invoke<void>("term_kill", { id }),

  linksResolve: (cwd: string, candidates: string[]) =>
    invoke<(ResolvedLink | null)[]>("links_resolve", { cwd, candidates }),
  linksOpen: (path: string, line?: number | null, col?: number | null) =>
    invoke<void>("links_open", { path, line, col }),
  linksReveal: (path: string) => invoke<void>("links_reveal", { path }),
};
