// 归属：links 子任务。候选 → ResolvedLink 的缓存层。
//   - 键 = (cwd, 文本)；同一批里重复的、以及正在路上的请求都合并成一次 IPC。
//   - 「存在」长期缓存（有上限）；「不存在」只缓存几秒——cargo 先打印路径、文件稍后才落盘的情况
//     并不少见，负缓存太久会让刚生成的 exe 一直点不了。
import type { ResolvedLink } from "../api/types";

export type ResolveFn = (cwd: string, candidates: string[]) => Promise<(ResolvedLink | null)[]>;

interface Entry {
  value: ResolvedLink | null;
  at: number;
}

export class LinkResolver {
  private cache = new Map<string, Entry>();
  private inflight = new Map<string, Promise<ResolvedLink | null>>();

  constructor(
    private readonly resolveFn: ResolveFn,
    private readonly opts: { negativeTtlMs?: number; maxEntries?: number; now?: () => number } = {},
  ) {}

  private get now() {
    return this.opts.now ?? Date.now;
  }

  private key(cwd: string, text: string) {
    return `${cwd}\u0000${text}`;
  }

  private lookup(k: string): Entry | undefined {
    const e = this.cache.get(k);
    if (!e) return undefined;
    if (e.value === null && this.now() - e.at > (this.opts.negativeTtlMs ?? 3000)) {
      this.cache.delete(k);
      return undefined;
    }
    return e;
  }

  private store(k: string, value: ResolvedLink | null) {
    const max = this.opts.maxEntries ?? 2000;
    if (this.cache.size >= max) {
      // Map 按插入顺序迭代，删最老的一个即可（近似 LRU，足够）
      const oldest = this.cache.keys().next().value;
      if (oldest !== undefined) this.cache.delete(oldest);
    }
    this.cache.set(k, { value, at: this.now() });
  }

  async resolve(cwd: string, texts: string[]): Promise<(ResolvedLink | null)[]> {
    const results: Promise<ResolvedLink | null>[] = new Array(texts.length);
    const toAsk: string[] = [];
    const waiters = new Map<string, ((v: ResolvedLink | null) => void)[]>();

    texts.forEach((t, i) => {
      const k = this.key(cwd, t);
      const hit = this.lookup(k);
      if (hit) {
        results[i] = Promise.resolve(hit.value);
        return;
      }
      const pending = this.inflight.get(k);
      if (pending) {
        results[i] = pending;
        return;
      }
      const p = new Promise<ResolvedLink | null>((res) => {
        if (!waiters.has(k)) {
          waiters.set(k, []);
          toAsk.push(t);
        }
        waiters.get(k)!.push(res);
      });
      this.inflight.set(k, p);
      results[i] = p;
    });

    if (toAsk.length) {
      let answers: (ResolvedLink | null)[];
      try {
        answers = await this.resolveFn(cwd, toAsk);
      } catch (e) {
        console.warn("[links] linksResolve 失败", e);
        answers = toAsk.map(() => null);
        // 失败不进缓存，下次 hover 重试
        toAsk.forEach((t) => {
          const k = this.key(cwd, t);
          this.inflight.delete(k);
          waiters.get(k)!.forEach((w) => w(null));
        });
        return Promise.all(results);
      }
      toAsk.forEach((t, i) => {
        const k = this.key(cwd, t);
        const v = answers[i] ?? null;
        this.store(k, v);
        this.inflight.delete(k);
        waiters.get(k)!.forEach((w) => w(v));
      });
    }
    return Promise.all(results);
  }
}
