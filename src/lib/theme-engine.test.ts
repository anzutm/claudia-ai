import { describe, expect, it } from "vitest";
import {
  applyAmbientTheme,
  normalizeEmotion,
  resolveAmbientTheme,
  resolveTimePeriod,
} from "./theme-engine";

describe("theme-engine", () => {
  it("normalizes unknown emotions to neutral", () => {
    expect(normalizeEmotion("HAPPY")).toBe("happy");
    expect(normalizeEmotion("  smug ")).toBe("smug");
    expect(normalizeEmotion("excited")).toBe("neutral");
    expect(normalizeEmotion(null)).toBe("neutral");
  });

  it("resolves time periods across a 24h cycle", () => {
    expect(resolveTimePeriod(7)).toBe("morning");
    expect(resolveTimePeriod(13)).toBe("afternoon");
    expect(resolveTimePeriod(18)).toBe("dusk");
    expect(resolveTimePeriod(23)).toBe("night");
    expect(resolveTimePeriod(2)).toBe("night");
  });

  it("returns static fallback tokens when dynamic tint is disabled", () => {
    const tokens = resolveAmbientTheme("happy", 22, false);
    expect(tokens.ambientPrimary).toBe("transparent");
    expect(tokens.ambientSecondary).toBe("transparent");
    expect(tokens.borderTint).toBe("var(--border-divider)");
    expect(tokens.avatarRing).toBe("var(--accent)");
  });

  it("applies emotion and time attributes and CSS custom properties to root", () => {
    const root = document.createElement("div");
    const fixedDate = new Date(2026, 11, 17, 21, 0, 0);
    const applied = applyAmbientTheme(root, "smug", true, fixedDate);

    expect(applied.emotion).toBe("smug");
    expect(applied.timePeriod).toBe("night");
    expect(root.getAttribute("data-dynamic-tint")).toBe("on");
    expect(root.getAttribute("data-emotion")).toBe("smug");
    expect(root.getAttribute("data-time-period")).toBe("night");
    expect(root.style.getPropertyValue("--avatar-ring-color")).toBe("#f2c66d");
  });
});
