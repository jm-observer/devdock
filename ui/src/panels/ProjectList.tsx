import { Fragment, useMemo, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { ChevronDown, ChevronRight, Folder, FolderPlus, FolderSearch, GitBranch, History, Package, RefreshCw, Search, Wrench, X } from "lucide-react";
import clsx from "clsx";
import { api, type FileMatch, type Project, type ProjectKind } from "../api";
import { showMenu } from "../links/menu";
import { ProjectFiles } from "./ProjectFiles";
import { relativeTime } from "./time";

const KIND_ICON: Record<ProjectKind, typeof Folder> = {
  cargo: Package,
  cargo_make: Wrench,
  git: GitBranch,
  manual: Folder,
};

interface Props {
  projects: Project[];
  selected: string | null;
  loading: boolean;
  recentFiles: FileMatch[];
  onOpenFile(path: string, projectPath: string): void;
  onSelect(path: string): void;
  onAddRoot(path: string): void;
  onAddManual(path: string): void;
  onRemove(path: string): void;
  onRescan(): void;
}

export function ProjectList(props: Props) {
  const { projects, selected, loading, onSelect } = props;
  const [filter, setFilter] = useState("");

  const [expanded, setExpanded] = useState<string | null>(null);
  const [filePanel, setFilePanel] = useState<"search" | "recent" | null>(null);
  const [located, setLocated] = useState<{ root: string; path: string; revision: number } | null>(null);

  const shown = useMemo(() => {
    const f = filter.trim().toLowerCase();
    return f ? projects.filter((p) => p.name.toLowerCase().includes(f) || p.path.toLowerCase().includes(f)) : projects;
  }, [projects, filter]);

  async function pick(kind: "root" | "manual") {
    const dir = await open({ directory: true, multiple: false, title: kind === "root" ? "选择扫描根目录" : "选择项目目录" });
    if (typeof dir !== "string") return;
    if (kind === "root") props.onAddRoot(dir);
    else props.onAddManual(dir);
  }

  function locate({ projectPath, path }: FileMatch) {
    setLocated((previous) => ({ root: projectPath, path, revision: (previous?.revision ?? 0) + 1 }));
    setExpanded(projectPath);
    setFilter("");
    setFilePanel(null);
    onSelect(projectPath);
    props.onOpenFile(path, projectPath);
  }

  const recent = props.recentFiles.filter((file) => projects.some((project) => project.path === file.projectPath));

  return (
    <div className="flex h-full flex-col">
      <div className="flex items-center gap-1 border-b border-neutral-800 px-2 py-1.5">
        <span className="flex-1 text-xs text-neutral-400">项目 {projects.length > 0 && `· ${projects.length}`}</span>
        <IconBtn title="搜索项目文件" expanded={filePanel === "search"} onClick={() => setFilePanel((panel) => panel === "search" ? null : "search")}><Search size={15} /></IconBtn>
        <IconBtn title="最近打开" expanded={filePanel === "recent"} onClick={() => setFilePanel((panel) => panel === "recent" ? null : "recent")}><History size={15} /></IconBtn>
        <IconBtn title="添加扫描根目录" onClick={() => pick("root")}><FolderSearch size={15} /></IconBtn>
        <IconBtn title="添加单个项目目录" onClick={() => pick("manual")}><FolderPlus size={15} /></IconBtn>
        <IconBtn title="重新扫描" onClick={props.onRescan}>
          <RefreshCw size={15} className={clsx(loading && "animate-spin")} />
        </IconBtn>
      </div>
      {filePanel === "search" && projects.length > 0 && <FileSearch projects={projects} selected={selected} onLocate={locate} />}
      {filePanel === "recent" && (
        <div aria-label="最近打开的文件" className="max-h-40 shrink-0 overflow-auto border-b border-neutral-800 px-2 py-1 text-xs">
          {recent.length === 0 && <div className="py-1 text-neutral-400">还没有打开过文件</div>}
          {recent.map((file) => (
            <button key={file.path} type="button" title={file.path}
              onClick={(event) => { if (event.detail === 0) locate(file); }}
              onDoubleClick={() => locate(file)}
              className="block w-full select-none rounded px-1 py-1 text-left hover:bg-neutral-800">
              <span className="block truncate">{file.relativePath.split(/[\\/]/).pop()}</span>
              <span className="block truncate text-neutral-400">
                {projects.find((project) => project.path === file.projectPath)?.name} / {file.relativePath}
              </span>
            </button>
          ))}
        </div>
      )}
      <input
        value={filter}
        onChange={(e) => setFilter(e.target.value)}
        placeholder="筛选项目"
        className="mx-2 my-1.5 rounded border border-neutral-800 bg-neutral-900 px-2 py-1 text-xs outline-none focus:border-neutral-600"
      />
      <div className="min-h-0 flex-1 overflow-y-auto px-1 pb-2">
        {shown.length === 0 && (
          <div className="px-2 py-6 text-center text-xs leading-6 text-neutral-500">
            {projects.length === 0 ? (
              <>
                还没有项目。
                <br />
                <button className="text-sky-400 hover:underline" onClick={() => pick("root")}>添加扫描根目录</button>
                ，比如 D:\git
              </>
            ) : (
              "没有匹配的项目"
            )}
          </div>
        )}
        {shown.map((p) => {
          const Icon = KIND_ICON[p.kind];
          const active = p.path === selected;
          return (
            <Fragment key={p.path}>
            <div
              title={p.path}
              onContextMenu={(event) => {
                event.preventDefault();
                showMenu(event.clientX, event.clientY, p.path, [
                  { label: "打开项目所在位置", run: () => api.linksReveal(p.path) },
                ]);
              }}
              onClick={() => onSelect(p.path)}
              onDoubleClick={() => setExpanded((current) => current === p.path ? null : p.path)}
              className={clsx(
                "group flex cursor-default select-none items-center gap-1.5 rounded px-2 py-1",
                active ? "bg-sky-900/50 text-sky-100" : "hover:bg-neutral-800/70",
              )}
            >
              {expanded === p.path ? <ChevronDown size={11} /> : <ChevronRight size={11} />}
              <Icon size={14} className="shrink-0 text-neutral-400" />
              <span className="min-w-0 flex-1 truncate">{p.name}</span>
              <span className="text-[11px] text-neutral-500 group-hover:hidden">
                {p.kind === "manual" && p.lastModified == null ? "手动" : relativeTime(p.lastModified)}
              </span>
              <button
                title="从列表移除（不删除文件）"
                onClick={(e) => {
                  e.stopPropagation();
                  props.onRemove(p.path);
                }}
                onDoubleClick={(e) => e.stopPropagation()}
                className="hidden text-neutral-500 hover:text-neutral-200 group-hover:block"
              >
                <X size={13} />
              </button>
            </div>
            {expanded === p.path && <ProjectFiles
              key={located?.root === p.path ? located.revision : 0}
              path={p.path}
              target={located?.root === p.path ? located.path : undefined}
              onOpen={(path) => { onSelect(p.path); props.onOpenFile(path, p.path); }}
            />}
            </Fragment>
          );
        })}
      </div>
    </div>
  );
}

function FileSearch({ projects, selected, onLocate }: {
  projects: Project[];
  selected: string | null;
  onLocate(result: FileMatch): void;
}) {
  const [results, setResults] = useState<FileMatch[]>([]);
  const [status, setStatus] = useState("");
  return (
    <form className="border-b border-neutral-800 p-2 text-xs" onSubmit={async (event) => {
      event.preventDefault();
      const query = String(new FormData(event.currentTarget).get("query") ?? "").trim();
      if (!query || status === "搜索中…") return;
      setStatus("搜索中…");
      setResults([]);
      try {
        const roots = projects.map((project) => project.path);
        const matches = await api.projectFindFiles(
          selected && roots.includes(selected) ? [selected, ...roots.filter((root) => root !== selected)] : roots,
          query,
        );
        setResults(matches);
        setStatus(matches.length ? "" : "没有找到文件");
      } catch (error) {
        setStatus(String(error));
      }
    }}>
      <div className="flex gap-1">
        <input autoFocus required name="query" aria-label="文件名或相对路径" placeholder="文件名或相对路径"
          className="min-w-0 flex-1 rounded bg-neutral-900 px-1" />
        <button disabled={status === "搜索中…"} className="rounded px-1 text-sky-400 disabled:text-neutral-500">搜索</button>
      </div>
      {status && <div role="status" className="mt-1 text-neutral-400">{status}</div>}
      <div className="max-h-40 overflow-auto">
        {results.map((result) => <button key={`${result.projectPath}|${result.path}`} type="button" title={result.path}
          className="block w-full select-none truncate py-1 text-left hover:bg-neutral-800"
          onClick={(event) => { if (event.detail === 0) onLocate(result); }}
          onDoubleClick={() => onLocate(result)}>
          {projects.find((project) => project.path === result.projectPath)?.name ?? result.projectPath} / {result.relativePath}
        </button>)}
      </div>
    </form>
  );
}

export function IconBtn(props: { title: string; expanded?: boolean; onClick(): void; children: React.ReactNode }) {
  return (
    <button
      title={props.title}
      aria-expanded={props.expanded}
      onClick={props.onClick}
      className="rounded p-1 text-neutral-400 hover:bg-neutral-800 hover:text-neutral-100"
    >
      {props.children}
    </button>
  );
}
