import { listen } from "@tauri-apps/api/event";
import { createApiKeyModal } from "./components/api-key-modal";
import { createChatFeed } from "./components/chat-feed";
import { createComposer, type ComposerSubmitPayload } from "./components/composer";
import { createHeader } from "./components/header";
import { createMemoryModal } from "./components/memory-modal";
import { createProviderModal } from "./components/provider-modal";
import { createSidebar } from "./components/sidebar";
import { BubbleQueue } from "./lib/bubble-queue";
import {
  addMemory,
  captureScreenshot,
  clearApiKey,
  confirmLocalAction,
  deleteMemory,
  extractMemoriesNow,
  getAmbientContextPreview,
  getApiKeyStatus,
  getConfig,
  getConfigPath,
  getFocusState,
  getProviderSettings,
  hideWindow,
  listLocalOllamaModels,
  listMemories,
  loadChatHistory,
  readClipboardText,
  rejectLocalAction,
  resetChatSession,
  sendMessage,
  setApiKey,
  setFocusMode,
  updateProviderSettings,
  type ApiKeyStatus,
  type FocusSnapshot,
  type MessageRecord,
  type ProactiveMessageEvent,
  type ProviderSettingsPayload,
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
    notes.push(`Clipboard (${payload.clipboard.char_count} kar)`);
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
  let activeSessionId: string | null = null;
  let lastFailedSubmit: ComposerSubmitPayload | null = null;
  let isBusy = false;

  const sidebarBackdrop = document.createElement("div");
  sidebarBackdrop.className = "sidebar-backdrop is-hidden";

  const closeMobileSidebar = () => {
    root.classList.remove("is-sidebar-open");
    sidebarBackdrop.classList.add("is-hidden");
  };

  const toggleMobileSidebar = () => {
    const nextOpen = !root.classList.contains("is-sidebar-open");
    root.classList.toggle("is-sidebar-open", nextOpen);
    sidebarBackdrop.classList.toggle("is-hidden", !nextOpen);
  };

  sidebarBackdrop.addEventListener("click", closeMobileSidebar);
  window.addEventListener("keydown", (event) => {
    if (event.key === "Escape" && root.classList.contains("is-sidebar-open")) {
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

  const bubbleQueue = new BubbleQueue({
    onShowTyping: () => chatFeedController.showTyping(),
    onHideTyping: () => chatFeedController.hideTyping(),
    onAppendMessage: (msg) => chatFeedController.appendMessage(msg),
    onEmotionChange: (emotion) => sidebarController.setExpression(emotion),
  });

  const applyFocusSnapshot = (snapshot: FocusSnapshot) => {
    currentFocusState = snapshot;
    headerController.setFocusState(snapshot);
  };

  const refreshContextPreview = async () => {
    if (!sidebarController.isContextEnabled()) return;
    sidebarController.setContextLoading(true);
    try {
      const preview = await getAmbientContextPreview();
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
  };

  const handleSend = async (payload: ComposerSubmitPayload) => {
    if (isBusy) return;
    chatFeedController.clearError();
    lastFailedSubmit = null;
    setBusyState(true);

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
      });

      activeSessionId = response.session_id;
      chatFeedController.replacePendingMessage(pendingEl, response.user_message, imageDataUrl);
      await bubbleQueue.play(response.assistant_messages, response.emotion);
      if (response.auto_executed_action) {
        chatFeedController.appendAutoActionNotice(response.auto_executed_action);
      } else if (response.pending_action) {
        chatFeedController.appendActionCard(response.pending_action);
      }
      void refreshContextPreview();
    } catch (err: unknown) {
      chatFeedController.hideTyping();
      chatFeedController.removeElement(pendingEl);
      lastFailedSubmit = payload;

      const message = err instanceof Error ? err.message : String(err);
      chatFeedController.showError(message, {
        canRetry: true,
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

    try {
      const nextSession = await resetChatSession();
      activeSessionId = nextSession.session_id;
      sidebarController.setExpression("happy");
      chatFeedController.setMessages([
        createWelcomeMessage(nextSession.session_id, nextSession.welcome_message),
      ]);
    } catch (err: unknown) {
      const message = err instanceof Error ? err.message : String(err);
      chatFeedController.showError(message, {
        canRetry: false,
        showApiKeyButton: false,
      });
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
    onRefreshContext: () => {
      void refreshContextPreview();
    },
    onToggleContext: (enabled) => {
      if (enabled) {
        void refreshContextPreview();
      }
    },
    onOpenProvider: openProviderModal,
    onOpenMemory: () => {
      memoryModalController.open();
    },
  });

  headerController = createHeader({
    onToggleSidebar: toggleMobileSidebar,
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
    onConfirmAction: (actionId, alwaysAllow) => confirmLocalAction(actionId, alwaysAllow),
    onRejectAction: (actionId) => rejectLocalAction(actionId),
  });

  composerController = createComposer({
    onSend: (payload) => {
      void handleSend(payload);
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
      sidebarController.setModelName(settings.active_model_display);
      chatFeedController.clearError();
    },
  });

  memoryModalController = createMemoryModal({
    onList: () => listMemories(),
    onAdd: (category, content, importance) => addMemory(category, content, importance),
    onDelete: (id) => deleteMemory(id),
    onExtractNow: () => extractMemoriesNow(),
  });

  const chatColumn = document.createElement("div");
  chatColumn.className = "chat-column";
  chatColumn.append(
    headerController.element,
    chatFeedController.element,
    composerController.element,
  );

  root.append(
    sidebarController.element,
    sidebarBackdrop,
    chatColumn,
    apiKeyModalController.element,
    providerModalController.element,
    memoryModalController.element,
  );

  void listen<FocusSnapshot>("claudia://focus-changed", (event) => {
    applyFocusSnapshot(event.payload);
  });

  void listen<ProactiveMessageEvent>("claudia://proactive-message", (event) => {
    const payload = event.payload;
    if (activeSessionId && payload.session_id !== activeSessionId) {
      return;
    }
    if (!isBusy) {
      void bubbleQueue.play(payload.messages, payload.emotion);
    } else {
      for (const msg of payload.messages) {
        chatFeedController.appendMessage(msg);
      }
      sidebarController.setExpression(payload.emotion);
    }
  });

  window.setInterval(() => {
    if (currentFocusState.enabled && currentFocusState.until_timestamp !== null) {
      void getFocusState()
        .then((snapshot) => applyFocusSnapshot(snapshot))
        .catch(() => undefined);
    }
  }, 30_000);

  try {
    const [config, configPath, keyStatus, providerSettings, focusSnapshot, history] =
      await Promise.all([
        getConfig(),
        getConfigPath(),
        getApiKeyStatus(),
        getProviderSettings(),
        getFocusState(),
        loadChatHistory(50),
      ]);

    activeSessionId = history.session_id;
    currentProviderSettings = providerSettings;
    applyFocusSnapshot(focusSnapshot);

    sidebarController.setModelName(providerSettings.active_model_display, `Config: ${configPath}`);
    sidebarController.setContextEnabled(config.context.enabled);
    if (config.context.enabled) {
      void refreshContextPreview();
    }

    currentKeyStatus = keyStatus;
    const keyReady =
      providerSettings.active_provider === "openai_compat" || keyStatus.has_api_key;
    headerController.setApiKeyConfigured(keyReady);

    if (history.messages.length === 0) {
      chatFeedController.setMessages([
        createWelcomeMessage(history.session_id, history.welcome_message),
      ]);
      sidebarController.setExpression("happy");
    } else {
      chatFeedController.setMessages(history.messages);
      const lastAssistant = [...history.messages]
        .reverse()
        .find((m) => m.role === "assistant" && m.emotion);
      sidebarController.setExpression(lastAssistant?.emotion ?? "neutral");
    }

    if (!keyReady) {
      apiKeyModalController.open(keyStatus);
    } else {
      composerController.focus();
    }
  } catch (err: unknown) {
    const message = err instanceof Error ? err.message : String(err);
    chatFeedController.showError(`Gagal memuat sesi awal: ${message}`, {
      canRetry: false,
      showApiKeyButton: true,
    });
  }
}

window.addEventListener("DOMContentLoaded", () => {
  void bootstrap();
});
