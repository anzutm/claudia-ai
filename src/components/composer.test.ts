import { describe, expect, it, vi } from "vitest";
import { createComposer } from "./composer";

describe("createComposer stop generation", () => {
  it("switches Send button to Stop while busy, calls onCancel, and restores draft", () => {
    const onSend = vi.fn();
    const onCancel = vi.fn();
    const composer = createComposer({
      onProfile: vi.fn(),
      onSend,
      onCancel,
      onAttachClipboard: async () => null,
      onCaptureScreenshot: async () => null,
    });

    const input = composer.element.querySelector<HTMLTextAreaElement>("textarea.composer-input")!;
    const btn = composer.element.querySelector<HTMLButtonElement>("button.composer-send")!;

    expect(btn.disabled).toBe(true);
    expect(btn.classList.contains("is-stop")).toBe(false);

    input.value = "Jelaskan Rust ownership";
    input.dispatchEvent(new Event("input"));
    expect(btn.disabled).toBe(false);

    composer.setBusy(true);
    expect(btn.disabled).toBe(false);
    expect(btn.classList.contains("is-stop")).toBe(true);
    expect(btn.getAttribute("aria-label")).toBe("Stop generation");

    btn.click();
    expect(onCancel).toHaveBeenCalledTimes(1);
    expect(onSend).not.toHaveBeenCalled();

    composer.setBusy(false);
    expect(btn.classList.contains("is-stop")).toBe(false);
    expect(btn.getAttribute("aria-label")).toBe("Send message");

    input.value = "";
    composer.setDraft("Draf yang dipulihkan");
    expect(input.value).toBe("Draf yang dipulihkan");
    expect(btn.disabled).toBe(false);
  });

  it("attaches dropped text files and pasted images", async () => {
    const onSend = vi.fn();
    const composer = createComposer({
      onProfile: vi.fn(),
      onSend,
      onAttachClipboard: async () => null,
      onCaptureScreenshot: async () => null,
    });

    const surface = composer.element.querySelector<HTMLElement>(".composer-surface")!;
    const textarea = composer.element.querySelector<HTMLTextAreaElement>("textarea.composer-input")!;

    const droppedTextFile = new File(["fn main() {}"], "main.rs", { type: "text/plain" });
    const dropEvent = new Event("drop", { cancelable: true }) as Event & {
      dataTransfer?: { files: File[] };
    };
    dropEvent.dataTransfer = { files: [droppedTextFile] };
    surface.dispatchEvent(dropEvent);

    await vi.waitFor(() => {
      expect(composer.element.textContent).toContain("Clipboard (12 chars)");
    });

    const pngBytes = new Uint8Array([137, 80, 78, 71, 13, 10, 26, 10]);
    const pastedImage = new File([pngBytes], "shot.png", { type: "image/png" });
    const pasteEvent = new Event("paste", { cancelable: true }) as Event & {
      clipboardData?: { items: Array<{ kind: string; type: string; getAsFile: () => File | null }> };
    };
    pasteEvent.clipboardData = {
      items: [{ kind: "file", type: "image/png", getAsFile: () => pastedImage }],
    };
    textarea.dispatchEvent(pasteEvent);

    await vi.waitFor(() => {
      expect(composer.element.querySelector("img.attachment-thumb")).not.toBeNull();
    });
  });
});
