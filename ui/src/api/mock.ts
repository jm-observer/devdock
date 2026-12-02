// 仅在普通浏览器里（不在 Tauri 里）启用：给布局预览用的假数据。Tauri 里永远不走这里。
import type { CargoTask, HistoryItem, Project } from "./types";

const now = Date.now();
const min = (m: number) => now - m * 60_000;

const projects: Project[] = [
  { path: "D:\\git\\net-policy", name: "net-policy", kind: "cargo", lastModified: min(3), gitBranch: "main", hasMakefile: true },
  { path: "D:\\git\\toolkit", name: "toolkit", kind: "cargo", lastModified: min(60), gitBranch: "main", hasMakefile: true },
  { path: "D:\\git\\zuche-min", name: "zuche-min", kind: "cargo", lastModified: min(60 * 26), gitBranch: "dev", hasMakefile: true },
  { path: "D:\\git\\child-game", name: "child-game", kind: "cargo_make", lastModified: min(60 * 50), gitBranch: "main", hasMakefile: true },
  { path: "D:\\git\\docs", name: "docs", kind: "manual", lastModified: null, gitBranch: null, hasMakefile: false },
];

const tasks: CargoTask[] = [
  {
    name: "dev",
    description: "起 GUI 开发态（热重载）。注意 GUI 是瘦客户端，需另有 agent 在跑才连得上管道",
    category: null,
    aliasOf: null,
    lastRun: min(8),
    runCount: 14,
    source: '[tasks.dev]\ndescription = "起 GUI 开发态（热重载）"\ncwd = "crates/net-policy-gui"\ncommand = "cargo"\nargs = ["tauri", "dev"]',
  },
  {
    name: "package",
    description: "打包一体化 NSIS 安装程序（GUI + agent + 救援 CLI + mihomo）",
    category: null,
    aliasOf: null,
    lastRun: min(60 * 20),
    runCount: 6,
    source:
      '[tasks.package]\ndescription = "打包一体化 NSIS 安装程序"\ncommand = "pwsh"\nargs = ["-NoProfile", "-File", "${CARGO_MAKE_WORKING_DIRECTORY}/package-net-policy.ps1"]',
  },
  {
    name: "build",
    description: null,
    category: null,
    aliasOf: "package",
    lastRun: null,
    runCount: 0,
    source:
      '# `build` 是 `package` 的别名——**刻意的**，不是偷懒。\n# 它以前只跑 cargo tauri build，产出的包不含 agent。\n[tasks.build]\nalias = "package"',
  },
];

const history: HistoryItem[] = [
  { cmd: "cargo test -p net-policy-core", lastRun: min(3), count: 9, lastCwd: "D:\\git\\net-policy" },
  { cmd: "git status", lastRun: min(5), count: 41, lastCwd: "D:\\git\\net-policy" },
  { cmd: "cargo build --release", lastRun: min(12), count: 7, lastCwd: "D:\\git\\net-policy" },
  { cmd: ".\\target\\release\\np.exe status", lastRun: min(60), count: 3, lastCwd: "D:\\git\\net-policy" },
];

const table: Record<string, unknown> = {
  projects_list: projects,
  projects_rescan: projects,
  tasks_list: tasks,
  history_list: history,
  history_hook_status: { installedInProfile: false, historyFile: "", hookScript: "" },
};

export async function mockInvoke<T>(cmd: string): Promise<T> {
  if (cmd in table) return table[cmd] as T;
  throw new Error(`mock: ${cmd} 未模拟`);
}

export const isTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
