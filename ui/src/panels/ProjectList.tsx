import { useMemo, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { Folder, FolderPlus, FolderSearch, GitBranch, Package, RefreshCw, Wrench, X } from "lucide-react";
import clsx from "clsx";
import type { Project, ProjectKind } from "../api";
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
  onSelect(path: string): void;
  onAddRoot(path: string): void;
  onAddManual(path: string): void;
  onRemove(path: string): void;
  onRescan(): void;
}

export function ProjectList(props: Props) {
  const { projects, selected, loading, onSelect } = props;
  const [filter, setFilter] = useState("");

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

  return (
    <div className="flex h-full flex-col">
      <div className="flex items-center gap-1 border-b border-neutral-800 px-2 py-1.5">
        <span className="flex-1 text-xs text-neutral-400">项目 {projects.length > 0 && `· ${projects.length}`}</span>
        <IconBtn title="添加扫描根目录" onClick={() => pick("root")}><FolderSearch size={15} /></IconBtn>
        <IconBtn title="添加单个项目目录" onClick={() => pick("manual")}><FolderPlus size={15} /></IconBtn>
        <IconBtn title="重新扫描" onClick={props.onRescan}>
          <RefreshCw size={15} className={clsx(loading && "animate-spin")} />
        </IconBtn>
      </div>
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
            <div
              key={p.path}
              title={p.path}
              onClick={() => onSelect(p.path)}
              className={clsx(
                "group flex cursor-default items-center gap-1.5 rounded px-2 py-1",
                active ? "bg-sky-900/50 text-sky-100" : "hover:bg-neutral-800/70",
              )}
            >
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
                className="hidden text-neutral-500 hover:text-neutral-200 group-hover:block"
              >
                <X size={13} />
              </button>
            </div>
          );
        })}
      </div>
    </div>
  );
}

export function IconBtn(props: { title: string; onClick(): void; children: React.ReactNode }) {
  return (
    <button
      title={props.title}
      onClick={props.onClick}
      className="rounded p-1 text-neutral-400 hover:bg-neutral-800 hover:text-neutral-100"
    >
      {props.children}
    </button>
  );
}
