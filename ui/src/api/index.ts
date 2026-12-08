// Tauri 命令的类型化包装。命令名 / 参数与 src/main.rs 注册的一一对应。
import { Channel, invoke as tauriInvoke } from "@tauri-apps/api/core";
import { isTauri, mockInvoke } from "./mock";
import type {
  CargoTask,
  FileEntry,
  FileMatch,
  HistoryItem,
  HistoryDeletion,
  HistoryOutput,
  RecentRun,
  HookStatus,
  Project,
  ProjectsConfig,
  ResolvedLink,
  TermEvent,
} from "./types";

export * from "./types";

/** 浏览器里预览布局时走假数据（见 mock.ts），Tauri 里走真命令。 */
const invoke: typeof tauriInvoke = isTauri ? tauriInvoke : (cmd, args) => mockInvoke(cmd, args);

export const api = {
  projectFiles: (path: string) => invoke<FileEntry[]>("project_files", { path }),
  projectFindFiles: (roots: string[], query: string) => invoke<FileMatch[]>("project_find_files", { roots, query }),
  projectReadFile: (path: string) => invoke<string>("project_read_file", { path }),
  projectReadImage: (path: string) => invoke<ArrayBuffer>("project_read_image", { path }),
  projectsList: () => invoke<Project[]>("projects_list"),
  projectsRescan: () => invoke<Project[]>("projects_rescan"),
  projectsConfig: () => invoke<ProjectsConfig>("projects_config"),
  projectsAddRoot: (path: string) => invoke<Project[]>("projects_add_root", { path }),
  projectsAddManual: (path: string) => invoke<Project[]>("projects_add_manual", { path }),
  projectsRemove: (path: string) => invoke<Project[]>("projects_remove", { path }),

  tasksList: (projectPath: string) => invoke<CargoTask[]>("tasks_list", { projectPath }),

  historyList: (projectPath: string, limit?: number) =>
    invoke<HistoryItem[]>("history_list", { projectPath, limit }),
  historyRecent: (projectPaths: string[]) => invoke<RecentRun[]>("history_recent", { projectPaths }),
  historyDelete: (deletion: HistoryDeletion) => invoke<void>("history_delete", { deletion }),
  historyOutput: (id: string) => invoke<HistoryOutput | null>("history_output", { id }),
  historyHookStatus: () => invoke<HookStatus>("history_hook_status"),
  historyInstallHook: () => invoke<HookStatus>("history_install_hook"),

  termSpawn: (cwd: string, cols: number, rows: number, onEvent: Channel<TermEvent>, command?: string, projectPath?: string, skipHistory?: boolean) =>
    invoke<number>("term_spawn", { cwd, cols, rows, onEvent, command, projectPath, skipHistory }),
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
