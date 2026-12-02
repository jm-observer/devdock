import { act, createRef } from "react";
import { createRoot } from "react-dom/client";
import { expect, it, vi } from "vitest";
import { TerminalArea, type TerminalAreaHandle } from "./TerminalArea";

const sessions = vi.hoisted(() => ({ run: vi.fn(), create: vi.fn() }));
vi.mock("./session", () => ({
  TermSession: class {
    cwd: string;
    exited = false;
    constructor(_key: string, project: string, _callbacks: unknown, startup?: { cmd: string; cwd: string }) {
      this.cwd = project;
      sessions.create(startup);
    }
    attach() {}
    scheduleFit() {}
    focus() {}
    run = sessions.run;
  },
}));

it("starts a command in a fresh session without writing into the existing session", async () => {
  Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true });
  const host = document.createElement("div");
  const root = createRoot(host);
  const ref = createRef<TerminalAreaHandle>();
  try {
    await act(async () => root.render(<TerminalArea ref={ref} projectPath="D:/project" />));
    await act(async () => host.querySelector<HTMLButtonElement>('button[title="新建终端"]')!.click());
    await act(async () => ref.current!.run("cargo make build"));
    expect(sessions.create).toHaveBeenCalledTimes(2);
    expect(sessions.create).toHaveBeenLastCalledWith({ cmd: "cargo make build", cwd: "D:/project" });
    expect(sessions.run).not.toHaveBeenCalled();
  } finally {
    await act(async () => root.unmount());
  }
});
