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
  onAttachClipboard: () => Promise<ClipboardPayload | null>;
  onCaptureScreenshot: (mode: "region" | "screen") => Promise<ScreenshotCapture | null>;
}

export interface ComposerController {
  element: HTMLElement;
  focus: () => void;
  setExpression: (emotion: string) => void;
  setReplyTarget: (target: ReplyPreview | null) => void;
  setBusy: (busy: boolean) => void;
}

function makePreviewSnippet(text: string, max = 48): string {
  const compact = text.replace(/\s+/g, " ").trim();
  return compact.length > max ? `${compact.slice(0, max)}…` : compact;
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
  textarea.placeholder = "Message Claudia…";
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

  const syncLayout = () => {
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
    sendBtn.disabled = locked || !hasContent;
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
    if (isBusy || isCapturing) return;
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

  textarea.addEventListener("keydown", (event) => {
    if (event.key === "Enter" && !event.shiftKey && !event.isComposing) {
      event.preventDefault();
      submitMessage();
    }
  });

  form.addEventListener("submit", (event) => {
    event.preventDefault();
    submitMessage();
  });

  form.append(add, textarea, sendBtn);
  const surface = document.createElement("div");
  surface.className = "composer-surface";
  surface.append(replyBar, attachmentsBar, form);
  inner.append(surface, popup, portrait);
  wrapper.append(inner);

  return {
    element: wrapper,
    setExpression,
    focus() {
      textarea.focus();
    },
    setReplyTarget,
    setBusy(busy: boolean) {
      isBusy = busy;
      syncLayout();
      if (!busy) {
        textarea.focus();
      }
    },
  };
}
