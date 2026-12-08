import { act, createRef } from "react";
import { createRoot } from "react-dom/client";
import { beforeEach, expect, it, vi } from "vitest";
import { TerminalArea, type TerminalAreaHandle } from "./TerminalArea";
import type { SessionCallbacks, StartupCommand, TermSession } from "./session";

const sessions = vi.hoisted(() => ({ run: vi.fn(), create: vi.fn(), link: vi.fn<(cmd: string) => void>() }));
vi.mock("./session", () => ({
  TermSession: class {
    cwd: string;
    exited = false;
    constructor(_key: string, readonly projectPath: string, callbacks: SessionCallbacks, startup?: StartupCommand) {
      this.cwd = projectPath;
      sessions.create(startup);
      sessions.link.mockImplementation((cmd) => callbacks.onRunLink?.(this as unknown as TermSession, cmd));
    }
    attach() {}
    scheduleFit() {}
    setTheme() {}
    focus() {}
    run = sessions.run;
  },
}));

beforeEach(() => vi.clearAllMocks());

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

it("starts an executable from a terminal link without recording a shell command", async () => {
  Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true });
  const host = document.createElement("div");
  const root = createRoot(host);
  const cmd = String.raw`& 'D:\project\target\devdock-setup.exe'`;
  try {
    await act(async () => root.render(<TerminalArea projectPath="D:/project" />));
    await act(async () => host.querySelector<HTMLButtonElement>('button[title="新建终端"]')!.click());
    await act(async () => sessions.link(cmd));
    expect(sessions.create).toHaveBeenLastCalledWith({ cmd, cwd: "D:/project", skipHistory: true });
  } finally {
    await act(async () => root.unmount());
  }
});
