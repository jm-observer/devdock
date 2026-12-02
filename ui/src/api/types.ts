// 镜像 src/model.rs —— 两边逐字段一致，改这里先改 docs/design.md。
// 时间一律 Unix 毫秒。

export type ProjectKind = "cargo" | "cargo_make" | "git" | "manual";

export interface Project {
  path: string;
  name: string;
  kind: ProjectKind;
  lastModified: number | null;
  gitBranch: string | null;
  hasMakefile: boolean;
}

export interface ProjectsConfig {
  roots: string[];
  manual: string[];
  hidden: string[];
}

export interface CargoTask {
  name: string;
  description: string | null;
  category: string | null;
  aliasOf: string | null;
  lastRun: number | null;
  runCount: number;
  source: string;
}

export interface HistoryItem {
  cmd: string;
  lastRun: number;
  count: number;
  lastCwd: string;
}

export interface HookStatus {
  installedInProfile: boolean;
  historyFile: string;
  hookScript: string;
}

export type LinkKind = "executable" | "markdown" | "file" | "dir";

export interface ResolvedLink {
  path: string;
  kind: LinkKind;
  line: number | null;
  col: number | null;
}

export type TermEvent =
  | { type: "data"; bytes: number[] }
  | { type: "exit"; code: number | null };
