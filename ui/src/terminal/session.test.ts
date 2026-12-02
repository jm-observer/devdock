import { expect, it, vi } from "vitest";
import { TermSession } from "./session";
import { api } from "../api";

vi.mock("@xterm/xterm", () => ({
  Terminal: class {
    parser = { registerOscHandler: vi.fn() };
    loadAddon = vi.fn();
    onData = vi.fn();
    onResize = vi.fn();
    attachCustomKeyEventHandler = vi.fn();
  },
}));
vi.mock("../api", () => ({ api: { termWrite: vi.fn() } }));

it("waits for each PTY write before sending the next input", async () => {
  let finishFirst!: () => void;
  const first = new Promise<void>((resolve) => { finishFirst = resolve; });
  vi.mocked(api.termWrite).mockReturnValueOnce(first).mockResolvedValue(undefined);
  const session = new TermSession("test", "D:/project", { onCwd() {}, onExit() {} });
  Object.assign(session, { ptyId: 1 });
  session.write("a");
  session.write("\r");
  await vi.waitFor(() => expect(api.termWrite).toHaveBeenCalledWith(1, "a"));
  expect(api.termWrite).toHaveBeenCalledTimes(1);
  finishFirst();
  await vi.waitFor(() => expect(api.termWrite).toHaveBeenNthCalledWith(2, 1, "\r"));
});
