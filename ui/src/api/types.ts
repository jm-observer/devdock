// 镜像 src/model.rs —— 两边逐字段一致，改这里先改 docs/design.md。
// 时间一律 Unix 毫秒。

export type ProjectKind = "cargo" | "cargo_make" | "git" | "manual";

export interface FileEntry {
  name: string;
  path: string;
  isDir: boolean;
}

export interface FileMatch {
  projectPath: string;
  path: string;
  relativePath: string;
}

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
  sourceLine: number;
}

export interface HistoryItem {
  runId?: string | null;
  cmd: string;
  lastRun: number;
  count: number;
  lastCwd: string;
}

export interface RecentRun extends HistoryItem {
  projectPath: string;
}

export type HistoryDeletion =
  | { kind: "project"; projectPath: string; cmd: string; through: number }
  | { kind: "run"; cwd: string; cmd: string; ts: number; runId: string | null };

export interface HistoryOutput {
  path: string;
  text: string;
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
  | { type: "run"; id: string | null }
  | { type: "exit"; code: number | null };
