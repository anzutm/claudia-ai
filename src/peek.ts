import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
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
  let isHovered = false;
  let dismissTimerId: number | null = null;
  let pendingDismissMs = 10_000;
  let avatarReqToken = 0;
  const missingAvatarUrls = new Set<string>();

  // Left dynamic panel (hidden in idle mode)
  const panel = document.createElement("div");
  panel.className = "peek-panel is-hidden";

  // Bubble view
  const bubbleView = document.createElement("div");
  bubbleView.className = "is-hidden";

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
  replyBtn.textContent = "Reply";
  replyBtn.title = "Reply to Claudia";

  const openBtn = document.createElement("button");
  openBtn.type = "button";
  openBtn.className = "peek-action-btn";
  openBtn.textContent = "Open";
  openBtn.title = "Open full chat window";

  const closeBubbleBtn = document.createElement("button");
  closeBubbleBtn.type = "button";
  closeBubbleBtn.className = "peek-action-btn peek-action-btn-close";
  closeBubbleBtn.textContent = "×";
  closeBubbleBtn.title = "Dismiss";
  closeBubbleBtn.setAttribute("aria-label", "Dismiss bubble");

  bubbleActions.append(replyBtn, openBtn, closeBubbleBtn);
  bubbleView.append(bubbleText, bubbleNote, bubbleChips, bubbleActions);

  // Quick Ask view
  const askView = document.createElement("div");
  askView.className = "is-hidden";

  const askRow = document.createElement("div");
  askRow.className = "peek-ask-row";

  const askInput = document.createElement("input");
  askInput.type = "text";
  askInput.className = "peek-ask-input";
  askInput.placeholder = "Ask Claudia...";
  askInput.setAttribute("aria-label", "Ask Claudia");

  const sendBtn = document.createElement("button");
  sendBtn.type = "button";
  sendBtn.className = "peek-action-btn peek-action-btn-primary";
  sendBtn.textContent = "Send";

  const closeAskBtn = document.createElement("button");
  closeAskBtn.type = "button";
  closeAskBtn.className = "peek-action-btn peek-action-btn-close";
  closeAskBtn.textContent = "×";
  closeAskBtn.title = "Close Quick Ask";
  closeAskBtn.setAttribute("aria-label", "Close Quick Ask");

  const askStatus = document.createElement("div");
  askStatus.className = "peek-ask-status is-hidden";

  askRow.append(askInput, sendBtn, closeAskBtn);
  askView.append(askRow, askStatus);

  panel.append(bubbleView, askView);

  // Right fixed avatar pill (56x56)
  const avatarBtn = document.createElement("button");
  avatarBtn.type = "button";
  avatarBtn.className = "peek-avatar-btn";
  avatarBtn.title = "Click to ask Claudia · Drag to move";
  avatarBtn.setAttribute("aria-label", "Claudia Peek Companion");

  const avatarImg = document.createElement("img");
  avatarImg.className = "peek-avatar-img";
  avatarImg.src = "/avatar/claudia.jpg";
  avatarImg.alt = "Claudia";
  avatarImg.decoding = "async";

  const monogram = document.createElement("span");
  monogram.className = "peek-avatar-monogram is-hidden";
  monogram.textContent = "CD";
  monogram.setAttribute("aria-hidden", "true");

  avatarImg.addEventListener("error", () => {
    avatarImg.classList.add("is-hidden");
    monogram.classList.remove("is-hidden");
  });

  avatarBtn.append(avatarImg, monogram);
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
    if (isHovered || uiMode !== "bubble") {
      return;
    }
    dismissTimerId = window.setTimeout(() => {
      dismissTimerId = null;
      if (uiMode === "bubble" && !isHovered) {
        void enterIdle();
      }
    }, pendingDismissMs);
  };

  const resolveAvatarForEmotion = (emotion: string) => {
    const candidates =
      emotion === "neutral"
        ? ["/avatar/claudia.jpg"]
        : [
            `/avatar/claudia-${emotion}.webp`,
            `/avatar/claudia-${emotion}.png`,
            `/avatar/claudia-${emotion}.jpg`,
            "/avatar/claudia.jpg",
          ];
    const token = ++avatarReqToken;
    const tryIdx = (idx: number) => {
      if (token !== avatarReqToken || idx >= candidates.length) return;
      const url = candidates[idx];
      if (missingAvatarUrls.has(url)) {
        tryIdx(idx + 1);
        return;
      }
      if (avatarImg.getAttribute("src") === url) {
        avatarImg.classList.remove("is-hidden");
        monogram.classList.add("is-hidden");
        return;
      }
      if (url === "/avatar/claudia.jpg") {
        avatarImg.src = url;
        return;
      }
      const probe = new Image();
      probe.onload = () => {
        if (token !== avatarReqToken) return;
        avatarImg.src = url;
        avatarImg.classList.remove("is-hidden");
        monogram.classList.add("is-hidden");
      };
      probe.onerror = () => {
        missingAvatarUrls.add(url);
        tryIdx(idx + 1);
      };
      probe.src = url;
    };
    tryIdx(0);
  };

  const syncEmotion = (raw: string) => {
    const clean = normalizeEmotion(raw);
    currentEmotion = clean;
    applyAmbientTheme(root, clean, true);
    resolveAvatarForEmotion(clean);
  };

  let transitionSeq = 0;

  const waitNextPaint = (): Promise<void> =>
    new Promise((resolve) => {
      window.requestAnimationFrame(() => {
        window.requestAnimationFrame(() => resolve());
      });
    });

  const enterIdle = async () => {
    clearDismissTimer();
    if (uiMode === "idle" && panel.classList.contains("is-hidden")) return;
    const seq = ++transitionSeq;
    uiMode = "idle";
    panel.classList.remove("is-open");
    await new Promise((resolve) => window.setTimeout(resolve, 190));
    if (seq !== transitionSeq) return;
    panel.classList.remove("is-ask-mode");
    panel.classList.add("is-hidden");
    bubbleView.classList.add("is-hidden");
    askView.classList.add("is-hidden");
    askStatus.classList.add("is-hidden");
    try {
      await setPeekUiState("idle");
    } catch {
      // Non-fatal
    }
  };

  const enterQuickAsk = async () => {
    clearDismissTimer();
    const seq = ++transitionSeq;
    const wasAlreadyExpanded = !panel.classList.contains("is-hidden");
    uiMode = "quick_ask";

    if (!wasAlreadyExpanded) {
      panel.classList.remove("is-open");
      panel.classList.add("is-hidden");
    }
    try {
      await setPeekUiState("quick_ask", 104);
    } catch {
      // Non-fatal
    }
    if (seq !== transitionSeq) return;

    panel.classList.add("is-ask-mode");
    bubbleView.classList.add("is-hidden");
    askView.classList.remove("is-hidden");
    askStatus.classList.add("is-hidden");
    panel.classList.remove("is-hidden");

    await waitNextPaint();
    if (seq !== transitionSeq) return;
    panel.classList.add("is-open");
    askInput.focus();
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
          })
          .catch((err: unknown) => {
            bubbleNote.textContent = err instanceof Error ? err.message : String(err);
            bubbleNote.classList.remove("is-hidden");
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
      const approxLines = Math.max(1, Math.ceil(text.length / 40));
      const hasChips = Boolean(chips && chips.length > 0);
      const heightHint = Math.min(
        230,
        Math.max(122, 86 + approxLines * 20 + (note ? 20 : 0) + (hasChips ? 32 : 0)),
      );
      try {
        await setPeekUiState("bubble", heightHint);
      } catch {
        // Non-fatal
      }
      if (seq !== transitionSeq) return;
    }

    bubbleText.classList.remove("is-updating");
    void bubbleText.offsetWidth;
    bubbleText.textContent = text;
    bubbleText.classList.add("is-updating");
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
    askInput.disabled = true;
    sendBtn.disabled = true;
    askStatus.textContent = "Claudia is typing...";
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
      askInput.value = "";

      const replyText =
        response.assistant_messages.map((m) => m.content).join("\n\n").trim() || "Done.";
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

      await showBubble(replyText, response.emotion, 14, note, true, false, quickChips);
    } catch (err: unknown) {
      activeStreamId = null;
      const msg = err instanceof Error ? err.message : String(err);
      askStatus.textContent = msg;
      askStatus.classList.remove("is-hidden");
    } finally {
      isBusy = false;
      askInput.disabled = false;
      sendBtn.disabled = false;
    }
  };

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

  // Distinguish click vs drag on avatar pill
  let pointerStart: { x: number; y: number; dragged: boolean } | null = null;
  avatarBtn.addEventListener("pointerdown", (event) => {
    if (event.button !== 0) return;
    pointerStart = { x: event.screenX, y: event.screenY, dragged: false };
  });
  avatarBtn.addEventListener("pointermove", (event) => {
    if (!pointerStart || pointerStart.dragged) return;
    const dx = Math.abs(event.screenX - pointerStart.x);
    const dy = Math.abs(event.screenY - pointerStart.y);
    if (dx > 5 || dy > 5) {
      pointerStart.dragged = true;
      void getCurrentWindow().startDragging();
    }
  });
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
    panel.classList.remove("is-open", "is-ask-mode");
    panel.classList.add("is-hidden");
    void openMainFromPeek();
  });
  closeBubbleBtn.addEventListener("click", () => {
    void enterIdle();
  });
  closeAskBtn.addEventListener("click", () => {
    void enterIdle();
  });
  sendBtn.addEventListener("click", () => {
    void submitQuickAsk();
  });
  askInput.addEventListener("keydown", (event) => {
    if (event.key === "Enter" && !event.shiftKey) {
      event.preventDefault();
      void submitQuickAsk();
    } else if (event.key === "Escape") {
      event.preventDefault();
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
    if (p.stream_id && activeStreamId && p.stream_id !== activeStreamId) return;
    if (uiMode === "quick_ask" && isBusy) {
      askStatus.textContent = `${p.label}...`;
      askStatus.classList.remove("is-hidden");
    }
  });

  void listen<StreamBubbleEvent>("claudia://stream-bubble", (event) => {
    const p = event.payload;
    if (!activeStreamId || p.stream_id !== activeStreamId) return;
    syncEmotion(p.emotion);
    if (uiMode === "quick_ask" && isBusy) {
      askStatus.textContent = p.content;
      askStatus.classList.remove("is-hidden");
    }
  });

  void listen("claudia://peek-toggle-quick-ask", () => {
    if (uiMode === "quick_ask") {
      void enterIdle();
    } else {
      void enterQuickAsk();
    }
  });

  void listen<OverlayStateSnapshot>("claudia://overlay-changed", (event) => {
    if (!event.payload.visible && uiMode !== "idle") {
      clearDismissTimer();
      transitionSeq += 1;
      uiMode = "idle";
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
