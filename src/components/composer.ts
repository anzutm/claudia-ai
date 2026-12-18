import { skillVerb } from "./skills";
import { bindPopup, createPortrait, icon } from "./ambang";
import type { ClipboardPayload, ReplyPreview, ScreenshotCapture } from "../lib/ipc";

export interface ComposerSubmitPayload {
  text: string;
  replyTo: ReplyPreview | null;
  clipboard: ClipboardPayload | null;
  screenshot: ScreenshotCapture | null;
}

export interface ComposerCallbacks {
  onProfile: () => void;
  onSend: (payload: ComposerSubmitPayload) => void;
  onCancel?: () => void;
  onAttachClipboard: () => Promise<ClipboardPayload | null>;
  onCaptureScreenshot: (mode: "region" | "screen") => Promise<ScreenshotCapture | null>;
}

export interface ComposerController {
  element: HTMLElement;
  focus: () => void;
  setTeachingProvider: (provider: string, model: string) => void;
  setExpression: (emotion: string) => void;
  setReplyTarget: (target: ReplyPreview | null) => void;
  setDraft: (text: string) => void;
  setBusy: (busy: boolean) => void;
}

function makePreviewSnippet(text: string, max = 48): string {
  const compact = text.replace(/\s+/g, " ").trim();
  return compact.length > max ? `${compact.slice(0, max)}…` : compact;
}

const MAX_PASTED_IMAGE_BYTES = 8 * 1024 * 1024;
const MAX_DROPPED_TEXT_BYTES = 64 * 1024;
const MAX_DROPPED_TEXT_CHARS = 4000;
const TEXT_FILE_EXT = /\.(txt|md|rs|ts|tsx|js|jsx|json|toml|py|log|css|html|sh|ya?ml)$/i;

function readFileAsDataUrl(file: Blob): Promise<string | null> {
  return new Promise((resolve) => {
    const reader = new FileReader();
    reader.onload = () => resolve(typeof reader.result === "string" ? reader.result : null);
    reader.onerror = () => resolve(null);
    reader.readAsDataURL(file);
  });
}

async function readImageBlobAsCapture(file: Blob): Promise<ScreenshotCapture | null> {
  if (file.size === 0 || file.size > MAX_PASTED_IMAGE_BYTES) return null;
  const dataUrl = await readFileAsDataUrl(file);
  if (!dataUrl) return null;
  const match = /^data:(image\/[a-zA-Z0-9.+-]+);base64,(.+)$/.exec(dataUrl);
  if (!match) return null;

  let mimeType = match[1].toLowerCase();
  let base64 = match[2];
  let width = 0;
  let height = 0;

  try {
    const img = new Image();
    img.src = dataUrl;
    await img.decode();
    width = img.naturalWidth || 0;
    height = img.naturalHeight || 0;

    if (width > 1600 || height > 1600 || mimeType === "image/webp") {
      const scale = Math.min(1, 1600 / Math.max(width, height, 1));
      const canvas = document.createElement("canvas");
      canvas.width = Math.max(1, Math.round(width * scale));
      canvas.height = Math.max(1, Math.round(height * scale));
      const ctx = canvas.getContext("2d");
      if (ctx) {
        ctx.drawImage(img, 0, 0, canvas.width, canvas.height);
        const outMime = mimeType === "image/jpeg" ? "image/jpeg" : "image/png";
        const converted = canvas.toDataURL(outMime, 0.9);
        const outMatch = /^data:(image\/[a-zA-Z0-9.+-]+);base64,(.+)$/.exec(converted);
        if (outMatch) {
          mimeType = outMatch[1];
          base64 = outMatch[2];
          width = canvas.width;
          height = canvas.height;
        }
      }
    }
  } catch {
    // Keep raw base64 payload when Image.decode() is unavailable.
  }

  return {
    data_base64: base64,
    mime_type: mimeType,
    width,
    height,
    size_bytes: Math.round((base64.length * 3) / 4),
  };
}

function isReadableTextFile(file: File): boolean {
  return (
    file.size > 0
    && file.size <= MAX_DROPPED_TEXT_BYTES
    && (file.type.startsWith("text/") || TEXT_FILE_EXT.test(file.name))
  );
}

export function createComposer(callbacks: ComposerCallbacks): ComposerController {
  const wrapper = document.createElement("div");
  wrapper.className = "composer-wrapper";

  const inner = document.createElement("div");
  inner.className = "composer-inner";

  const replyBar = document.createElement("div");
  replyBar.className = "composer-reply-bar is-hidden";

  const replyMeta = document.createElement("div");
  replyMeta.className = "composer-reply-meta";

  const replyLabel = document.createElement("span");
  replyLabel.className = "composer-reply-sender";

  const replySnippet = document.createElement("span");
  replySnippet.className = "composer-reply-snippet";

  replyMeta.append(replyLabel, replySnippet);

  const cancelReplyBtn = document.createElement("button");
  cancelReplyBtn.type = "button";
  cancelReplyBtn.className = "composer-reply-cancel";
  cancelReplyBtn.title = "Cancel reply";
  cancelReplyBtn.setAttribute("aria-label", "Cancel reply");
  cancelReplyBtn.textContent = "×";

  replyBar.append(replyMeta, cancelReplyBtn);

  const attachmentsBar = document.createElement("div");
  attachmentsBar.className = "composer-attachments is-hidden";

  const form = document.createElement("form");
  form.className = "composer";

  const clipboardBtn = document.createElement("button");
  clipboardBtn.type = "button";
  clipboardBtn.className = "composer-icon-btn";
  clipboardBtn.title = "Attach clipboard text";
  clipboardBtn.setAttribute("aria-label", "Attach clipboard text");
  clipboardBtn.innerHTML = `<svg width="18" height="18" viewBox="0 0 16 16" fill="none" aria-hidden="true">
    <rect x="4" y="3.2" width="8" height="10.5" rx="1.6" stroke="currentColor" stroke-width="1.35"/>
    <path d="M6.2 3.2V2.6a1.2 1.2 0 0 1 1.2-1.2h1.2a1.2 1.2 0 0 1 1.2 1.2v.6" stroke="currentColor" stroke-width="1.35"/>
    <path d="M6 6.8h4M6 9.3h3" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"/>
  </svg>`;

  const screenshotBtn = document.createElement("button");
  screenshotBtn.type = "button";
  screenshotBtn.className = "composer-icon-btn";
  screenshotBtn.title = "Capture area screenshot (Shift+Click: full screen)";
  screenshotBtn.setAttribute("aria-label", "Capture screenshot");
  screenshotBtn.innerHTML = `<svg width="18" height="18" viewBox="0 0 16 16" fill="none" aria-hidden="true">
    <path d="M2.5 5.2A1.7 1.7 0 0 1 4.2 3.5h1.3l.8-1.2h3.4l.8 1.2h1.3a1.7 1.7 0 0 1 1.7 1.7v6.3a1.7 1.7 0 0 1-1.7 1.7H4.2a1.7 1.7 0 0 1-1.7-1.7V5.2Z" stroke="currentColor" stroke-width="1.35"/>
    <circle cx="8" cy="8.2" r="2.1" stroke="currentColor" stroke-width="1.35"/>
  </svg>`;

  const add = document.createElement("button");
  add.type = "button";
  add.className = "composer-icon-btn";
  add.innerHTML = icon("plus");
  add.setAttribute("aria-label", "Add attachment");
  const screenBtn = document.createElement("button");
  screenBtn.type = "button";
  screenBtn.innerHTML = icon("monitor") + "Full screen";
  clipboardBtn.append("Clipboard text");
  screenshotBtn.append("Capture area");
  const popup = document.createElement("div");
  popup.className = "popup attachments";
  popup.append(clipboardBtn, screenshotBtn, screenBtn);
  bindPopup(add, popup);
  const portrait = document.createElement("button");
  portrait.type = "button";
  portrait.setAttribute("aria-label", "Claudia’s profile and context");
  portrait.onclick = callbacks.onProfile;
  const setExpression = createPortrait(portrait);

  const textarea = document.createElement("textarea");
  textarea.className = "composer-input";
  textarea.rows = 1;
  textarea.placeholder = "Message Claudia or use /investigate…";
  textarea.setAttribute("aria-label", "Message Claudia");

  const sendBtn = document.createElement("button");
  sendBtn.type = "submit";
  sendBtn.className = "composer-send";
  sendBtn.innerHTML = icon("send");
  sendBtn.setAttribute("aria-label", "Send message");
  sendBtn.disabled = true;

  let currentReply: ReplyPreview | null = null;
  let currentClipboard: ClipboardPayload | null = null;
  let currentScreenshot: ScreenshotCapture | null = null;
  let isBusy = false;
  let isCapturing = false;

  const hint = document.createElement("p");
  hint.className = "skill-hint";
  hint.hidden = true;
  let teachingProvider = "";
  const blockedSkill = () => Boolean(skillVerb(textarea.value) && (currentReply || currentScreenshot || currentClipboard));
  const syncLayout = () => {
    hint.textContent = blockedSkill() ? "Remove the quote or attachment to use skill commands."
      : skillVerb(textarea.value) === "teach" ? teachingProvider : "";
    hint.hidden = !hint.textContent;
    const locked = isBusy || isCapturing;
    textarea.style.height = "auto";
    textarea.style.height = `${Math.min(textarea.scrollHeight, 120)}px`;
    textarea.disabled = locked;
    cancelReplyBtn.disabled = locked;
    add.disabled = screenBtn.disabled = locked;
    portrait.classList.toggle("attentive", !locked && textarea.value.length > 0);
    clipboardBtn.disabled = locked;
    screenshotBtn.disabled = locked;

    const hasContent =
      textarea.value.trim().length > 0 ||
      currentClipboard !== null ||
      currentScreenshot !== null;

    if (isBusy && callbacks.onCancel) {
      sendBtn.type = "button";
      sendBtn.classList.add("is-stop");
      sendBtn.innerHTML = icon("stop");
      sendBtn.title = "Stop generation (Esc)";
      sendBtn.setAttribute("aria-label", "Stop generation");
      sendBtn.disabled = false;
    } else {
      sendBtn.type = "submit";
      sendBtn.classList.remove("is-stop");
      sendBtn.innerHTML = icon("send");
      sendBtn.title = "Send message";
      sendBtn.setAttribute("aria-label", "Send message");
      sendBtn.disabled = locked || !hasContent || blockedSkill();
    }
  };

  const renderAttachments = () => {
    attachmentsBar.replaceChildren();

    if (currentScreenshot) {
      const chip = document.createElement("div");
      chip.className = "attachment-chip";

      const thumb = document.createElement("img");
      thumb.className = "attachment-thumb";
      thumb.src = `data:${currentScreenshot.mime_type};base64,${currentScreenshot.data_base64}`;
      thumb.alt = "Screenshot preview";

      const info = document.createElement("span");
      info.className = "attachment-chip-text";
      const sizeKb = Math.max(1, Math.round(currentScreenshot.size_bytes / 1024));
      info.textContent = `${currentScreenshot.width}×${currentScreenshot.height} · ${sizeKb} KB`;

      const removeBtn = document.createElement("button");
      removeBtn.type = "button";
      removeBtn.className = "attachment-remove";
      removeBtn.textContent = "×";
      removeBtn.title = "Remove screenshot";
      removeBtn.setAttribute("aria-label", "Remove screenshot");
      removeBtn.addEventListener("click", () => {
        if (!isBusy) {
          currentScreenshot = null;
          renderAttachments();
          syncLayout();
        }
      });

      chip.append(thumb, info, removeBtn);
      attachmentsBar.append(chip);
    }

    if (currentClipboard) {
      const chip = document.createElement("div");
      chip.className = "attachment-chip";

      const info = document.createElement("span");
      info.className = "attachment-chip-text";
      const truncMark = currentClipboard.truncated ? "+" : "";
      info.textContent = `Clipboard (${currentClipboard.char_count}${truncMark} chars): "${makePreviewSnippet(currentClipboard.text)}"`;
      info.title = currentClipboard.text;

      const removeBtn = document.createElement("button");
      removeBtn.type = "button";
      removeBtn.className = "attachment-remove";
      removeBtn.textContent = "×";
      removeBtn.title = "Remove clipboard attachment";
      removeBtn.setAttribute("aria-label", "Remove clipboard attachment");
      removeBtn.addEventListener("click", () => {
        if (!isBusy) {
          currentClipboard = null;
          renderAttachments();
          syncLayout();
        }
      });

      chip.append(info, removeBtn);
      attachmentsBar.append(chip);
    }

    attachmentsBar.classList.toggle(
      "is-hidden",
      currentScreenshot === null && currentClipboard === null,
    );
  };

  const setReplyTarget = (target: ReplyPreview | null) => {
    currentReply = target;
    syncLayout();
    if (target) {
      replyLabel.textContent = `Replying to ${target.sender}`;
      replySnippet.textContent = target.snippet;
      replyBar.classList.remove("is-hidden");
      textarea.focus();
    } else {
      replyBar.classList.add("is-hidden");
      replyLabel.textContent = "";
      replySnippet.textContent = "";
    }
  };

  const submitMessage = () => {
    if (isBusy || isCapturing || blockedSkill()) return;
    const text = textarea.value.trim();
    if (!text && !currentClipboard && !currentScreenshot) return;

    const payload: ComposerSubmitPayload = {
      text,
      replyTo: currentReply,
      clipboard: currentClipboard,
      screenshot: currentScreenshot,
    };

    textarea.value = "";
    currentClipboard = null;
    currentScreenshot = null;
    setReplyTarget(null);
    renderAttachments();
    syncLayout();

    callbacks.onSend(payload);
  };

  clipboardBtn.addEventListener("click", () => {
    if (isBusy || isCapturing) return;
    isCapturing = true;
    syncLayout();
    void callbacks
      .onAttachClipboard()
      .then((clip) => {
        if (clip) {
          currentClipboard = clip;
          renderAttachments();
        }
      })
      .finally(() => {
        isCapturing = false;
        syncLayout();
        textarea.focus();
      });
  });

  const capture = (mode: "region" | "screen") => {
    if (isBusy || isCapturing) return;
    isCapturing = true;
    syncLayout();
    void callbacks
      .onCaptureScreenshot(mode)
      .then((shot) => {
        if (shot) {
          currentScreenshot = shot;
          renderAttachments();
        }
      })
      .finally(() => {
        isCapturing = false;
        syncLayout();
        textarea.focus();
      });
  };
  screenshotBtn.onclick = (event) => capture(event.shiftKey ? "screen" : "region");
  screenBtn.onclick = () => capture("screen");

  cancelReplyBtn.addEventListener("click", () => {
    if (!isBusy) {
      setReplyTarget(null);
    }
  });

  textarea.addEventListener("input", syncLayout);

  textarea.addEventListener("paste", (event) => {
    if (isBusy || isCapturing) return;
    const items = event.clipboardData?.items;
    if (!items) return;
    for (const item of Array.from(items)) {
      if (item.kind === "file" && item.type.startsWith("image/")) {
        const file = item.getAsFile();
        if (!file) continue;
        event.preventDefault();
        void readImageBlobAsCapture(file).then((shot) => {
          if (shot) {
            currentScreenshot = shot;
            renderAttachments();
            syncLayout();
          }
        });
        break;
      }
    }
  });

  textarea.addEventListener("keydown", (event) => {
    if (event.key === "Enter" && !event.shiftKey && !event.isComposing) {
      event.preventDefault();
      submitMessage();
    }
  });

  sendBtn.addEventListener("click", () => {
    if (isBusy && callbacks.onCancel) {
      callbacks.onCancel();
    }
  });

  form.addEventListener("submit", (event) => {
    event.preventDefault();
    submitMessage();
  });

  form.append(add, textarea, sendBtn);
  const surface = document.createElement("div");
  surface.className = "composer-surface";
  surface.append(replyBar, attachmentsBar, hint, form);

  surface.addEventListener("dragover", (event) => {
    if (isBusy || isCapturing) return;
    if (event.dataTransfer?.types.includes("Files")) {
      event.preventDefault();
      surface.classList.add("is-drag-over");
    }
  });
  surface.addEventListener("dragleave", (event) => {
    if (event.relatedTarget instanceof Node && surface.contains(event.relatedTarget)) {
      return;
    }
    surface.classList.remove("is-drag-over");
  });
  surface.addEventListener("drop", (event) => {
    surface.classList.remove("is-drag-over");
    if (isBusy || isCapturing) return;
    const files = event.dataTransfer?.files;
    if (!files || files.length === 0) return;
    event.preventDefault();

    const imageFile = Array.from(files).find((f) => f.type.startsWith("image/"));
    if (imageFile) {
      void readImageBlobAsCapture(imageFile).then((shot) => {
        if (shot) {
          currentScreenshot = shot;
          renderAttachments();
          syncLayout();
        }
      });
      return;
    }

    const textFile = Array.from(files).find(isReadableTextFile);
    if (textFile) {
      void textFile.text().then((raw) => {
        const trimmed = raw.trim();
        if (!trimmed) return;
        const truncated = trimmed.length > MAX_DROPPED_TEXT_CHARS;
        const text = truncated ? trimmed.slice(0, MAX_DROPPED_TEXT_CHARS) : trimmed;
        currentClipboard = {
          text,
          char_count: trimmed.length,
          truncated,
        };
        renderAttachments();
        syncLayout();
      });
    }
  });

  inner.append(surface, popup, portrait);
  wrapper.append(inner);

  return {
    element: wrapper,
    setTeachingProvider(provider, model) {
      teachingProvider = provider === "gemini" ? `Gemini receives focus and timer instructions. App launches stay local · ${model}` : `Local Ollama · ${model}`;
      syncLayout();
    },
    setExpression,
    focus() {
      textarea.focus();
    },
    setReplyTarget,
    setDraft(text: string) {
      if (!textarea.value.trim() && text.trim()) {
        textarea.value = text;
        syncLayout();
      }
    },
    setBusy(busy: boolean) {
      isBusy = busy;
      syncLayout();
      if (!busy) {
        textarea.focus();
      }
    },
  };
}
