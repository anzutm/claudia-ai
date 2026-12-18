import { describe, expect, it, vi } from "vitest";
import { renderSafeMessageContent } from "./safe-render";

describe("renderSafeMessageContent", () => {
  it("renders inline code and fenced code blocks without HTML injection", () => {
    const container = document.createElement("div");
    renderSafeMessageContent(
      container,
      'Cek `cargo check` lalu jalankan:\n```rust\nlet x = "<script>alert(1)</script>";\n```\n<img src=x onerror="alert(2)">',
    );

    expect(container.querySelectorAll("script")).toHaveLength(0);
    expect(container.querySelectorAll("img")).toHaveLength(0);
    expect(container.querySelector("code.msg-inline-code")?.textContent).toBe("cargo check");
    expect(container.querySelector(".msg-code-lang")?.textContent).toBe("rust");
    expect(container.querySelector(".msg-code-block code")?.textContent).toBe(
      'let x = "<script>alert(1)</script>";',
    );
    expect(container.textContent).toContain('<img src=x onerror="alert(2)">');
  });

  it("renders Copy button on code blocks and copies raw code", async () => {
    const writeText = vi.fn(async () => {});
    Object.defineProperty(navigator, "clipboard", {
      value: { writeText },
      configurable: true,
    });

    const container = document.createElement("div");
    renderSafeMessageContent(container, "```ts\nconst ok = true;\n```");

    const copyBtn = container.querySelector<HTMLButtonElement>("button.msg-code-copy");
    expect(copyBtn).not.toBeNull();
    copyBtn?.click();

    await vi.waitFor(() => {
      expect(writeText).toHaveBeenCalledWith("const ok = true;");
      expect(copyBtn?.textContent).toBe("Copied");
    });
  });

  it("renders safe markdown bold, italic, lists, and https links while blocking javascript: URLs", () => {
    const container = document.createElement("div");
    renderSafeMessageContent(
      container,
      [
        "Ini **penting** dan *ringkas*.",
        "- Cek [Tauri](https://v2.tauri.app) dan https://example.com.",
        "- Abaikan [xss](javascript:alert(1)) dan `*bukan italic*`",
      ].join("\n"),
    );

    expect(container.querySelector("strong")?.textContent).toBe("penting");
    expect(container.querySelector("em")?.textContent).toBe("ringkas");
    expect(container.querySelectorAll("ul.msg-list li")).toHaveLength(2);

    const links = Array.from(container.querySelectorAll("a.msg-link"));
    expect(links.map((a) => a.getAttribute("href"))).toEqual([
      "https://v2.tauri.app",
      "https://example.com",
    ]);
    expect(links.every((a) => a.getAttribute("rel") === "noopener noreferrer")).toBe(true);
    expect(container.querySelector("code.msg-inline-code")?.textContent).toBe("*bukan italic*");
  });

  it("handles empty input cleanly", () => {
    const container = document.createElement("div");
    renderSafeMessageContent(container, "");
    expect(container.childElementCount).toBe(1);
    expect(container.textContent).toBe("");
  });
});
