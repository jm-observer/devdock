import { act } from "react";
import { createRoot } from "react-dom/client";
import { expect, it, vi } from "vitest";
import { api } from "../api";
import { ContentPane } from "./ContentPane";

vi.mock("../api", () => ({
  api: { historyOutput: vi.fn(), linksResolve: vi.fn().mockResolvedValue([]), projectReadFile: vi.fn() },
}));

it("switches Markdown between rendered content and literal source, preserving line jumps", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  const storage = new Map<string, string>();
  vi.stubGlobal("localStorage", {
    getItem: (key: string) => storage.get(key) ?? null,
    setItem: (key: string, value: string) => { storage.set(key, value); },
  });
  const markdown = "# 项目文档\n\n- [x] 检查\n\n```sh\nnpm test\n```";
  vi.mocked(api.projectReadFile).mockResolvedValue(markdown);
  const host = document.createElement("div");
  const root = createRoot(host);
  const open = (path: string, line?: number) => act(async () => root.render(<ContentPane
    selection={{ kind: "file", path, line }} tasks={[]} history={[]} runningIds={new Set()}
    onRun={() => {}} onRunRecent={() => {}}
  />));
  try {
    await open("README.MARKDOWN");
    const fontSize = host.querySelector<HTMLSelectElement>('select[aria-label="Markdown 字号"]')!;
    await act(async () => {
      fontSize.value = "150";
      fontSize.dispatchEvent(new Event("change", { bubbles: true }));
    });
    expect(host.querySelector("article")?.style.fontSize).toBe("1.3125rem");
    expect(host.querySelector("h1")?.textContent).toBe("项目文档");
    expect(host.querySelector<HTMLInputElement>('input[type="checkbox"]')?.checked).toBe(true);
    expect(host.querySelector("pre code")?.textContent?.trim()).toBe("npm test");
    await act(async () => host.querySelector<HTMLButtonElement>('button[title="查看源码"]')!.click());
    expect(host.querySelector("pre")?.textContent).toBe(markdown);
    await act(async () => host.querySelector<HTMLButtonElement>('button[title="查看预览"]')!.click());
    expect(host.querySelector("h1")?.textContent).toBe("项目文档");
    await open("README.MARKDOWN", 3);
    expect(host.querySelector('[aria-current="location"]')?.textContent).toBe("- [x] 检查");
    await open("README.txt");
    expect(host.querySelector("h1")).toBeNull();
    expect(host.querySelector('button[title="查看预览"]')).toBeNull();
    await open("OTHER.md");
    expect(host.querySelector<HTMLSelectElement>('select[aria-label="Markdown 字号"]')?.value).toBe("150");
  } finally {
    await act(async () => root.unmount());
    vi.unstubAllGlobals();
  }
});

it("keeps a long history log scrollable without rendering all of its lines", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  const text = Array.from({ length: 10_000 }, (_, i) => `output line ${i + 1}`).join("\n");
  vi.mocked(api.historyOutput).mockResolvedValue({ path: "large.log", text });
  const host = document.createElement("div");
  document.body.append(host);
  const root = createRoot(host);
  try {
    await act(async () => root.render(<ContentPane
      selection={{ kind: "history", cmd: "build" }}
      history={[{ cmd: "build", runId: "large", lastCwd: "A", lastRun: 0, count: 1 }]}
      tasks={[]} runningIds={new Set()} onRun={() => {}} onRunRecent={() => {}}
    />));
    expect(host.textContent).toContain("output line 1");
    expect(host.textContent?.includes("output line 10000")).toBe(false);
    const output = host.querySelector<HTMLElement>('[aria-label="执行输出"]')!;
    expect(output.tabIndex).toBe(0);
    await act(async () => {
      output.scrollTop = 199_600;
      output.dispatchEvent(new Event("scroll"));
    });
    expect(host.textContent).toContain("output line 10000");
    expect(host.textContent?.includes("output line 9980")).toBe(true);
  } finally {
    await act(async () => root.unmount());
    host.remove();
    vi.unstubAllGlobals();
  }
});
