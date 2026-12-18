import { createPortrait, icon } from "./components/ambang";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  cancelChatGeneration,
  getConfig,
  getOverlayState,
  openMainFromPeek,
  runDirectMediaControl,
  runDirectTimerControl,
  sendMessage,
  setPeekUiState,
  type EmotionChangedEvent,
  type OverlayStateSnapshot,
  type PeekActionChip,
  type PeekBubbleEvent,
  type StreamBubbleEvent,
  type ToolStatusEvent,
} from "./lib/ipc";
import { ChatSfxController } from "./lib/sfx";
import { applyAmbientTheme, normalizeEmotion } from "./lib/theme-engine";

type PeekUiMode = "idle" | "bubble" | "quick_ask";

async function initPeek(): Promise<void> {
  const root = document.querySelector<HTMLElement>("#peek-app");
  if (!root) return;

  const sfx = new ChatSfxController();
  sfx.attachUnlockListeners();

  let uiMode: PeekUiMode = "idle";
  let currentEmotion = "neutral";
  let isBusy = false;
  let activeStreamId: string | null = null;
  let cancelledStreamId: string | null = null;
  let isHovered = false;
  let dismissTimerId: number | null = null;
  let pendingDismissMs = 10_000;
  let tintEnabled = true;

  // Left dynamic panel (hidden in idle mode)
  const panel = document.createElement("div");
  panel.className = "peek-panel is-hidden";
  panel.inert = true;

  // Bubble view
  const bubbleView = document.createElement("div");
  bubbleView.className = "peek-response is-hidden";
  const head = document.createElement("div");
  head.className = "peek-head";
  const title = document.createElement("strong");
  const question = document.createElement("p");
  question.className = "peek-question is-hidden";

  const bubbleText = document.createElement("p");
  bubbleText.className = "peek-bubble-text";

  const bubbleNote = document.createElement("div");
  bubbleNote.className = "peek-bubble-note is-hidden";

  const bubbleChips = document.createElement("div");
  bubbleChips.className = "peek-bubble-chips is-hidden";

  const bubbleActions = document.createElement("div");
  bubbleActions.className = "peek-bubble-actions";

  const replyBtn = document.createElement("button");
  replyBtn.type = "button";
  replyBtn.className = "peek-action-btn peek-action-btn-primary";
  replyBtn.innerHTML = icon("reply") + "Reply";
  replyBtn.title = "Reply to Claudia";

  const openBtn = document.createElement("button");
  openBtn.type = "button";
  openBtn.className = "peek-action-btn";
  openBtn.innerHTML = icon("expand") + "Open chat";
  openBtn.title = "Open full chat window";

  const closeBubbleBtn = document.createElement("button");
  closeBubbleBtn.type = "button";
  closeBubbleBtn.className = "peek-action-btn peek-action-btn-close";
  closeBubbleBtn.innerHTML = icon("close");
  closeBubbleBtn.title = "Dismiss";
  closeBubbleBtn.setAttribute("aria-label", "Dismiss bubble");

  head.append(title, openBtn, closeBubbleBtn);
  bubbleActions.append(bubbleChips, replyBtn);
  const transcript = document.createElement("div");
  transcript.className = "peek-transcript";
  transcript.tabIndex = 0;
  transcript.append(question, bubbleText, bubbleNote);
  bubbleView.append(transcript, bubbleActions);
  bubbleText.setAttribute("aria-live", "polite");

  // Quick Ask view
  const askView = document.createElement("div");
  askView.className = "peek-ask is-hidden";

  const askRow = document.createElement("div");
  askRow.className = "peek-ask-row";

  const askInput = document.createElement("input");
  askInput.type = "text";
  askInput.className = "peek-ask-input";
  askInput.placeholder = "Ask Claudia…";
  askInput.setAttribute("aria-label", "Ask Claudia");

  const sendBtn = document.createElement("button");
  sendBtn.type = "button";
  sendBtn.className = "peek-action-btn peek-action-btn-primary";
  sendBtn.innerHTML = icon("send");
  sendBtn.setAttribute("aria-label", "Send question");
  sendBtn.disabled = true;

  const askStatus = document.createElement("div");
  askStatus.className = "peek-ask-status is-hidden";
  askStatus.setAttribute("role", "status");

  askRow.append(askInput, sendBtn);
  askView.append(askRow, askStatus);
  panel.append(head, bubbleView, askView);

  const syncAskButton = () => {
    if (isBusy) {
      sendBtn.classList.add("is-stop");
      sendBtn.innerHTML = icon("stop");
      sendBtn.title = "Stop generation";
      sendBtn.setAttribute("aria-label", "Stop generation");
      sendBtn.disabled = false;
    } else {
      sendBtn.classList.remove("is-stop");
      sendBtn.innerHTML = icon("send");
      sendBtn.title = "Send question";
      sendBtn.setAttribute("aria-label", "Send question");
      sendBtn.disabled = !askInput.value.trim();
    }
  };

  const cancelActiveAsk = () => {
    if (!isBusy || !activeStreamId) return;
    cancelledStreamId = activeStreamId;
    askStatus.textContent = "Stopping…";
    void cancelChatGeneration(activeStreamId).catch(() => {});
  };

  const avatarBtn = document.createElement("button");
  avatarBtn.type = "button";
  avatarBtn.setAttribute("aria-label", "Quick Ask · Drag to move");
  const setPortrait = createPortrait(avatarBtn);
  askInput.addEventListener("input", () => {
    syncAskButton();
    avatarBtn.classList.toggle("attentive", !!askInput.value);
  });
  root.append(panel, avatarBtn);

  const clearDismissTimer = () => {
    if (dismissTimerId !== null) {
      window.clearTimeout(dismissTimerId);
      dismissTimerId = null;
    }
  };

  const scheduleAutoDismiss = (secs: number) => {
    clearDismissTimer();
    const clamped = Math.max(4, Math.min(60, secs || 10));
    pendingDismissMs = clamped * 1000;
    if (isHovered || panel.contains(document.activeElement) || uiMode !== "bubble") {
      return;
    }
    dismissTimerId = window.setTimeout(() => {
      dismissTimerId = null;
      if (uiMode === "bubble" && !isHovered) {
        void enterIdle();
      }
    }, pendingDismissMs);
  };

  const syncEmotion = (raw: string) => {
    currentEmotion = normalizeEmotion(raw);
    applyAmbientTheme(root, currentEmotion, tintEnabled);
    void setPortrait(currentEmotion);
  };

  void listen<boolean>("claudia://ambient-tint", event => {
    tintEnabled = event.payload;
    applyAmbientTheme(root, currentEmotion, tintEnabled);
  });
  void getConfig().then(config => {
    tintEnabled = config.appearance.dynamic_tint ?? true;
    applyAmbientTheme(root, currentEmotion, tintEnabled);
  }).catch(() => { /* Keep the default tint if configuration is unavailable. */ });

  let transitionSeq = 0;

  const waitNextPaint = (): Promise<void> =>
    new Promise((resolve) => {
      // WebKit can defer animation frames while a just-shown window is mapping.
      const timeout = window.setTimeout(resolve, 120);
      window.requestAnimationFrame(() => {
        window.requestAnimationFrame(() => {
          window.clearTimeout(timeout);
          resolve();
        });
      });
    });

  const enterIdle = async (alreadyResized = false) => {
    clearDismissTimer();
    if (isBusy && activeStreamId) {
      cancelActiveAsk();
    }
    if (uiMode === "idle" && panel.classList.contains("is-hidden")) return;
    const seq = ++transitionSeq;
    uiMode = "idle";
    const restoreFocus = panel.contains(document.activeElement);
    panel.inert = true;
    panel.classList.remove("is-open");
    avatarBtn.classList.remove("attentive");
    if (!matchMedia("(prefers-reduced-motion: reduce)").matches) {
      await new Promise((resolve) => window.setTimeout(resolve, 160));
    }
    if (seq !== transitionSeq) return;
    panel.classList.remove("is-ask-mode");
    panel.classList.add("is-hidden");
    bubbleView.classList.add("is-hidden");
    askView.classList.add("is-hidden");
    askStatus.classList.add("is-hidden");
    if (alreadyResized) {
      if (restoreFocus) avatarBtn.focus();
      return;
    }
    try {
      const state = await setPeekUiState("idle");
      if (restoreFocus && state.visible && seq === transitionSeq) avatarBtn.focus();
    } catch {
      // Non-fatal
    }
  };

  const enterQuickAsk = async (alreadyResized = false) => {
    clearDismissTimer();
    const seq = ++transitionSeq;
    const wasAlreadyExpanded = !panel.classList.contains("is-hidden");
    uiMode = "quick_ask";

    if (!wasAlreadyExpanded) {
      panel.classList.remove("is-open");
      panel.classList.add("is-hidden");
    }
    if (!alreadyResized) {
        try {
          const state = await setPeekUiState("quick_ask", 104);
          if (!state.visible) return;
        } catch {
          if (seq === transitionSeq) void enterIdle();
          return;
        }
    }
    if (seq !== transitionSeq) return;

    title.textContent = "Quick Ask";
    avatarBtn.classList.toggle("attentive", !!askInput.value);
    panel.classList.add("is-ask-mode");
    bubbleView.classList.add("is-hidden");
    askView.classList.remove("is-hidden");
    askStatus.classList.toggle("is-hidden", !isBusy);
    panel.classList.remove("is-hidden");

    await waitNextPaint();
    if (seq !== transitionSeq) return;
    panel.inert = false;
    panel.classList.add("is-open");
    if (!isBusy) askInput.focus();
  };

  const renderBubbleChips = (chips?: PeekActionChip[]) => {
    bubbleChips.innerHTML = "";
    if (!chips || chips.length === 0) {
      bubbleChips.classList.add("is-hidden");
      return;
    }

    for (const chip of chips.slice(0, 2)) {
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = "peek-action-btn peek-chip-btn";
      btn.textContent = chip.label;
      btn.addEventListener("click", () => {
        btn.disabled = true;
        const execPromise =
          chip.action_kind === "media"
            ? runDirectMediaControl(chip.command as "play_pause" | "next" | "previous")
            : runDirectTimerControl(
                chip.command as "start_5m_break" | "pomodoro" | "stop" | "skip" | "add_5m" | "status",
              );

        void execPromise
          .then((res) => {
            bubbleNote.textContent = res.status_text;
            bubbleNote.classList.remove("is-hidden");
            transcript.scrollTop = transcript.scrollHeight;
          })
          .catch((err: unknown) => {
            bubbleNote.textContent = err instanceof Error ? err.message : String(err);
            bubbleNote.classList.remove("is-hidden");
            transcript.scrollTop = transcript.scrollHeight;
            btn.disabled = false;
          });
      });
      bubbleChips.append(btn);
    }
    bubbleChips.classList.remove("is-hidden");
  };

  const showBubble = async (
    text: string,
    emotion: string,
    autoHideSecs: number,
    note?: string | null,
    playSfx = true,
    skipResize = false,
    chips?: PeekActionChip[],
    prompt?: string,
  ) => {
    syncEmotion(emotion);
    const seq = ++transitionSeq;
    const wasAlreadyExpanded = !panel.classList.contains("is-hidden");
    uiMode = "bubble";

    if (!wasAlreadyExpanded) {
      panel.classList.remove("is-open");
      panel.classList.add("is-hidden");
    }

    if (!skipResize) {
      const approxLines = text.split("\n").reduce(
        (total, line) => total + Math.max(1, Math.ceil(line.length / 36)), 0,
      );
      const hasChips = Boolean(chips && chips.length > 0);
      const heightHint = Math.min(
        230,
        Math.max(122, 102 + approxLines * 21 + (prompt ? 26 : 0) + (note ? 28 : 0) + (hasChips ? 34 : 0)),
      );
      try {
        const state = await setPeekUiState("bubble", heightHint);
        if (!state.visible) return;
      } catch {
        if (seq === transitionSeq) void enterIdle();
        return;
      }
      if (seq !== transitionSeq) return;
    }

    title.textContent = "Claudia";
    avatarBtn.classList.remove("attentive");
    question.textContent = prompt ?? "";
    question.classList.toggle("is-hidden", !prompt);
    replyBtn.classList.toggle("peek-action-btn-primary", !chips?.length);
    transcript.scrollTop = 0;
    bubbleText.textContent = text;
    renderBubbleChips(chips);
    if (note) {
      bubbleNote.textContent = note;
      bubbleNote.classList.remove("is-hidden");
    } else {
      bubbleNote.classList.add("is-hidden");
    }
    panel.classList.remove("is-ask-mode", "is-hidden");
    askView.classList.add("is-hidden");
    bubbleView.classList.remove("is-hidden");

    await waitNextPaint();
    if (seq !== transitionSeq) return;
    panel.inert = false;
    panel.classList.add("is-open");

    if (playSfx) {
      sfx.playBubbleChime(0, currentEmotion);
    }
    scheduleAutoDismiss(autoHideSecs);
  };

  const submitQuickAsk = async () => {
    const text = askInput.value.trim();
    if (!text || isBusy) return;

    sfx.unlock();
    isBusy = true;
    cancelledStreamId = null;
    void setPortrait("thinking");
    avatarBtn.classList.remove("attentive");
    askInput.disabled = true;
    syncAskButton();
    askView.classList.add("waiting");
    askStatus.removeAttribute("title");
    askStatus.textContent = "Claudia is typing…";
    askStatus.classList.remove("is-hidden");

    const streamId = `peek-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`;
    activeStreamId = streamId;

    try {
      const response = await sendMessage({
        content: text,
        streamId,
        source: "peek",
      });
      activeStreamId = null;
      cancelledStreamId = null;
      askInput.value = "";
      if (uiMode !== "quick_ask") return;

      const replyText =
        response.failed_summary
          ? "Open chat to see the tool result and retry the answer."
          : response.assistant_messages.map((m) => m.content).join("\n").trim() || "Done.";
      const note = response.pending_action
        ? `Action ready: ${response.pending_action.label} — click Open to review.`
        : response.auto_executed_action
          ? `${response.auto_executed_action.message}`
          : null;

      const quickChips: PeekActionChip[] =
        response.auto_executed_action?.live_card_hint?.kind === "media"
          ? [
              {
                id: "quick-play-pause",
                label: "Play / Pause",
                action_kind: "media",
                command: "play_pause",
              },
              {
                id: "quick-next",
                label: "Next Track",
                action_kind: "media",
                command: "next",
              },
            ]
          : [];

      await showBubble(replyText, response.emotion, 14, note, true, false, quickChips, text);
    } catch (err: unknown) {
      const wasCancelled = cancelledStreamId === streamId;
      cancelledStreamId = null;
      activeStreamId = null;
      if (uiMode !== "quick_ask") return;
      if (wasCancelled) {
        void setPortrait(currentEmotion);
        askStatus.classList.add("is-hidden");
        return;
      }
      const msg = err instanceof Error ? err.message : String(err);
      void setPortrait("worried");
      askStatus.textContent = msg;
      askStatus.title = msg;
      void setPeekUiState("quick_ask", 170).catch(() => {});
      askStatus.classList.remove("is-hidden");
    } finally {
      askView.classList.remove("waiting");
      isBusy = false;
      askInput.disabled = false;
      syncAskButton();
    }
  };

  panel.addEventListener("focusin", clearDismissTimer);
  panel.addEventListener("focusout", () => {
    queueMicrotask(() => {
      if (uiMode === "bubble") scheduleAutoDismiss(pendingDismissMs / 1000);
    });
  });

  // Hover pause for auto-dismiss
  root.addEventListener("mouseenter", () => {
    isHovered = true;
    clearDismissTimer();
  });
  root.addEventListener("mouseleave", () => {
    isHovered = false;
    if (uiMode === "bubble") {
      scheduleAutoDismiss(Math.round(pendingDismissMs / 1000));
    }
  });

  // Keyboard activation does not produce a pointerup event.
  avatarBtn.addEventListener("click", event => {
    if (event.detail === 0) void (uiMode === "idle" ? enterQuickAsk() : enterIdle());
  });
  let pointerStart: { x: number; y: number; dragged: boolean } | null = null;
  avatarBtn.addEventListener("pointerdown", (event) => {
    if (!event.isPrimary || event.button !== 0) return;
    pointerStart = { x: event.screenX, y: event.screenY, dragged: false };
  });
  avatarBtn.addEventListener("pointermove", (event) => {
    if (!pointerStart || pointerStart.dragged || !(event.buttons & 1)) return;
    const dx = Math.abs(event.screenX - pointerStart.x);
    const dy = Math.abs(event.screenY - pointerStart.y);
    if (dx > 5 || dy > 5) {
      pointerStart.dragged = true;
      void getCurrentWindow().startDragging().catch(() => {});
    }
  });
  avatarBtn.addEventListener("pointercancel", () => { pointerStart = null; });
  avatarBtn.addEventListener("pointerleave", () => { pointerStart = null; });
  avatarBtn.addEventListener("pointerup", () => {
    if (!pointerStart) return;
    const wasDragged = pointerStart.dragged;
    pointerStart = null;
    if (wasDragged) return;

    sfx.unlock();
    if (uiMode !== "idle") {
      void enterIdle();
    } else {
      void enterQuickAsk();
    }
  });

  replyBtn.addEventListener("click", () => {
    void enterQuickAsk();
  });
  openBtn.addEventListener("click", () => {
    clearDismissTimer();
    transitionSeq += 1;
    uiMode = "idle";
    panel.inert = true;
    panel.classList.remove("is-open", "is-ask-mode");
    panel.classList.add("is-hidden");
    void openMainFromPeek().catch(() => {});
  });
  closeBubbleBtn.addEventListener("click", () => {
    void enterIdle();
  });
  sendBtn.addEventListener("click", () => {
    if (isBusy) {
      cancelActiveAsk();
    } else {
      void submitQuickAsk();
    }
  });
  askInput.addEventListener("keydown", (event) => {
    if (event.key === "Enter" && !event.shiftKey && !event.isComposing) {
      event.preventDefault();
      void submitQuickAsk();
    } else if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      void enterIdle();
    }
  });

  window.addEventListener("keydown", (event) => {
    if (event.key === "Escape" && uiMode !== "idle") {
      void enterIdle();
    }
  });

  void listen<PeekBubbleEvent>("claudia://peek-bubble", (event) => {
    const p = event.payload;
    void showBubble(p.text, p.emotion, p.auto_hide_secs, null, true, true, p.chips);
  });

  void listen<EmotionChangedEvent>("claudia://emotion-changed", (event) => {
    syncEmotion(event.payload.emotion);
  });

  void listen<ToolStatusEvent>("claudia://tool-status", (event) => {
    const p = event.payload;
    if (!activeStreamId || p.stream_id !== activeStreamId) return;
    if (uiMode === "quick_ask" && isBusy) {
      askStatus.textContent = `${p.label}...`;
      askStatus.classList.remove("is-hidden");
    }
  });

  void listen<StreamBubbleEvent>("claudia://stream-bubble", (event) => {
    const p = event.payload;
    if (!activeStreamId || p.stream_id !== activeStreamId || uiMode !== "quick_ask") return;
    syncEmotion(p.emotion);
    if (uiMode === "quick_ask" && isBusy) {
      askStatus.textContent = p.content;
      askStatus.classList.remove("is-hidden");
    }
  });

  void listen<OverlayStateSnapshot>("claudia://peek-toggle-quick-ask", ({ payload }) => {
    if (payload.visible && payload.ui_state === "quick_ask") {
      void enterQuickAsk(true);
    } else {
      void enterIdle(true);
    }
  });

  void listen<OverlayStateSnapshot>("claudia://overlay-changed", (event) => {
    if (!event.payload.visible && uiMode !== "idle") {
      clearDismissTimer();
      transitionSeq += 1;
      uiMode = "idle";
      panel.inert = true;
      panel.classList.remove("is-open", "is-ask-mode");
      panel.classList.add("is-hidden");
      bubbleView.classList.add("is-hidden");
      askView.classList.add("is-hidden");
      askStatus.classList.add("is-hidden");
    }
  });

  try {
    const state = await getOverlayState();
    syncEmotion(state.emotion);
  } catch {
    syncEmotion("neutral");
  }
}

window.addEventListener("DOMContentLoaded", () => {
  void initPeek();
});
