import { describe, expect, it } from "vitest";
import { buildStickerElement } from "./stickers";

describe("buildStickerElement", () => {
  it("returns null for unknown or none stickers", () => {
    expect(buildStickerElement("none")).toBeNull();
    expect(buildStickerElement("unknown")).toBeNull();
    expect(buildStickerElement("")).toBeNull();
  });

  it("uses pre-resized WebP avatar and switches to inline SVG fallback on error", () => {
    const el = buildStickerElement("SMUG");
    expect(el).not.toBeNull();

    const img = el!.querySelector<HTMLImageElement>("img.sticker-img");
    const svgHost = el!.querySelector<HTMLElement>(".sticker-svg-host");
    expect(img?.getAttribute("src")).toBe("/avatar/claudia-smug.webp");
    expect(img?.decoding).toBe("async");
    expect(svgHost?.classList.contains("is-hidden")).toBe(true);

    img?.dispatchEvent(new Event("error"));
    expect(img?.classList.contains("is-hidden")).toBe(true);
    expect(svgHost?.classList.contains("is-hidden")).toBe(false);
    expect(svgHost?.querySelector("svg")).not.toBeNull();
  });
});
