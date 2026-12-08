// 归属：links 子任务。路径右键菜单 + 轻提示，原生 DOM 实现（不依赖 React，终端模块不用管挂载）。
// 关闭：Esc / 点菜单外 / 窗口失焦 / 尺寸变化 / 滚动。

export interface MenuItem {
  label: string;
  run: () => void | Promise<unknown>;
}

let current: { el: HTMLElement; cleanup: () => void } | null = null;

export function closeMenu() {
  if (!current) return;
  current.cleanup();
  current.el.remove();
  current = null;
}

export function showMenu(x: number, y: number, title: string, items: MenuItem[]) {
  closeMenu();
  const el = document.createElement("div");
  el.setAttribute("role", "menu");
  el.dataset.devdockLinksMenu = "";
  Object.assign(el.style, {
    position: "fixed",
    zIndex: "10000",
    minWidth: "180px",
    maxWidth: "480px",
    padding: "4px 0",
    background: "rgb(var(--neutral-800, 38 38 38))",
    border: "1px solid rgb(var(--neutral-700, 64 64 64))",
    borderRadius: "6px",
    boxShadow: "0 6px 20px rgba(0,0,0,.45)",
    font: "13px system-ui, 'Microsoft YaHei UI', sans-serif",
    color: "rgb(var(--neutral-200, 229 229 229))",
    userSelect: "none",
  } satisfies Partial<CSSStyleDeclaration>);

  const head = document.createElement("div");
  head.textContent = title;
  head.title = title;
  Object.assign(head.style, {
    padding: "4px 12px 6px",
    color: "rgb(var(--neutral-400, 163 163 163))",
    fontSize: "12px",
    whiteSpace: "nowrap",
    overflow: "hidden",
    textOverflow: "ellipsis",
    direction: "rtl", // 路径太长时省略开头，保留文件名
    textAlign: "left",
    borderBottom: "1px solid rgb(var(--neutral-700, 64 64 64))",
    marginBottom: "4px",
  } satisfies Partial<CSSStyleDeclaration>);
  el.appendChild(head);

  for (const item of items) {
    const b = document.createElement("div");
    b.setAttribute("role", "menuitem");
    b.textContent = item.label;
    Object.assign(b.style, { padding: "5px 12px", cursor: "pointer" });
    b.addEventListener("mouseenter", () => (b.style.background = "rgb(var(--neutral-700, 59 59 59))"));
    b.addEventListener("mouseleave", () => (b.style.background = ""));
    b.addEventListener("mousedown", (e) => e.stopPropagation());
    b.addEventListener("click", (e) => {
      e.stopPropagation();
      closeMenu();
      Promise.resolve()
        .then(item.run)
        .catch((err) => toast(`${item.label}失败：${String(err)}`));
    });
    el.appendChild(b);
  }

  document.body.appendChild(el);
  // 贴边时往回收，别出屏
  const r = el.getBoundingClientRect();
  el.style.left = `${Math.max(4, Math.min(x, window.innerWidth - r.width - 4))}px`;
  el.style.top = `${Math.max(4, Math.min(y, window.innerHeight - r.height - 4))}px`;

  const onKey = (e: KeyboardEvent) => {
    if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      closeMenu();
    }
  };
  const onDown = (e: MouseEvent) => {
    if (!el.contains(e.target as Node)) closeMenu();
  };
  const onClose = () => closeMenu();
  window.addEventListener("keydown", onKey, true);
  window.addEventListener("mousedown", onDown, true);
  window.addEventListener("blur", onClose);
  window.addEventListener("resize", onClose);
  window.addEventListener("wheel", onClose, { capture: true, passive: true });
  current = {
    el,
    cleanup() {
      window.removeEventListener("keydown", onKey, true);
      window.removeEventListener("mousedown", onDown, true);
      window.removeEventListener("blur", onClose);
      window.removeEventListener("resize", onClose);
      window.removeEventListener("wheel", onClose, { capture: true });
    },
  };
}

/** 右下角轻提示（打开失败等），3 秒自动消失 */
export function toast(msg: string) {
  const el = document.createElement("div");
  el.textContent = msg;
  Object.assign(el.style, {
    position: "fixed",
    right: "16px",
    bottom: "16px",
    zIndex: "10001",
    maxWidth: "480px",
    padding: "8px 12px",
    background: "#7f1d1d",
    color: "#fff",
    borderRadius: "6px",
    font: "13px system-ui, 'Microsoft YaHei UI', sans-serif",
    boxShadow: "0 6px 20px rgba(0,0,0,.45)",
  } satisfies Partial<CSSStyleDeclaration>);
  document.body.appendChild(el);
  setTimeout(() => el.remove(), 3000);
}
