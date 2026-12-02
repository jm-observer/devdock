// 归属：terminal 子任务。对外契约（App 只依赖这些）：
//   <TerminalArea ref projectPath onCwdChange />
//   ref.run(cmd, { newTab? })  在当前项目的活动终端里执行一行命令
// 切换项目时，其它项目的终端标签不卸载（隐藏），进程保持。
// 每个 xterm 实例创建后必须调用 links 模块的 attachLinks(term, ctx)。
import { forwardRef, useImperativeHandle } from "react";

export interface TerminalAreaHandle {
  /** 写入 `cmd + "\r"`。newTab=true：新开标签（cwd=项目根）后再执行，用于 dev 这类常驻任务 */
  run(cmd: string, opts?: { newTab?: boolean }): void;
}

export interface TerminalAreaProps {
  projectPath: string | null;
  /** 活动终端上报的 cwd 变化（OSC 7 / 9;9），用于底栏显示 */
  onCwdChange?(cwd: string): void;
}

export const TerminalArea = forwardRef<TerminalAreaHandle, TerminalAreaProps>(function TerminalArea(
  { projectPath },
  ref,
) {
  useImperativeHandle(ref, () => ({
    run(cmd) {
      console.warn("[terminal stub] run:", cmd);
    },
  }));
  return (
    <div className="flex h-full items-center justify-center text-neutral-500">
      终端（未实现）{projectPath ? ` · ${projectPath}` : ""}
    </div>
  );
});
