import { act, type ComponentProps } from "react";
import { createRoot } from "react-dom/client";
import { expect, it, vi } from "vitest";
import App from "./App";
import { api, type CargoTask, type Project } from "./api";
import type { TerminalArea } from "./terminal/TerminalArea";

const run = vi.hoisted(() => vi.fn());
vi.mock("./terminal/TerminalArea", async () => {
  const { forwardRef, useImperativeHandle } = await import("react");
  return {
    TerminalArea: forwardRef(function Terminal(_props: ComponentProps<typeof TerminalArea>, ref) {
      useImperativeHandle(ref, () => ({ run }));
      return null;
    }),
  };
});
vi.mock("./api", () => ({
  api: {
    projectsList: vi.fn(),
    historyHookStatus: vi.fn().mockResolvedValue(null),
    historyList: vi.fn().mockResolvedValue([]),
    tasksList: vi.fn(),
  },
}));

function project(path: string): Project {
  return { path, name: path, kind: "cargo", lastModified: null, gitBranch: null, hasMakefile: true };
}

function task(name: string): CargoTask {
  return { name, description: null, category: null, aliasOf: null, lastRun: null, runCount: 0, source: "" };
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
