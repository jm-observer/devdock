import { useEffect, useState } from "react";
import { ChevronDown, ChevronRight, FileText, Folder } from "lucide-react";
import { api, type FileEntry } from "../api";

interface Props {
  path: string;
  target?: string;
  onOpen(path: string): void;
}

export function ProjectFiles({ path, target, onOpen }: Props) {
  const targetKey = target?.replace(/\\/g, "/").toLowerCase();
  const [entries, setEntries] = useState<FileEntry[]>([]);
  const [error, setError] = useState("");
  const [expanded, setExpanded] = useState<Record<string, boolean>>({});
  const [loading, setLoading] = useState(true);

  useEffect(() => {
    let current = true;
    api.projectFiles(path)
      .then((files) => { if (current) setEntries(files); })
      .catch((e) => { if (current) setError(String(e)); })
      .finally(() => { if (current) setLoading(false); });
    return () => { current = false; };
  }, [path]);

  return (
    <div className="ml-2 border-l border-neutral-800 pl-1 text-xs">
      {loading || error || !entries.length ? (
        <div className="px-2 py-1 text-neutral-500">{loading ? "读取中…" : error || "空目录"}</div>
      ) : entries.map((entry) => {
        const entryKey = entry.path.replace(/\\/g, "/").toLowerCase();
        const open = expanded[entry.path] ?? (entry.isDir && targetKey?.startsWith(entryKey + "/"));
        const located = entryKey === targetKey;
        return (
        <div key={entry.path}>
          <button type="button" title={entry.path} aria-current={located ? "location" : undefined}
            ref={located ? (element) => element?.scrollIntoView({ block: "nearest" }) : undefined}
            aria-expanded={entry.isDir ? !!open : undefined}
            onClick={(event) => {
              if (entry.isDir) setExpanded((prev) => ({ ...prev, [entry.path]: !open }));
              else if (event.detail === 0) onOpen(entry.path);
            }}
            onDoubleClick={entry.isDir ? undefined : () => onOpen(entry.path)}
            className={`flex w-full select-none items-center gap-1 rounded px-1 py-0.5 text-left hover:bg-neutral-800 ${located ? "bg-sky-900/50 text-sky-100" : ""}`}>
            {entry.isDir ? <>
              {open ? <ChevronDown size={11} /> : <ChevronRight size={11} />}
              <Folder size={13} className="shrink-0 text-neutral-400" />
            </> : <FileText size={13} className="ml-[15px] shrink-0 text-neutral-500" />}
            <span className="truncate">{entry.name}</span>
          </button>
          {entry.isDir && open && <ProjectFiles path={entry.path} target={target} onOpen={onOpen} />}
        </div>
        );
      })}
    </div>
  );
}
