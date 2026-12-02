/** 相对时间：刚刚 / 3分 / 2时 / 昨天 / 5天 / 3周 / 2026-10-01 */
export function relativeTime(ms: number | null | undefined, now = Date.now()): string {
  if (ms == null) return "—";
  const diff = Math.max(0, now - ms);
  const min = Math.floor(diff / 60_000);
  if (min < 1) return "刚刚";
  if (min < 60) return `${min}分`;
  const hour = Math.floor(min / 60);
  if (hour < 24) return `${hour}时`;
  const day = Math.floor(hour / 24);
  if (day === 1) return "昨天";
  if (day < 7) return `${day}天`;
  if (day < 35) return `${Math.floor(day / 7)}周`;
  const d = new Date(ms);
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
}
