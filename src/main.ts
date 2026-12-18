import { skillVerb } from "./components/skills";
import { createDownloadPanel } from "./components/downloads";
import { emitTo, listen } from "@tauri-apps/api/event";
import { createApiKeyModal } from "./components/api-key-modal";
import { createChatFeed } from "./components/chat-feed";
import { createComposer, type ComposerSubmitPayload } from "./components/composer";
import { createHeader } from "./components/header";
import { createMemoryModal } from "./components/memory-modal";
import { createProviderModal } from "./components/provider-modal";
import { createSearchModal } from "./components/search-modal";
import { createSidebar } from "./components/sidebar";
import { BubbleQueue } from "./lib/bubble-queue";
import { ChatSfxController } from "./lib/sfx";
import { applyAmbientTheme } from "./lib/theme-engine";
import {
  addMemory,
  bootstrapAppState,
  cancelChatGeneration,
  captureScreenshot,
  clearApiKey,
  clearSessionSummary,
  confirmLocalAction,
  deduplicateMemories,
  deleteMemory,
  extractMemoriesNow,
  getAmbientContextPreview,
  getApiKeyStatus,
  getFocusState,
  getProviderSettings,
  getSessionSummary,
  summarizeSessionNow,
  hideWindow,
  listLocalOllamaModels,
  listMemories,
  loadChatHistoryIncluding,
  readClipboardText,
  rejectLocalAction,
  resetChatSession,
  searchMessages,
  resumeReadTurn,
  sendMessage,
  skillCommand,
  skillDecision,
  setContextEnabled,
  setApiKey,
  setDynamicTint,
  setFocusMode,
  setOverlayEnabled,
  setResourceGuardMode,
  updateMemory,
  updateProviderSettings,
  type ApiKeyStatus,
  type EmotionChangedEvent,
  type FocusSnapshot,
  type MessageRecord,
  type OverlayStateSnapshot,
  type ProactiveMessageEvent,
  type ProviderSettingsPayload,
  type ResourceGuardSnapshot,
  type SendMessagePayload,
  type StreamBubbleEvent,
  type ToolStatusEvent,
} from "./lib/ipc";

function createWelcomeMessage(sessionId: string, content: string): MessageRecord {
  return {
    id: `welcome-${Date.now()}`,
    session_id: sessionId,
    role: "assistant",
    character_id: "claudia",
    content,
    emotion: "happy",
    sticker: null,
    reply_to_id: null,
    reply_to_preview: null,
    has_image: false,
    attachment_note: null,
    created_at: Date.now(),
  };
}

function isApiKeyError(message: string): boolean {
  const lower = message.toLowerCase();
  return lower.includes("api key") || lower.includes("kunci");
}

function buildPendingNote(payload: ComposerSubmitPayload): string | null {
  const notes: string[] = [];
  if (payload.screenshot) {
    notes.push(`Screenshot ${payload.screenshot.width}×${payload.screenshot.height}`);
  }
  if (payload.clipboard) {
    notes.push(`Clipboard (${payload.clipboard.char_count} chars)`);
  }
  return notes.length > 0 ? notes.join(" · ") : null;
}

async function bootstrap(): Promise<void> {
  const root = document.querySelector<HTMLElement>("#app");
  if (!root) return;

  let currentKeyStatus: ApiKeyStatus = {
    has_api_key: false,
    source: "none",
    masked_preview: null,
  };
  let currentProviderSettings: ProviderSettingsPayload | null = null;
  let currentFocusState: FocusSnapshot = {
    enabled: false,
    until_timestamp: null,
    remaining_secs: null,
  };
  let currentGuardState: ResourceGuardSnapshot = {
    active: false,
    mode: "auto",
    reason: null,
    vram_unloaded: false,
    updated_at_ms: 0,
  };
  let currentOverlayState: OverlayStateSnapshot = {
    enabled: true,
    mode: "pill",
    auto_hide_bubble_secs: 10,
    ui_state: "idle",
    suppressed_by_guard: false,
    visible: false,
    emotion: "neutral",
  };
  let currentEmotion = "neutral";
  let dynamicTintEnabled = true;
  let activeSessionId: string | null = null;
  let lastFailedSubmit: ComposerSubmitPayload | null = null;
  let isBusy = false;
  let activeStreamId: string | null = null;
  let streamedEls: HTMLElement[] = [];
  let focusPollTimerId: number | null = null;

  const sidebarBackdrop = document.createElement("div");
  sidebarBackdrop.className = "sidebar-backdrop is-hidden";

  const closeMobileSidebar = () => {
    root.classList.remove("is-sidebar-open");
    sidebarBackdrop.classList.add("is-hidden");
  };

  const toggleMobileSidebar = () => {
    if (window.innerWidth >= 900) {
      closeMobileSidebar();
      root.classList.toggle("is-sidebar-collapsed");
      return;
    }
    const nextOpen = !root.classList.contains("is-sidebar-open");
    root.classList.toggle("is-sidebar-open", nextOpen);
    sidebarBackdrop.classList.toggle("is-hidden", !nextOpen);
  };

  window.addEventListener("resize", () => {
    if (window.innerWidth >= 900 && root.classList.contains("is-sidebar-open")) {
      closeMobileSidebar();
    }
  });

  let sidebarController: ReturnType<typeof createSidebar>;
  let headerController: ReturnType<typeof createHeader>;
  let chatFeedController: ReturnType<typeof createChatFeed>;
  let composerController: ReturnType<typeof createComposer>;
  let apiKeyModalController: ReturnType<typeof createApiKeyModal>;
  let providerModalController: ReturnType<typeof createProviderModal>;
  let memoryModalController: ReturnType<typeof createMemoryModal>;
  let searchModalController: ReturnType<typeof createSearchModal>;

  sidebarBackdrop.addEventListener("click", closeMobileSidebar);
  window.addEventListener("keydown", (event) => {
    if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "f") {
      event.preventDefault();
      if (root.querySelector(".modal-backdrop[open]")) return;
      closeMobileSidebar();
      searchModalController?.open();
      return;
    }
    if (event.key === "Escape") {
      if (root.querySelector(".modal-backdrop[open]")) return;
      if (root.classList.contains("is-sidebar-open")) {
        closeMobileSidebar();
        return;
      }
      if (isBusy && activeStreamId) {
        event.preventDefault();
        handleCancelGeneration();
      }
    }
  });

  const sfx = new ChatSfxController();
  sfx.attachUnlockListeners();

  const bubbleQueue = new BubbleQueue({
    onShowTyping: () => chatFeedController.showTyping(),
    onHideTyping: () => chatFeedController.hideTyping(),
    onAppendMessage: (msg, index, emotion) => {
      chatFeedController.appendMessage(msg);
      sfx.playBubbleChime(index, emotion);
    },
    onEmotionChange: (emotion) => syncExpression(emotion),
  });

  let thinkingTimer: number | undefined;
  const syncExpression = (emotion: string) => {
    clearTimeout(thinkingTimer);
    currentEmotion = emotion;
    composerController.setExpression(emotion);
    sidebarController.setExpression(emotion);
    applyAmbientTheme(root, emotion, dynamicTintEnabled);
  };

  window.setInterval(() => {
    if (dynamicTintEnabled) {
      applyAmbientTheme(root, currentEmotion, true);
    }
  }, 15 * 60_000);

  const applyResourceGuardSnapshot = (snapshot: ResourceGuardSnapshot) => {
    currentGuardState = snapshot;
    headerController.setResourceGuardState(snapshot);
    sidebarController.setResourceGuardState(snapshot);
  };

  const applyOverlaySnapshot = (snapshot: OverlayStateSnapshot) => {
    currentOverlayState = snapshot;
    headerController.setOverlayState(snapshot);
  };

  const syncFocusExpiryTimer = () => {
    const needsTimer = currentFocusState.enabled && currentFocusState.until_timestamp !== null;
    if (needsTimer && focusPollTimerId === null) {
      focusPollTimerId = window.setInterval(() => {
        void getFocusState()
          .then((snapshot) => applyFocusSnapshot(snapshot))
          .catch(() => undefined);
      }, 30_000);
    } else if (!needsTimer && focusPollTimerId !== null) {
      window.clearInterval(focusPollTimerId);
      focusPollTimerId = null;
    }
  };

  const applyFocusSnapshot = (snapshot: FocusSnapshot) => {
    currentFocusState = snapshot;
    headerController.setFocusState(snapshot);
    syncFocusExpiryTimer();
  };

  const refreshContextPreview = async (forceRefresh = false) => {
    if (!sidebarController.isContextEnabled()) return;
    sidebarController.setContextLoading(true);
    try {
      const preview = await getAmbientContextPreview(forceRefresh);
      sidebarController.updateContextPreview(preview);
    } catch {
      // Keep UI resilient if context preview fails.
    } finally {
      sidebarController.setContextLoading(false);
    }
  };

  const setBusyState = (busy: boolean) => {
    isBusy = busy;
    headerController.setBusy(busy);
    composerController.setBusy(busy);
    clearTimeout(thinkingTimer);
    if (busy) {
      thinkingTimer = window.setTimeout(() => composerController.setExpression("thinking"), 300);
    } else {
      composerController.setExpression(currentEmotion);
    }
  };

  let cancelledStreamId: string | null = null;

  const handleCancelGeneration = () => {
    if (!isBusy || !activeStreamId) return;
    cancelledStreamId = activeStreamId;
    chatFeedController.showTyping("Stopping");
    void cancelChatGeneration(activeStreamId).catch(() => {});
  };

  const handleSend = async (payload: ComposerSubmitPayload) => {
    if (isBusy) return;
    sfx.unlock();
    bubbleQueue.flush();
    chatFeedController.clearError();
    lastFailedSubmit = null;
    cancelledStreamId = null;
    setBusyState(true);

    if (skillVerb(payload.text)) {
      const streamId = crypto.randomUUID();
      activeStreamId = streamId;
      try {
        if (payload.replyTo || payload.clipboard || payload.screenshot) throw new Error("Use standalone text for skills.");
        const card = await skillCommand(payload.text, streamId);
        if (cancelledStreamId !== streamId) chatFeedController.appendSkill(card, skillDecision);
        else if (card.kind === "review") await skillDecision({ id: card.id, choice: "cancel" });
      } catch (error) {
        composerController.setDraft(payload.text);
        if (cancelledStreamId !== streamId) {
          chatFeedController.showError(String(error), { canRetry: false, showApiKeyButton: false });
        }
      } finally {
        activeStreamId = null;
        chatFeedController.hideTyping();
        setBusyState(false);
      }
      return;
    }

    const imageDataUrl = payload.screenshot
      ? `data:${payload.screenshot.mime_type};base64,${payload.screenshot.data_base64}`
      : null;

    const pendingEl = chatFeedController.appendPendingUserMessage(
      payload.text,
      payload.replyTo,
      {
        imageDataUrl,
        attachmentNote: buildPendingNote(payload),
      },
    );
    chatFeedController.showTyping();

    const streamId = `stream-${Date.now()}-${Math.random().toString(36).slice(2, 7)}`;
    activeStreamId = streamId;
    streamedEls = [];

    let committed = false;
    try {
      const response = await sendMessage({
        content: payload.text,
        replyToId: payload.replyTo?.id ?? null,
        includeAmbientContext: sidebarController.isContextEnabled(),
        clipboardText: payload.clipboard?.text ?? null,
        image: payload.screenshot
          ? {
              data_base64: payload.screenshot.data_base64,
              mime_type: payload.screenshot.mime_type,
              width: payload.screenshot.width,
              height: payload.screenshot.height,
            }
          : null,
        streamId,
        source: "main",
      });

      committed = true;
      activeSessionId = response.session_id;
      activeStreamId = null;
      chatFeedController.replacePendingMessage(pendingEl, response.user_message, imageDataUrl);

      if (streamedEls.length > 0) {
        const alreadyStreamedCount = streamedEls.length;
        chatFeedController.hideTyping();
        for (const el of streamedEls) {
          chatFeedController.removeElement(el);
        }
        streamedEls = [];
        syncExpression(response.emotion);
        for (let idx = 0; idx < response.assistant_messages.length; idx += 1) {
          chatFeedController.appendMessage(response.assistant_messages[idx]);
          if (idx >= alreadyStreamedCount) {
            sfx.playBubbleChime(idx, response.emotion);
          }
        }
      } else {
        await bubbleQueue.play(response.assistant_messages, response.emotion);
      }

      if (response.failed_summary) {
        chatFeedController.hideTyping();
        chatFeedController.appendFailedSummary(response.failed_summary);
      }
      if (response.auto_executed_action) {
        chatFeedController.appendAutoActionNotice(response.auto_executed_action);
      } else if (response.pending_action) {
        chatFeedController.appendActionCard(response.pending_action);
      }

      if (response.investigation) chatFeedController.appendInvestigation(response.investigation);

      if (response.ambient_preview) {
        sidebarController.updateContextPreview(response.ambient_preview);
      }
    } catch (err: unknown) {
      const wasCancelled = cancelledStreamId === streamId;
      cancelledStreamId = null;
      activeStreamId = null;
      for (const el of streamedEls) {
        chatFeedController.removeElement(el);
      }
      streamedEls = [];
      chatFeedController.hideTyping();
      chatFeedController.removeElement(pendingEl);

      if (wasCancelled) {
        lastFailedSubmit = null;
        composerController.setDraft(payload.text);
        return;
      }

      lastFailedSubmit = committed ? null : payload;

      const message = err instanceof Error ? err.message : String(err);
      chatFeedController.showError(message, {
        canRetry: !committed,
        showApiKeyButton: isApiKeyError(message),
      });
    } finally {
      setBusyState(false);
    }
  };

  const handleResetSession = async () => {
    if (isBusy) return;
    bubbleQueue.cancel();
    chatFeedController.clearError();
    composerController.setReplyTarget(null);
    lastFailedSubmit = null;

    setBusyState(true);
    try {
      const nextSession = await resetChatSession();
      activeSessionId = nextSession.session_id;
      syncExpression("happy");
      chatFeedController.setMessages([
        createWelcomeMessage(nextSession.session_id, nextSession.welcome_message),
      ]);
    } catch (err: unknown) {
      const message = err instanceof Error ? err.message : String(err);
      chatFeedController.showError(message, {
        canRetry: false,
        showApiKeyButton: false,
      });
    } finally {
      setBusyState(false);
    }
  };

  const handleToggleFocus = async (indefinite: boolean) => {
    const nextEnabled = !currentFocusState.enabled;
    const durationMins = nextEnabled && !indefinite ? 25 : null;
    try {
      const nextState = await setFocusMode(nextEnabled, durationMins);
      applyFocusSnapshot(nextState);
    } catch (err: unknown) {
      const message = err instanceof Error ? err.message : String(err);
      chatFeedController.showError(message, {
        canRetry: false,
        showApiKeyButton: false,
      });
    }
  };

  const handleToggleOverlay = async () => {
    try {
      const next = await setOverlayEnabled(!currentOverlayState.enabled);
      applyOverlaySnapshot(next);
    } catch (err: unknown) {
      const message = err instanceof Error ? err.message : String(err);
      chatFeedController.showError(message, {
        canRetry: false,
        showApiKeyButton: false,
      });
    }
  };

  const handleToggleResourceGuard = async (manualOff: boolean) => {
    let targetMode: "auto" | "manual_on" | "manual_off";
    if (manualOff) {
      targetMode = currentGuardState.mode === "manual_off" ? "auto" : "manual_off";
    } else if (currentGuardState.mode === "manual_off" || currentGuardState.active) {
      targetMode = "auto";
    } else {
      targetMode = "manual_on";
    }
    try {
      const next = await setResourceGuardMode(targetMode);
      applyResourceGuardSnapshot(next);
    } catch (err: unknown) {
      const message = err instanceof Error ? err.message : String(err);
      chatFeedController.showError(message, {
        canRetry: false,
        showApiKeyButton: false,
      });
    }
  };

  const handleToggleDynamicTint = async (enabled: boolean) => {
    dynamicTintEnabled = enabled;
    headerController.setTint(enabled);
    sidebarController.setDynamicTintEnabled(enabled);
    void emitTo("peek", "claudia://ambient-tint", enabled).catch(() => {});
    applyAmbientTheme(root, currentEmotion, enabled);
    try {
      await setDynamicTint(enabled);
    } catch {
      // Keep UI responsive even if saving config fails.
    }
  };

  const openProviderModal = () => {
    void getProviderSettings()
      .then((settings) => {
        currentProviderSettings = settings;
        providerModalController.open(settings);
      })
      .catch(() => {
        if (currentProviderSettings) {
          providerModalController.open(currentProviderSettings);
        }
      });
  };

  sidebarController = createSidebar({
    onClose: toggleMobileSidebar,
    onOpenMemory: () => memoryModalController.open(),
    onOpenSettings: () => {
      if (!headerController.settings.open) headerController.settings.showModal();
    },
    onOpenSearch: () => {
      closeMobileSidebar();
      searchModalController.open();
    },
    onContextChanged: enabled => headerController.setContext(enabled),
    onRefreshContext: () => {
      void refreshContextPreview(true);
    },
    onToggleContext: async (enabled) => {
      try {
        await setContextEnabled(enabled);
        if (enabled) void refreshContextPreview(true);
      } catch (err) {
        sidebarController.setContextEnabled(!enabled);
        chatFeedController.showError(String(err), { canRetry: false, showApiKeyButton: false });
      }
    },
    onOpenProvider: openProviderModal,
    onToggleDynamicTint: (enabled) => {
      void handleToggleDynamicTint(enabled);
    },
  });

  headerController = createHeader({
    onToggleContext: () => sidebarController.toggleContext(),
    onOpenProvider: openProviderModal,
    onToggleTint: () => void handleToggleDynamicTint(!dynamicTintEnabled),
    onToggleSidebar: toggleMobileSidebar,
    onOpenSearch: () => {
      searchModalController.open();
    },
    onOpenMemory: () => {
      memoryModalController.open();
    },
    onToggleSound: () => {
      const muted = sfx.toggleMuted();
      headerController.setSoundMuted(muted);
    },
    onToggleOverlay: () => {
      void handleToggleOverlay();
    },
    onToggleResourceGuard: (manualOff) => {
      void handleToggleResourceGuard(manualOff);
    },
    onToggleFocus: (indefinite) => {
      void handleToggleFocus(indefinite);
    },
    onResetSession: () => {
      void handleResetSession();
    },
    onOpenApiKey: () => {
      void getApiKeyStatus()
        .then((status) => {
          currentKeyStatus = status;
          headerController.setApiKeyConfigured(status.has_api_key);
          apiKeyModalController.open(status);
        })
        .catch(() => {
          apiKeyModalController.open(currentKeyStatus);
        });
    },
    onHide: () => {
      void hideWindow();
    },
  });

  chatFeedController = createChatFeed({
    onReplySelect: (target) => composerController.setReplyTarget(target),
    onRetry: () => {
      if (lastFailedSubmit && !isBusy) {
        void handleSend(lastFailedSubmit);
      }
    },
    onOpenApiKey: () => {
      apiKeyModalController.open(currentKeyStatus);
    },
    onResumeRead: async (id, alwaysAllow) => {
      if (isBusy) throw new Error("Finish the current chat request first.");
      const streamId = `read-${Date.now()}-${Math.random().toString(36).slice(2, 7)}`;
      activeStreamId = streamId;
      cancelledStreamId = null;
      setBusyState(true);
      try {
        const result = await resumeReadTurn(id, alwaysAllow, streamId);
        if (result.investigation) chatFeedController.appendInvestigation(result.investigation);
        if (result.failed_summary) {
          chatFeedController.appendFailedSummary(result.failed_summary);
        }
        for (const message of result.messages) {
          if (message.session_id !== activeSessionId) continue;
          chatFeedController.appendMessage(message);
          if (message.emotion) syncExpression(message.emotion);
        }
      } catch (error: unknown) {
        if (cancelledStreamId !== streamId) throw error;
      } finally {
        activeStreamId = null;
        cancelledStreamId = null;
        chatFeedController.hideTyping();
        setBusyState(false);
      }
    },
    onConfirmAction: confirmLocalAction,
    onRejectAction: (actionId) => rejectLocalAction(actionId),
  });

  composerController = createComposer({
    onProfile: () => {
      if (window.innerWidth >= 900) root.classList.remove("is-sidebar-collapsed");
      else toggleMobileSidebar();
    },
    onSend: (payload) => {
      void handleSend(payload);
    },
    onCancel: () => {
      handleCancelGeneration();
    },
    onAttachClipboard: async () => {
      chatFeedController.clearError();
      try {
        return await readClipboardText();
      } catch (err: unknown) {
        const message = err instanceof Error ? err.message : String(err);
        chatFeedController.showError(message, {
          canRetry: false,
          showApiKeyButton: false,
        });
        return null;
      }
    },
    onCaptureScreenshot: async (mode) => {
      chatFeedController.clearError();
      try {
        return await captureScreenshot(mode);
      } catch (err: unknown) {
        const message = err instanceof Error ? err.message : String(err);
        chatFeedController.showError(message, {
          canRetry: false,
          showApiKeyButton: false,
        });
        return null;
      }
    },
  });

  apiKeyModalController = createApiKeyModal({
    onSave: (key) => setApiKey(key),
    onClear: () => clearApiKey(),
    onStatusUpdated: (status) => {
      currentKeyStatus = status;
      providerModalController.updateGeminiKeyStatus(status);
      headerController.setApiKeyConfigured(status.has_api_key);
      if (status.has_api_key) {
        chatFeedController.clearError();
      }
    },
  });

  providerModalController = createProviderModal({
    onSave: (payload) => updateProviderSettings(payload),
    onListOllamaModels: () => listLocalOllamaModels(),
    onOpenGeminiKey: () => apiKeyModalController.open(currentKeyStatus),
    onUpdated: (settings) => {
      currentProviderSettings = settings;
      currentKeyStatus = settings.gemini_key_status;
      headerController.setApiKeyConfigured(
        settings.active_provider === "openai_compat" || settings.gemini_key_status.has_api_key,
      );
      headerController.setModel(settings.active_model_display);
      composerController.setTeachingProvider(settings.active_provider, settings.active_provider === "gemini" ? settings.gemini_model : settings.openai_model);
      sidebarController.setModelName(settings.active_model_display);
      chatFeedController.clearError();
    },
  });

  memoryModalController = createMemoryModal({
    onList: () => listMemories(),
    onAdd: (category, content, importance) => addMemory(category, content, importance),
    onUpdate: (id, category, content, importance) =>
      updateMemory(id, category, content, importance),
    onDelete: (id) => deleteMemory(id),
    onDeduplicate: () => deduplicateMemories(),
    onGetSummary: () => getSessionSummary(),
    onClearSummary: () => clearSessionSummary(),
    onSummarizeNow: () => summarizeSessionNow(),
    onExtractNow: () => extractMemoriesNow(),
  });

  searchModalController = createSearchModal({
    onSearch: (query) => searchMessages(query, 25),
    onSelectHit: async (hit) => {
      if (!chatFeedController.focusMessage(hit.id)) {
        const loaded = await loadChatHistoryIncluding(hit.id, 50);
        activeSessionId = loaded.session_id;
        chatFeedController.setMessages(loaded.messages);
        requestAnimationFrame(() => {
          chatFeedController.focusMessage(hit.id);
        });
      }
    },
  });

  const chatColumn = document.createElement("div");
  chatColumn.className = "chat-column";
  chatColumn.append(
    headerController.element,
    chatFeedController.element,
    createDownloadPanel(() => composerController.focus()),
    composerController.element,
  );

  root.append(
    sidebarController.element,
    sidebarBackdrop,
    chatColumn,
    headerController.settings,
    providerModalController.element,
    apiKeyModalController.element,
    memoryModalController.element,
    searchModalController.element,
  );

  // Modal dialogs handle their own focus. Keep the mobile drawer isolated too.
  let drawerWasOpen = false;
  const syncLayers = () => {
    const mobile = window.innerWidth < 900;
    const drawer = mobile && root.classList.contains("is-sidebar-open");
    chatColumn.inert = drawer;
    sidebarController.element.inert = mobile ? !drawer : root.classList.contains("is-sidebar-collapsed");
    if (!root.querySelector(".modal-backdrop[open]")) {
      if (drawer && !sidebarController.element.contains(document.activeElement)) {
        sidebarController.element.querySelector<HTMLElement>("button:not([disabled])")?.focus();
      } else if (drawerWasOpen && !drawer) {
        composerController.focus();
      }
    }
    drawerWasOpen = drawer;
  };
  const observer = new MutationObserver(syncLayers);
  observer.observe(root, { attributeFilter: ["class"] });
  window.addEventListener("resize", syncLayers);
  syncLayers();

  void listen<FocusSnapshot>("claudia://focus-changed", (event) => {
    applyFocusSnapshot(event.payload);
  });

  void listen<ResourceGuardSnapshot>("claudia://resource-guard-changed", (event) => {
    applyResourceGuardSnapshot(event.payload);
  });

  void listen<OverlayStateSnapshot>("claudia://overlay-changed", (event) => {
    applyOverlaySnapshot(event.payload);
  });

  void listen<EmotionChangedEvent>("claudia://emotion-changed", (event) => {
    syncExpression(event.payload.emotion);
  });

  void listen<SendMessagePayload>("claudia://chat-synced", (event) => {
    const payload = event.payload;
    if (activeSessionId && payload.session_id !== activeSessionId) {
      return;
    }
    chatFeedController.appendMessage(payload.user_message);
    for (const msg of payload.assistant_messages) {
      chatFeedController.appendMessage(msg);
    }
    syncExpression(payload.emotion);
    if (payload.failed_summary) {
      chatFeedController.appendFailedSummary(payload.failed_summary);
    }
    if (payload.auto_executed_action) {
      chatFeedController.appendAutoActionNotice(payload.auto_executed_action);
    } else if (payload.pending_action) {
      chatFeedController.appendActionCard(payload.pending_action);
    }
    if (payload.ambient_preview) {
      sidebarController.updateContextPreview(payload.ambient_preview);
    }
  });

  void listen<ProactiveMessageEvent>("claudia://proactive-message", (event) => {
    const payload = event.payload;
    if (activeSessionId && payload.session_id !== activeSessionId) {
      return;
    }
    if (!isBusy) {
      void bubbleQueue.play(payload.messages, payload.emotion);
    } else {
      for (let idx = 0; idx < payload.messages.length; idx += 1) {
        chatFeedController.appendMessage(payload.messages[idx]);
        sfx.playBubbleChime(idx, payload.emotion);
      }
      syncExpression(payload.emotion);
    }
  });

  void listen<StreamBubbleEvent>("claudia://stream-bubble", (event) => {
    const payload = event.payload;
    if (!activeStreamId || payload.stream_id !== activeStreamId) {
      return;
    }

    chatFeedController.hideTyping();
    syncExpression(payload.emotion);
    const streamMsg: MessageRecord = {
      id: "",
      session_id: activeSessionId ?? "",
      role: "assistant",
      character_id: "claudia",
      content: payload.content,
      emotion: payload.emotion,
      sticker: null,
      reply_to_id: null,
      reply_to_preview: null,
      has_image: false,
      attachment_note: null,
      created_at: Date.now(),
    };
    const el = chatFeedController.appendMessage(streamMsg);
    streamedEls.push(el);
    sfx.playBubbleChime(payload.index, payload.emotion);
    chatFeedController.showTyping();
  });

  void listen<ToolStatusEvent>("claudia://tool-status", (event) => {
    const payload = event.payload;
    if (!activeStreamId || payload.stream_id !== activeStreamId) {
      return;
    }

    if (streamedEls.length > 0) {
      for (const el of streamedEls) {
        chatFeedController.removeElement(el);
      }
      streamedEls = [];
    }
    bubbleQueue.cancel();
    chatFeedController.showTyping(payload.label);
  });

  headerController.setSoundMuted(sfx.isMuted());

  try {
    const boot = await bootstrapAppState(50);
    const {
      config,
      config_path: configPath,
      api_key_status: keyStatus,
      provider_settings: providerSettings,
      focus_state: focusSnapshot,
      resource_guard_state: guardSnapshot,
      overlay_state: overlaySnapshot,
      chat_history: history,
    } = boot;

    activeSessionId = history.session_id;
    currentProviderSettings = providerSettings;
    if (Number.isFinite(config.appearance.opacity)) {
      // Map [0.25..1.0] into [0.79..1.00] so default 0.50 resolves to 0.86 frosted glass.
      const opacity = Math.min(1, Math.max(0.25, config.appearance.opacity));
      root.style.setProperty("--surface-opacity", String(0.72 + 0.28 * opacity));
    }
    dynamicTintEnabled = config.appearance.dynamic_tint ?? true;
    headerController.setTint(dynamicTintEnabled);
    headerController.setModel(providerSettings.active_model_display);
    composerController.setTeachingProvider(providerSettings.active_provider, providerSettings.active_provider === "gemini" ? providerSettings.gemini_model : providerSettings.openai_model);
    sidebarController.setDynamicTintEnabled(dynamicTintEnabled);
    applyFocusSnapshot(focusSnapshot);
    applyResourceGuardSnapshot(guardSnapshot);
    applyOverlaySnapshot(overlaySnapshot);

    sidebarController.setModelName(providerSettings.active_model_display, `Config: ${configPath}`);
    sidebarController.setContextEnabled(config.context.enabled);
    if (config.context.enabled) {
      void refreshContextPreview(false);
    }

    currentKeyStatus = keyStatus;
    const keyReady =
      providerSettings.active_provider === "openai_compat" || keyStatus.has_api_key;
    headerController.setApiKeyConfigured(keyReady);

    if (history.messages.length === 0) {
      chatFeedController.setMessages([
        createWelcomeMessage(history.session_id, history.welcome_message),
      ]);
      syncExpression("happy");
    } else {
      chatFeedController.setMessages(history.messages);
      const lastAssistant = [...history.messages]
        .reverse()
        .find((m) => m.role === "assistant" && m.emotion);
      syncExpression(lastAssistant?.emotion ?? "neutral");
    }

    if (!keyReady) {
      apiKeyModalController.open(keyStatus);
    } else {
      composerController.focus();
    }
  } catch (err: unknown) {
    const message = err instanceof Error ? err.message : String(err);
    chatFeedController.showError(`Failed to load initial session: ${message}`, {
      canRetry: false,
      showApiKeyButton: true,
    });
  }
}

window.addEventListener("DOMContentLoaded", () => {
  void bootstrap();
});
