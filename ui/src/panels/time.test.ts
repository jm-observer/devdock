import { describe, expect, it } from "vitest";
import { relativeTime } from "./time";

const now = new Date(2026, 11, 2, 12, 0, 0).getTime();
const ago = (m: number) => now - m * 60_000;

describe("relativeTime", () => {
  it("covers each bucket", () => {
    expect(relativeTime(null, now)).toBe("—");
    expect(relativeTime(ago(0), now)).toBe("刚刚");
    expect(relativeTime(ago(3), now)).toBe("3分");
    expect(relativeTime(ago(125), now)).toBe("2时");
    expect(relativeTime(ago(60 * 30), now)).toBe("昨天");
    expect(relativeTime(ago(60 * 24 * 5), now)).toBe("5天");
    expect(relativeTime(ago(60 * 24 * 15), now)).toBe("2周");
    expect(relativeTime(new Date(2026, 9, 1).getTime(), now)).toBe("2026-10-01");
  });
  it("clamps future timestamps", () => {
    expect(relativeTime(now + 10_000, now)).toBe("刚刚");
  });
});
