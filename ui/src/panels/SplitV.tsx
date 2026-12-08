// 上下分栏，中间横条可拖动；比例存 localStorage。
import { useCallback, useEffect, useRef, useState } from "react";

interface Props {
  storageKey: string;
  /** 上半部分默认占比（0~1） */
  defaultRatio: number;
  top: React.ReactNode;
  bottom: React.ReactNode;
  topMaximized?: boolean;
}

const MIN = 0.15;
const MAX = 0.85;

export function clampRatio(r: number): number {
  return Number.isFinite(r) ? Math.min(MAX, Math.max(MIN, r)) : 0.5;
}

export function SplitV({ storageKey, defaultRatio, top, bottom, topMaximized = false }: Props) {
  const box = useRef<HTMLDivElement>(null);
  const [ratio, setRatio] = useState(() => {
    const saved = Number(localStorage.getItem(storageKey));
    return saved ? clampRatio(saved) : defaultRatio;
  });
  const dragging = useRef(false);

  useEffect(() => localStorage.setItem(storageKey, String(ratio)), [storageKey, ratio]);

  const onMove = useCallback((e: PointerEvent) => {
    if (!dragging.current || !box.current) return;
    const r = box.current.getBoundingClientRect();
    setRatio(clampRatio((e.clientY - r.top) / r.height));
  }, []);

  const stop = useCallback(() => {
    dragging.current = false;
    document.body.style.cursor = "";
    window.removeEventListener("pointermove", onMove);
    window.removeEventListener("pointerup", stop);
  }, [onMove]);

  return (
    <div ref={box} className="flex h-full min-h-0 flex-col">
      <div className="min-h-0" style={{ height: topMaximized ? "100%" : `${ratio * 100}%` }}>
        {top}
      </div>
      <div
        role="separator"
        hidden={topMaximized}
        aria-orientation="horizontal"
        title="拖动调整上下比例，双击恢复默认"
        onDoubleClick={() => setRatio(defaultRatio)}
        onPointerDown={(e) => {
          e.preventDefault();
          dragging.current = true;
          document.body.style.cursor = "row-resize";
          window.addEventListener("pointermove", onMove);
          window.addEventListener("pointerup", stop);
        }}
        className="h-1 shrink-0 cursor-row-resize border-y border-neutral-800 bg-neutral-900 hover:bg-sky-800"
      />
      <div hidden={topMaximized} className="min-h-0 flex-1">{bottom}</div>
    </div>
  );
}
