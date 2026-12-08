import { openUrl } from "@tauri-apps/plugin-opener";
import { isValidElement, memo, useCallback, useEffect, useId, useRef, useState } from "react";
import Markdown, { type Components } from "react-markdown";
import rehypeSlug from "rehype-slug";
import remarkGfm from "remark-gfm";
import { api } from "../api";
import { isTauri } from "../api/mock";
import { toast } from "../links/menu";

const webUrl = /^https?:\/\//i;
const headingPrefix = "markdown-";
export const isMarkdown = (path: string) => /\.(md|markdown)$/i.test(path);

function relativeTarget(href: string) {
  const [target, fragment] = href.split("#", 2);
  const filename = decodeURIComponent(target.split("?", 1)[0]);
  return filename && !/^[\\/]|:/.test(filename) ? { filename, fragment } : undefined;
}

const components: Components = {
  pre: ({ children }) => {
    if (isValidElement<{ className?: string; children?: string }>(children)
      && children.props.className === "language-mermaid" && typeof children.props.children === "string") {
      return <MermaidDiagram source={children.props.children} />;
    }
    return <pre>{children}</pre>;
  },
  table: ({ children }) => <div className="markdown-table"><table>{children}</table></div>,
};

export const MarkdownPreview = memo(function MarkdownPreview({ content, path, fragment, fontScale = 1, onOpenFile }: {
  content: string;
  path: string;
  fragment?: string;
  fontScale?: number;
  onOpenFile?(path: string, fragment?: string): void;
}) {
  const article = useRef<HTMLElement>(null);
  const cwd = path.slice(0, Math.max(path.lastIndexOf("\\"), path.lastIndexOf("/")) + 1);

  const jumpTo = useCallback((fragment: string) => {
    let id: string;
    try { id = decodeURIComponent(fragment); } catch { return; }
    const target = document.getElementById(headingPrefix + id) ?? document.getElementById(id);
    if (target && article.current?.contains(target)) target.scrollIntoView({ block: "start" });
  }, []);
  useEffect(() => {
    if (fragment) jumpTo(fragment);
  }, [content, fragment, jumpTo]);

  const follow = async (href: string) => {
    if (webUrl.test(href)) {
      if (isTauri) await openUrl(href);
      else window.open(href, "_blank", "noopener,noreferrer");
      return;
    }
    if (href.startsWith("#")) {
      jumpTo(href.slice(1));
      return;
    }
    const target = relativeTarget(href);
    if (!onOpenFile || !target || !isMarkdown(target.filename)) return;
    const [link] = await api.linksResolve(cwd, [target.filename]);
    if (link?.kind === "markdown") onOpenFile(link.path, target.fragment);
    else toast(`找不到文档：${target.filename}`);
  };

  return (
    <div className="min-h-0 flex-1 overflow-auto" tabIndex={0} role="region" aria-label="Markdown 预览">
      <article className="markdown-preview" ref={article} style={{ fontSize: `${0.875 * fontScale}rem` }}>
        <Markdown skipHtml remarkPlugins={[remarkGfm]} rehypePlugins={[[rehypeSlug, { prefix: headingPrefix }]]}
          components={{ ...components, img: ({ src, alt, title }) => (
            <MarkdownImage key={src} cwd={cwd} src={src} alt={alt} title={title} />
          ), a: ({ node, children, href, ...props }) => (
            <a {...props} href={href || undefined} onClick={(event) => {
                event.preventDefault();
                if (href) void follow(href).catch((error) => toast(String(error)));
              }}>{children}</a>
          ) }}>
          {content}
        </Markdown>
      </article>
    </div>
  );
});

const imageTypes: Record<string, string> = {
  png: "image/png", jpg: "image/jpeg", jpeg: "image/jpeg", gif: "image/gif",
  webp: "image/webp", svg: "image/svg+xml", avif: "image/avif",
};

function MarkdownImage({ cwd, src, alt, title }: { cwd: string; src?: string; alt?: string; title?: string }) {
  const [image, setImage] = useState<string>();
  const remote = src && webUrl.test(src) ? src : undefined;
  useEffect(() => {
    if (!src || remote) return;
    let active = true;
    let url: string | undefined;
    const load = async () => {
      const target = relativeTarget(src);
      const extension = target?.filename.match(/\.([a-z]+)$/i)?.[1].toLowerCase();
      const type = extension && imageTypes[extension];
      if (!target || !type) return;
      const [link] = await api.linksResolve(cwd, [target.filename]);
      if (!active || link?.kind !== "file") return;
      const bytes = await api.projectReadImage(link.path);
      if (!active) return;
      url = URL.createObjectURL(new Blob([bytes], { type }));
      setImage(url);
    };
    void load().catch(() => {});
    return () => {
      active = false;
      if (url) URL.revokeObjectURL(url);
    };
  }, [cwd, remote, src]);

  const url = remote ?? image;
  return url ? <img src={url} alt={alt} title={title} loading="lazy" referrerPolicy="no-referrer" /> : <span>{alt}</span>;
}

const loadMermaid = () => import("mermaid").then(({ default: mermaid }) => {
  mermaid.initialize({
    startOnLoad: false, securityLevel: "strict", suppressErrorRendering: true, htmlLabels: false,
  });
  return mermaid;
});
let mermaidModule: ReturnType<typeof loadMermaid> | undefined;

function MermaidDiagram({ source }: { source: string }) {
  const id = useId().replace(/:/g, "");
  const [image, setImage] = useState<string>();
  const [failed, setFailed] = useState(false);

  useEffect(() => {
    let active = true;
    let url: string | undefined;
    const render = async () => {
      const mermaid = await (mermaidModule ??= loadMermaid());
      if (!active) return;
      const { svg } = await mermaid.render(`devdock-diagram-${id}`, source);
      if (!active) return;
      url = URL.createObjectURL(new Blob([svg], { type: "image/svg+xml" }));
      setImage(url);
    };
    void render().catch(() => { if (active) setFailed(true); });
    return () => {
      active = false;
      if (url) URL.revokeObjectURL(url);
    };
  }, [id, source]);

  if (image) return <figure className="markdown-diagram overflow-auto rounded border border-neutral-800 bg-white p-3">
    <img src={image} alt="Mermaid 图表" />
  </figure>;
  return <div className="markdown-diagram">
    <p role="status" className="text-xs text-neutral-500">{failed ? "Mermaid 图表渲染失败" : "正在渲染 Mermaid 图表…"}</p>
    <pre><code>{source}</code></pre>
  </div>;
}
