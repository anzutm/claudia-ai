import { describe, expect, it } from "vitest";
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

  it("handles empty input cleanly", () => {
    const container = document.createElement("div");
    renderSafeMessageContent(container, "");
    expect(container.childElementCount).toBe(1);
    expect(container.textContent).toBe("");
  });
});
