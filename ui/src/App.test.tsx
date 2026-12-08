import { act, type ComponentProps } from "react";
import { createRoot } from "react-dom/client";
import { expect, it, vi } from "vitest";
import App from "./App";
import { api, type CargoTask, type Project } from "./api";
import type { TerminalArea } from "./terminal/TerminalArea";

const { run, activate, terminal } = vi.hoisted(() => ({ run: vi.fn(), activate: vi.fn(), terminal: { props: undefined as ComponentProps<typeof TerminalArea> | undefined } }));
vi.mock("./terminal/TerminalArea", async () => {
  const { forwardRef, useImperativeHandle } = await import("react");
  return {
    TerminalArea: forwardRef(function Terminal(props: ComponentProps<typeof TerminalArea>, ref) {
      terminal.props = props;
      useImperativeHandle(ref, () => ({ run, activate }));
      return null;
    }),
  };
});
vi.mock("./api", () => ({
  api: {
    projectsList: vi.fn(),
    projectsRescan: vi.fn(),
    projectFiles: vi.fn().mockResolvedValue([{ name: "Makefile.toml", path: "A\\Makefile.toml", isDir: false }]),
    projectFindFiles: vi.fn(),
    projectReadFile: vi.fn().mockResolvedValue("# full file\n\n[tasks.dev]"),
    historyHookStatus: vi.fn().mockResolvedValue(null),
    historyList: vi.fn().mockResolvedValue([]),
    historyRecent: vi.fn().mockResolvedValue([]),
    historyDelete: vi.fn().mockResolvedValue(undefined),
    historyOutput: vi.fn(),
    linksResolve: vi.fn().mockResolvedValue([]),
    tasksList: vi.fn(),
  },
}));

function project(path: string): Project {
  return { path, name: path, kind: "cargo", lastModified: null, gitBranch: null, hasMakefile: true };
}

function task(name: string): CargoTask {
  return { name, description: null, category: null, aliasOf: null, lastRun: null, runCount: 0, source: "", sourceLine: 1 };
}

it("keeps the current project's commands when the previous request finishes late", async () => {
  Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true });
  vi.stubGlobal("localStorage", { getItem: (key: string) => key === "devdock.selectedProject" ? "A" : null, setItem: vi.fn() });

  vi.mocked(api.projectsList).mockResolvedValue([project("A"), project("B")]);
  let finishA!: (value: CargoTask[]) => void;
  const pendingA = new Promise<CargoTask[]>((resolve) => { finishA = resolve; });
  vi.mocked(api.tasksList).mockImplementation((path) => path === "A" ? pendingA : Promise.resolve([task("task-b")]));
  const host = document.createElement("div");
  document.body.append(host);
  const root = createRoot(host);
  try {
    await act(async () => root.render(<App />));
    const selectB = [...host.querySelectorAll("[title]")].find((e) => e.getAttribute("title") === "B");
    expect(selectB).toBeDefined();
    await act(async () => (selectB as HTMLElement).click());
    expect(host.textContent).toContain("task-b");
    await act(async () => finishA([task("task-a")]));
    expect(host.textContent).toContain("task-b");
    expect(host.textContent).not.toContain("task-a");
  } finally {
    await act(async () => root.unmount());
    host.remove();

    vi.unstubAllGlobals();
  }
});

it("finds files in another project and locates the result in its project tree", async () => {
  Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true });
  const storage = new Map([["devdock.selectedProject", "A"]]);
  vi.stubGlobal("localStorage", {
    getItem: (key: string) => storage.get(key) ?? null,
    setItem: (key: string, value: string) => { storage.set(key, value); },
  });
  vi.useFakeTimers();
  vi.mocked(api.projectsList).mockResolvedValue([project("A"), project("B")]);
  vi.mocked(api.projectsRescan).mockResolvedValue([project("A"), project("B")]);
  vi.mocked(api.tasksList).mockResolvedValue([]);
  vi.mocked(api.projectFindFiles).mockResolvedValue([{ projectPath: "B", path: "B\\Makefile.toml", relativePath: "Makefile.toml" }]);
  const file = { name: "Makefile.toml", path: "B\\Makefile.toml", isDir: false };
  vi.mocked(api.projectFiles).mockResolvedValueOnce([file]).mockResolvedValueOnce([file]);
  const host = document.createElement("div");
  document.body.append(host);
  const root = createRoot(host);
  try {
    await act(async () => root.render(<App />));
    await act(async () => host.querySelector<HTMLElement>('[title="搜索项目文件"]')!.click());
    host.querySelector<HTMLInputElement>('input[name="query"]')!.value = "Makefile.toml";
    await act(async () => host.querySelector("form")!.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true })));
    expect(vi.mocked(api.projectFindFiles).mock.calls[0]?.[0]).toEqual(["A", "B"]);
    const result = host.querySelector<HTMLElement>("form button[type=button]")!;
    await act(async () => result.dispatchEvent(new MouseEvent("click", { bubbles: true, detail: 1 })));
    expect.soft(host.querySelector('aside [aria-current="location"]')).toBeNull();
    await act(async () => result.dispatchEvent(new MouseEvent("dblclick", { bubbles: true, detail: 2 })));
    expect(host.querySelector('aside [aria-current="location"]')?.textContent).toContain("Makefile.toml");
    expect(terminal.props?.projectPath).toBe("B");
    expect(host.querySelector("section:last-child")?.textContent).toContain("# full file");
    await act(async () => vi.advanceTimersByTimeAsync(60_000));
    expect(api.projectsRescan).toHaveBeenCalledTimes(1);
    expect(host.querySelector('aside [aria-current="location"]')?.textContent).toContain("Makefile.toml");
    await act(async () => host.querySelector<HTMLElement>('aside [title="A"]')!.click());
    await act(async () => host.querySelector<HTMLElement>('[title="最近打开"]')!.click());
    const recent = host.querySelector<HTMLElement>('[aria-label="最近打开的文件"] button')!;
    expect(recent.textContent).toContain("B / Makefile.toml");
    await act(async () => recent.dispatchEvent(new MouseEvent("click", { bubbles: true, detail: 1 })));
    expect.soft(terminal.props?.projectPath).toBe("A");
    await act(async () => recent.dispatchEvent(new MouseEvent("dblclick", { bubbles: true, detail: 2 })));
    expect(terminal.props?.projectPath).toBe("B");
    expect(host.querySelector('aside [aria-current="location"]')?.textContent).toContain("Makefile.toml");
    expect(host.querySelector("section:last-child")?.textContent).toContain("# full file");
    expect(JSON.parse(storage.get("devdock.recentFiles")!)).toEqual([
      { path: file.path, projectPath: "B", relativePath: "Makefile.toml" },
    ]);
  } finally {
    await act(async () => root.unmount());
    host.remove();
    vi.useRealTimers();
    vi.unstubAllGlobals();
  }
});

it("opens a running command from another project's history in its terminal tab and shows its log", async () => {
  Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true });
  vi.stubGlobal("localStorage", { getItem: () => "A", setItem: vi.fn() });
  vi.mocked(api.projectsList).mockResolvedValue([project("A"), project("B")]);
  vi.mocked(api.tasksList).mockResolvedValue([]);
  vi.mocked(api.historyRecent).mockResolvedValue([
    { cmd: "Write-Output hello", lastRun: Date.now(), count: 1, lastCwd: "B", projectPath: "B", runId: "run-b" },
  ]);
  vi.mocked(api.historyOutput).mockResolvedValue({ path: "run-b.log", text: "hello from B" });
  const host = document.createElement("div");
  document.body.append(host);
  const root = createRoot(host);
  try {
    await act(async () => root.render(<App />));
    await act(async () => terminal.props?.onRun?.("B", "tab-b", "run-b"));
    await act(async () => host.querySelectorAll<HTMLElement>('[role="tab"]')[1].click());
    await act(async () => host.querySelector<HTMLElement>('section [title="B"]')!.click());
    expect(activate).toHaveBeenCalledWith("B", "tab-b");
    expect(terminal.props?.projectPath).toBe("B");
    expect(host.querySelector("section:last-child")?.textContent).toContain("hello from B");
    expect(host.querySelector('[title="run-b.log"]')).toBeTruthy();
    vi.mocked(api.historyRecent).mockResolvedValue([]);
    host.querySelector('section [title="B"]')!.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true }));
    const deleteItem = document.querySelector<HTMLElement>('[role="menuitem"]')!;
    expect(deleteItem.textContent).toBe("删除记录");
    await act(async () => deleteItem.click());
    expect(api.historyDelete).toHaveBeenCalledWith(expect.objectContaining({ kind: "run", runId: "run-b" }));
    expect(host.textContent).not.toContain("Write-Output hello");
    expect(host.querySelector('[title="run-b.log"]')).toBeNull();
  } finally {
    await act(async () => root.unmount());
    host.remove();
    vi.unstubAllGlobals();
  }
});
it("restores project commands on single click and opens the file tree on double click", async () => {
  Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true });
  vi.stubGlobal("localStorage", { getItem: () => null, setItem: vi.fn() });
  vi.mocked(api.projectsList).mockResolvedValue([project("A")]);
  vi.mocked(api.tasksList).mockResolvedValue([{ ...task("dev"), sourceLine: 3 }]);
  vi.mocked(api.historyList).mockResolvedValueOnce([
    { cmd: "Get-ChildItem", lastRun: Date.now(), count: 1, lastCwd: "A" },
  ]);
  const host = document.createElement("div");
  document.body.append(host);
  const root = createRoot(host);
  try {
    await act(async () => root.render(<App />));
    const projectRow = host.querySelector<HTMLElement>('aside [title="A"]')!;
    await act(async () => host.querySelectorAll<HTMLElement>('[role="tab"]')[1].click());
    await act(async () => projectRow.click());
    expect(host.querySelector('[role="tab"][aria-selected="true"]')?.textContent).toBe("项目命令");
    expect(host.querySelector('[title^="cargo make dev"]')).toBeTruthy();
    expect(host.querySelector('[title^="Get-ChildItem"]')).toBeTruthy();
    expect(host.querySelector("aside")?.textContent).not.toContain("Makefile.toml");
    await act(async () => projectRow.dispatchEvent(new MouseEvent("dblclick", { bubbles: true })));
    expect.soft(projectRow.classList.contains("select-none")).toBe(true);
    const file = host.querySelector<HTMLElement>('aside [title$="Makefile.toml"]')!;
    await act(async () => file.dispatchEvent(new MouseEvent("click", { bubbles: true, detail: 1 })));
    expect.soft(host.querySelector("section:last-child")?.textContent).not.toContain("# full file");
    await act(async () => file.dispatchEvent(new MouseEvent("dblclick", { bubbles: true, detail: 2 })));
    expect(host.querySelector("section:last-child")?.textContent).toContain("# full file");
    host.querySelector('[title^="cargo make dev"]')!.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true }));
    await act(async () => document.querySelector<HTMLElement>('[role="menuitem"]')!.click());
    expect(host.querySelector("section:last-child")?.textContent).toContain("# full file");
    expect(host.querySelector('[aria-current="location"]')?.textContent).toContain("[tasks.dev]");
    expect(host.querySelector("aside")?.textContent).toContain("Makefile.toml");
  } finally {
    await act(async () => root.unmount());
    host.remove();
    vi.unstubAllGlobals();
  }
});
