import { renderSkill, type DecideSkill } from "./skills";
import { icon } from "./ambang";
import {
  runDirectMediaControl,
  runDirectTimerControl,
  type ActionExecutionResult,
  type FailedSummary,
  type InvestigationCard,
  type SkillCard,
  type LiveCardHint,
  type MessageRecord,
  type PendingActionPayload,
  type DownloadQuality,
  type ReplyPreview,
} from "../lib/ipc";
import { renderSafeMessageContent } from "../lib/safe-render";
import { buildStickerElement } from "../lib/stickers";

export interface ErrorBannerOptions {
  canRetry: boolean;
  showApiKeyButton: boolean;
}

export interface ChatFeedCallbacks {
  onReplySelect: (target: ReplyPreview) => void;
  onRetry: () => void;
  onOpenApiKey: () => void;
  onResumeRead: (id: string, alwaysAllow?: boolean) => Promise<void>;
  onConfirmAction: (
    actionId: string,
    alwaysAllow: boolean,
    downloadQuality?: DownloadQuality,
  ) => Promise<ActionExecutionResult>;
  onRejectAction: (actionId: string) => Promise<ActionExecutionResult>;
}

export interface PendingAttachmentOptions {
  imageDataUrl?: string | null;
  attachmentNote?: string | null;
}

export interface ChatFeedController {
  element: HTMLElement;
  setMessages: (messages: MessageRecord[]) => void;
  appendMessage: (message: MessageRecord, imageDataUrl?: string | null) => HTMLElement;
  appendFailedSummary: (failure: FailedSummary) => void;
  appendSkill: (card: SkillCard, decide: DecideSkill) => void;
  appendInvestigation: (investigation: InvestigationCard) => void;
  appendActionCard: (action: PendingActionPayload) => void;
  appendAutoActionNotice: (result: ActionExecutionResult) => void;
  appendPendingUserMessage: (
    content: string,
    replyTarget: ReplyPreview | null,
    attachments?: PendingAttachmentOptions,
  ) => HTMLElement;
  replacePendingMessage: (
    pendingEl: HTMLElement,
    saved: MessageRecord,
    imageDataUrl?: string | null,
  ) => void;
  removeElement: (el: HTMLElement) => void;
  showTyping: (label?: string) => void;
  hideTyping: () => void;
  focusMessage: (messageId: string) => boolean;
  showError: (message: string, options: ErrorBannerOptions) => void;
  clearError: () => void;
}

function formatEpochTime(epochMs: number): string {
  const date = new Date(epochMs);
  return date.toLocaleTimeString([], {
    hour: "2-digit",
    minute: "2-digit",
    hour12: false,
  });
}

function getMinuteKey(epochMs: number): string {
  return String(Math.floor(epochMs / 60_000));
}

function makeSnippet(text: string): string {
  const compact = text.replace(/\s+/g, " ").trim();
  return compact.length > 80 ? `${compact.slice(0, 80)}…` : compact;
}

export function createChatFeed(callbacks: ChatFeedCallbacks): ChatFeedController {
  const feed = document.createElement("main");
  feed.className = "chat-feed";
  feed.tabIndex = 0;
  feed.setAttribute("aria-label", "Conversation");
  feed.setAttribute("aria-live", "polite");

  const inner = document.createElement("div");
  inner.className = "chat-feed-inner";

  const messagesList = document.createElement("div");
  messagesList.className = "chat-messages";

  const typingRow = document.createElement("div");
  typingRow.className = "typing-indicator is-hidden";
  const typingLabel = document.createElement("span");
  typingLabel.className = "typing-label";
  typingLabel.textContent = "Claudia is typing";
  const typingDots = document.createElement("span");
  typingDots.className = "typing-dots";
  typingDots.setAttribute("aria-hidden", "true");
  typingDots.innerHTML = "<span></span><span></span><span></span>";
  typingRow.append(typingLabel, typingDots);

  const errorBanner = document.createElement("div");
  errorBanner.className = "chat-error-banner is-hidden";

  inner.append(messagesList, typingRow, errorBanner);
  feed.append(inner);

  const reading = document.createElement("div");
  reading.className = "reading";
  const latest = document.createElement("button");
  latest.className = "icon-btn latest";
  latest.setAttribute("aria-label", "Jump to latest message");
  latest.innerHTML = icon("send");
  latest.hidden = true;
  reading.append(feed, latest);
  let follow = true;
  feed.addEventListener("scroll", () => {
    follow = feed.scrollHeight - feed.clientHeight - feed.scrollTop < 32;
    latest.hidden = follow;
  }, { passive: true });
  latest.onclick = () => {
    follow = true;
    scrollToBottom(false);
  };
  new ResizeObserver(() => {
    if (follow) scrollToBottom(false);
  }).observe(feed);

  let pendingScrollFrame: number | null = null;
  let pendingSmoothScroll = false;

  const scrollToBottom = (smooth = true) => {
    if (!follow && smooth) {
      latest.hidden = false;
      return;
    }
    if (smooth) {
      pendingSmoothScroll = true;
    }
    if (pendingScrollFrame !== null) {
      return;
    }
    pendingScrollFrame = requestAnimationFrame(() => {
      pendingScrollFrame = null;
      const useSmooth = pendingSmoothScroll;
      pendingSmoothScroll = false;
      feed.scrollTo({
        top: feed.scrollHeight,
        behavior: useSmooth && !matchMedia("(prefers-reduced-motion: reduce)").matches ? "smooth" : "auto",
      });
    });
  };

  const buildBubbleItem = (
    message: MessageRecord,
    allowReply: boolean,
    imageDataUrl?: string | null,
  ): HTMLElement => {
    const isClaudia = message.role !== "user";
    const senderLabel = isClaudia ? "Claudia" : "You";

    const item = document.createElement("div");
    item.className = "message-item";
    if (message.id) {
      item.dataset.messageId = message.id;
    }

    const bubble = document.createElement("div");
    bubble.className = "message-bubble";

    if (message.reply_to_preview) {
      const quote = document.createElement("div");
      quote.className = "message-quote";

      const quoteSender = document.createElement("span");
      quoteSender.className = "message-quote-sender";
      quoteSender.textContent = message.reply_to_preview.sender;

      const quoteText = document.createElement("span");
      quoteText.className = "message-quote-text";
      quoteText.textContent = message.reply_to_preview.snippet;

      quote.append(quoteSender, quoteText);
      bubble.append(quote);
    }

    if (imageDataUrl || message.has_image || message.attachment_note) {
      const attachBox = document.createElement("div");
      attachBox.className = "message-attachments";

      if (imageDataUrl) {
        const img = document.createElement("img");
        img.className = "message-attachment-thumb";
        img.src = imageDataUrl;
        img.alt = "Screenshot terlampir";
        attachBox.append(img);
      }

      if (message.attachment_note) {
        const badge = document.createElement("span");
        badge.className = "message-attachment-badge";
        badge.textContent = message.attachment_note;
        attachBox.append(badge);
      } else if (message.has_image) {
        const badge = document.createElement("span");
        badge.className = "message-attachment-badge";
        badge.textContent = "Screenshot";
        attachBox.append(badge);
      }

      bubble.append(attachBox);
    }

    if (
      !(
        message.content === "[Lampiran]" &&
        (imageDataUrl || message.has_image || message.attachment_note)
      )
    ) {
      const contentBody = document.createElement("div");
      contentBody.className = "message-content";
      renderSafeMessageContent(contentBody, message.content);
      bubble.append(contentBody);
    }

    item.append(bubble);

    if (message.id.startsWith("welcome-")) {
      item.classList.add("welcome");
      bubble.insertAdjacentHTML("afterbegin", icon("stars"));
    }
    if (allowReply && message.id) {
      const replyBtn = document.createElement("button");
      replyBtn.type = "button";
      replyBtn.className = "message-reply-btn";
      replyBtn.innerHTML = icon("reply");
      replyBtn.title = "Reply to this message";
      replyBtn.setAttribute("aria-label", `Reply to ${senderLabel}`);
      replyBtn.addEventListener("click", () => {
        callbacks.onReplySelect({
          id: message.id,
          sender: senderLabel,
          snippet: makeSnippet(message.content),
        });
      });
      item.append(replyBtn);
    }

    return item;
  };

  const createGroupElement = (role: string, createdAt: number): HTMLElement => {
    const isClaudia = role !== "user";
    const group = document.createElement("article");
    group.className = `message-group ${isClaudia ? "is-claudia" : "is-user"}`;
    group.dataset.role = isClaudia ? "assistant" : "user";
    group.dataset.minuteKey = getMinuteKey(createdAt);

    const body = document.createElement("div");
    body.className = "message-group-body";
    const header = document.createElement("time");
    header.className = "message-group-time";
    header.title = new Date(createdAt).toLocaleString();
    header.textContent = formatEpochTime(createdAt);
    group.setAttribute("aria-label", isClaudia ? "Claudia" : "You");

    const bubbles = document.createElement("div");
    bubbles.className = "message-group-bubbles";

    body.append(bubbles, header);
    group.append(body);
    return group;
  };

  const appendToGroupedFeed = (
    message: MessageRecord,
    allowReply: boolean,
    imageDataUrl?: string | null,
  ): HTMLElement => {
    const roleKey = message.role !== "user" ? "assistant" : "user";
    const minuteKey = getMinuteKey(message.created_at);
    const lastGroup = messagesList.lastElementChild as HTMLElement | null;

    let targetGroup: HTMLElement;
    if (
      lastGroup &&
      lastGroup.dataset.role === roleKey &&
      lastGroup.dataset.minuteKey === minuteKey
    ) {
      targetGroup = lastGroup;
    } else {
      const date = new Date(message.created_at);
      const day = date.toDateString();
      targetGroup = createGroupElement(roleKey, message.created_at);
      let previous = lastGroup;
      while (previous && !previous.dataset.day) previous = previous.previousElementSibling as HTMLElement | null;
      targetGroup.dataset.day = day;
      if (previous?.dataset.day !== day) {
        targetGroup.dataset.date = day === new Date().toDateString() ? "Today"
          : date.toLocaleDateString("en", { month: "short", day: "numeric", year: "numeric" });
      }
      messagesList.append(targetGroup);
    }

    const bubblesContainer = targetGroup.querySelector<HTMLElement>(".message-group-bubbles");
    const item = buildBubbleItem(message, allowReply, imageDataUrl);
    if (message.role !== "user" && message.sticker) {
      const stickerEl = buildStickerElement(message.sticker);
      if (stickerEl) {
        bubblesContainer?.append(stickerEl);
      }
    }

    bubblesContainer?.append(item);
    return item;
  };

  const appendLiveControlCard = (hint: LiveCardHint) => {
    const card = document.createElement("div");
    card.className = "live-control-card";

    const header = document.createElement("div");
    header.className = "live-control-head";

    const title = document.createElement("span");
    title.className = "live-control-title";
    title.textContent = hint.title;

    const status = document.createElement("span");
    status.className = "live-control-status";
    status.textContent = hint.subtitle;

    header.append(title, status);

    const controls = document.createElement("div");
    controls.className = "live-control-actions";

    const defs: Array<{ label: string; run: () => Promise<{ status_text: string }> }> =
      hint.kind === "media"
        ? [
            { label: "Prev", run: () => runDirectMediaControl("previous") },
            { label: "Play / Pause", run: () => runDirectMediaControl("play_pause") },
            { label: "Next", run: () => runDirectMediaControl("next") },
          ]
        : [
            { label: "+5m", run: () => runDirectTimerControl("add_5m") },
            { label: "Skip", run: () => runDirectTimerControl("skip") },
            { label: "Stop", run: () => runDirectTimerControl("stop") },
          ];

    for (const def of defs) {
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = "pill-btn";
      btn.textContent = def.label;
      btn.addEventListener("click", () => {
        btn.disabled = true;
        void def
          .run()
          .then((res) => {
            status.textContent = res.status_text;
          })
          .catch((err: unknown) => {
            status.textContent = err instanceof Error ? err.message : String(err);
          })
          .finally(() => {
            btn.disabled = false;
          });
      });
      controls.append(btn);
    }

    card.append(header, controls);
    messagesList.append(card);
    scrollToBottom(true);
  };

  return {
    element: reading,
    setMessages(messages: MessageRecord[]) {
      follow = true;
      messagesList.replaceChildren();
      for (const msg of messages) {
        const allowReply = !msg.id.startsWith("welcome-");
        appendToGroupedFeed(msg, allowReply);
      }
      requestAnimationFrame(() => scrollToBottom(false));
    },
    appendMessage(message: MessageRecord, imageDataUrl?: string | null) {
      const allowReply = !message.id.startsWith("welcome-");
      const item = appendToGroupedFeed(message, allowReply, imageDataUrl);
      item.classList.add("arrive");
      scrollToBottom(true);
      return item;
    },
    appendSkill(card, decide) {
      messagesList.querySelectorAll(".skill-card").forEach(old => old.remove());
      const scroll = () => scrollToBottom(true);
      messagesList.append(renderSkill(card, decide, scroll));
      scroll();
    },
    appendInvestigation(investigation) {
      const card = document.createElement("div");
      card.className = "action-card";
      const addText = (text: string) => {
        const line = document.createElement("p");
        line.className = "action-card-reason";
        line.style.whiteSpace = "pre-wrap";
        line.style.overflowWrap = "anywhere";
        line.textContent = text;
        card.append(line);
      };
      if (investigation.phase === "finding") {
        addText(investigation.message);
        addText("Visible only in this chat view.");
      } else {
        const preview = investigation.phase === "preview" ? investigation : null;
        if (investigation.phase === "check") {
          addText(investigation.source === "web_search"
            ? `Send this query to DuckDuckGo · ${investigation.target}`
            : "Read current Lucid timer status");
          addText(investigation.reason);
          if (investigation.source === "web_search") {
            addText("Decline if the query includes private information.");
          }
        } else if (preview) {
          const evidence = preview.observation;
          const time = formatEpochTime(evidence.observed_at * 1000);
          addText(`${evidence.source === "web_search" ? "Web search" : "Lucid timer status"} · ${time}`);
          addText(evidence.data);
          if (evidence.clipped) addText("Observation shortened.");
          addText(`Analyze shares the observation above and the text below with ${preview.provider}.`);
          addText(`Question · ${preview.question}
Earlier prediction · ${preview.prediction}`);
        }
        const footer = document.createElement("div");
        footer.className = "action-card-actions";
        const approve = document.createElement("button");
        approve.type = "button";
        approve.className = "pill-btn pill-btn-accent";
        approve.textContent = preview ? "Analyze" : "Allow once";
        const decline = document.createElement("button");
        decline.type = "button";
        decline.className = "pill-btn";
        decline.textContent = preview ? "Done" : "Decline";
        const status = document.createElement("span");
        status.setAttribute("role", "status");
        let settled = false;
        const decide = async (allowed: boolean) => {
          if (settled) return;
          settled = true;
          approve.disabled = true;
          decline.disabled = true;
          try {
            if (allowed) {
              await callbacks.onResumeRead(investigation.id, false);
              status.textContent = "Request closed.";
            } else {
              await callbacks.onRejectAction(investigation.id);
              card.remove();
            }
          } catch (error: unknown) {
            status.textContent = error instanceof Error ? error.message : String(error);
          }
        };
        approve.onclick = () => { void decide(true); };
        decline.onclick = () => { void decide(false); };
        footer.append(decline, approve, status);
        card.append(footer);
      }
      messagesList.append(card);
      scrollToBottom(true);
    },
    appendFailedSummary(failure) {
      const card = document.createElement("div");
      card.className = "action-card failed-answer";
      const status = document.createElement("p");
      status.className = "action-card-reason";
      status.textContent = `Could not finish the answer. ${failure.error}`;
      const details = document.createElement("details");
      const label = document.createElement("summary");
      label.textContent = "View tool result";
      const output = document.createElement("div");
      output.className = "tool-output";
      output.textContent = failure.output;
      details.append(label, output);
      const retry = document.createElement("button");
      retry.className = "pill-btn pill-btn-accent";
      retry.textContent = "Retry answer only";
      retry.onclick = async () => {
        retry.disabled = true;
        retry.textContent = "Generating answer...";
        try {
          await callbacks.onResumeRead(failure.id);
          card.remove();
        } catch (err) {
          status.textContent = String(err);
          retry.remove();
        }
      };
      card.append(status, details, retry);
      messagesList.append(card);
      scrollToBottom(true);
    },
    appendActionCard(action: PendingActionPayload) {
      const card = document.createElement("div");
      card.className = "action-card";

      const top = document.createElement("div");
      top.className = "action-card-top";

      const badge = document.createElement("span");
      badge.className = "action-card-badge";
      badge.textContent = action.label;

      const target = document.createElement("span");
      target.className = "action-card-target";
      target.textContent = action.target_summary;
      target.title = action.target_summary;

      top.append(badge, target);

      const reason = document.createElement("p");
      reason.className = "action-card-reason";
      reason.textContent = action.sends_to_provider
        ? `${action.reason} The result will be sent to the active AI provider.`
        : action.reason;

      const footer = document.createElement("div");
      footer.className = "action-card-actions";

      const allowBtn = document.createElement("button");
      allowBtn.type = "button";
      allowBtn.className = "pill-btn pill-btn-accent";
      allowBtn.textContent = "Allow once";

      const alwaysAllowBtn = document.createElement("button");
      alwaysAllowBtn.type = "button";
      alwaysAllowBtn.className = "pill-btn pill-btn-mood";
      alwaysAllowBtn.textContent = "Always Allow";
      alwaysAllowBtn.title = "Permanently allow this action type";

      const rejectBtn = document.createElement("button");
      rejectBtn.type = "button";
      rejectBtn.className = "pill-btn";
      rejectBtn.textContent = "Deny";

      const statusText = document.createElement("span");
      statusText.className = "action-card-status is-hidden";

      const qualitySelect = action.action === "download_youtube" ? document.createElement("select") : null;
      if (qualitySelect) {
        qualitySelect.className = "modal-select";
        qualitySelect.setAttribute("aria-label", "Download quality");
        qualitySelect.append(
          new Option("Up to 720p · 512 MiB", "standard"),
          new Option("Best available up to 4K · 2 GiB", "ultra_hd"),
        );
      }

      let settled = false;
      const handleDecision = async (approved: boolean, alwaysAllow: boolean) => {
        if (settled) return;
        settled = true;
        persistent.hidden = true;
        allowBtn.disabled = true;
        alwaysAllowBtn.disabled = true;
        rejectBtn.disabled = true;
        if (qualitySelect) qualitySelect.disabled = true;
        const quality = qualitySelect
          ? (qualitySelect.value === "ultra_hd" ? "ultra_hd" : "standard")
          : undefined;

        try {
          if (approved && action.sends_to_provider) {
            statusText.textContent = "Generating answer...";
            statusText.classList.remove("is-hidden");
            await callbacks.onResumeRead(action.id, alwaysAllow);
            footer.replaceChildren(statusText);
            statusText.textContent = alwaysAllow ? "Always Allowed" : "Allowed";
            return;
          }
          const result = approved
            ? await callbacks.onConfirmAction(action.id, alwaysAllow, quality)
            : await callbacks.onRejectAction(action.id);

          allowBtn.classList.add("is-hidden");
          alwaysAllowBtn.classList.add("is-hidden");
          rejectBtn.classList.add("is-hidden");

          const statusLabel =
            result.status === "executed"
              ? alwaysAllow
                ? "Always Allowed"
                : "Executed"
              : result.status === "requested"
                ? "Requested"
                : result.status === "rejected"
                  ? "Denied"
                  : "Failed";
          statusText.textContent = result.status === "queued"
            ? "Queued. See Downloads for progress."
            : `${statusLabel}: ${result.message}`;
          statusText.classList.add(`is-${result.status}`);
          statusText.classList.remove("is-hidden");

          if (result.status === "executed" && result.live_card_hint) {
            appendLiveControlCard(result.live_card_hint);
          }
        } catch (err: unknown) {
          allowBtn.classList.add("is-hidden");
          alwaysAllowBtn.classList.add("is-hidden");
          rejectBtn.classList.add("is-hidden");
          const msg = err instanceof Error ? err.message : String(err);
          statusText.textContent = `Failed: ${msg}`;
          statusText.classList.add("is-failed");
          statusText.classList.remove("is-hidden");
        }
      };

      allowBtn.addEventListener("click", () => {
        void handleDecision(true, false);
      });
      alwaysAllowBtn.addEventListener("click", () => {
        void handleDecision(true, true);
      });
      rejectBtn.addEventListener("click", () => {
        void handleDecision(false, false);
      });

      const persistent = document.createElement("details");
      persistent.className = "persistent-access";
      const summary = document.createElement("summary");
      summary.textContent = "Always allow this action type…";
      const explanation = document.createElement("p");
      explanation.textContent = "Future requests of this type will run without asking again.";
      persistent.append(summary, explanation, alwaysAllowBtn);
      footer.append(rejectBtn, allowBtn);
      if (action.action !== "close_app" && action.action !== "download_youtube") footer.append(persistent);
      footer.append(statusText);
      card.append(top, reason);
      if (qualitySelect) card.append(qualitySelect);
      card.append(footer);

      messagesList.append(card);
      scrollToBottom(true);
    },
    appendAutoActionNotice(result: ActionExecutionResult) {
      const notice = document.createElement("div");
      notice.className = `auto-action-notice is-${result.status}`;
      const prefix = result.status === "executed" ? "Auto-executed" : "Auto-action failed";
      notice.textContent = `${prefix}: ${result.message}`;
      messagesList.append(notice);
      if (result.status === "executed" && result.live_card_hint) {
        appendLiveControlCard(result.live_card_hint);
      }
      scrollToBottom(true);
    },
    appendPendingUserMessage(
      content: string,
      replyTarget: ReplyPreview | null,
      attachments?: PendingAttachmentOptions,
    ) {
      const pending: MessageRecord = {
        id: "",
        session_id: "",
        role: "user",
        character_id: null,
        content: content || "[Lampiran]",
        emotion: null,
        sticker: null,
        reply_to_id: replyTarget?.id ?? null,
        reply_to_preview: replyTarget,
        has_image: Boolean(attachments?.imageDataUrl),
        attachment_note: attachments?.attachmentNote ?? null,
        created_at: Date.now(),
      };
      const item = appendToGroupedFeed(pending, false, attachments?.imageDataUrl);
      follow = true;
      item.classList.add("is-pending");
      scrollToBottom(true);
      return item;
    },
    replacePendingMessage(
      pendingEl: HTMLElement,
      saved: MessageRecord,
      imageDataUrl?: string | null,
    ) {
      const realItem = buildBubbleItem(saved, true, imageDataUrl);
      pendingEl.replaceWith(realItem);
      scrollToBottom(true);
    },
    removeElement(el: HTMLElement) {
      const group = el.closest<HTMLElement>(".message-group");
      el.remove();
      if (group) {
        const remaining = group.querySelectorAll(".message-item").length;
        if (remaining === 0) {
          group.remove();
        }
      }
    },
    showTyping(label?: string) {
      typingLabel.textContent = label && label.trim() ? label.trim() : "Claudia is typing";
      typingRow.classList.remove("is-hidden");
      scrollToBottom(true);
    },
    hideTyping() {
      typingRow.classList.add("is-hidden");
      typingLabel.textContent = "Claudia is typing";
    },
    focusMessage(messageId: string): boolean {
      const target = messagesList.querySelector<HTMLElement>(
        `[data-message-id="${CSS.escape(messageId)}"]`,
      );
      if (!target) {
        return false;
      }
      if (pendingScrollFrame !== null) {
        cancelAnimationFrame(pendingScrollFrame);
        pendingScrollFrame = null;
        pendingSmoothScroll = false;
      }
      follow = false;
      target.scrollIntoView({ behavior: matchMedia("(prefers-reduced-motion: reduce)").matches ? "auto" : "smooth", block: "center" });
      target.classList.remove("is-search-highlight");
      void target.offsetWidth;
      target.classList.add("is-search-highlight");
      window.setTimeout(() => {
        target.classList.remove("is-search-highlight");
      }, 2200);
      return true;
    },
    showError(message: string, options: ErrorBannerOptions) {
      errorBanner.replaceChildren();

      const msgText = document.createElement("p");
      msgText.className = "chat-error-text";
      msgText.textContent = message;

      const btnRow = document.createElement("div");
      btnRow.className = "chat-error-actions";

      if (options.canRetry) {
        const retryBtn = document.createElement("button");
        retryBtn.type = "button";
        retryBtn.className = "pill-btn pill-btn-accent";
        retryBtn.textContent = "Retry";
        retryBtn.addEventListener("click", () => {
          callbacks.onRetry();
        });
        btnRow.append(retryBtn);
      }

      if (options.showApiKeyButton) {
        const keyBtn = document.createElement("button");
        keyBtn.type = "button";
        keyBtn.className = "pill-btn pill-btn-mood";
        keyBtn.textContent = "Set API Key";
        keyBtn.addEventListener("click", () => {
          callbacks.onOpenApiKey();
        });
        btnRow.append(keyBtn);
      }

      errorBanner.append(msgText);
      if (btnRow.childNodes.length > 0) {
        errorBanner.append(btnRow);
      }
      errorBanner.classList.remove("is-hidden");
      scrollToBottom(true);
    },
    clearError() {
      errorBanner.classList.add("is-hidden");
      errorBanner.replaceChildren();
    },
  };
}
