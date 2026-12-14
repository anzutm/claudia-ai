import type { LocalOllamaModel, ProviderSettingsPayload, UpdateProviderRequest } from "../lib/ipc";

const GEMINI_PRESETS = [
  "gemini-3.5-flash-lite",
  "gemini-3.8-flash",
  "gemini-4-hydrogen",
];

function isLocalOllamaUrl(rawUrl: string): boolean {
  const trimmed = rawUrl.trim().toLowerCase();
  const rest = trimmed.startsWith("http://")
    ? trimmed.slice("http://".length)
    : trimmed.startsWith("https://")
      ? trimmed.slice("https://".length)
      : null;
  if (!rest) return false;
  const authority = rest.split(/[/?#]/, 1)[0] ?? "";
  const hostPort = authority.includes("@") ? authority.split("@").pop() ?? "" : authority;
  return hostPort === "localhost:11434" || hostPort === "127.0.0.1:11434";
}

function formatModelSize(sizeBytes: number | null): string {
  if (!sizeBytes || sizeBytes <= 0) return "";
  const gib = sizeBytes / (1024 * 1024 * 1024);
  if (gib >= 1) {
    return ` (${gib.toFixed(1)} GB)`;
  }
  const mib = sizeBytes / (1024 * 1024);
  return ` (${Math.round(mib)} MB)`;
}

export interface ProviderModalActions {
  onSave: (payload: UpdateProviderRequest) => Promise<ProviderSettingsPayload>;
  onListOllamaModels: () => Promise<LocalOllamaModel[]>;
  onOpenGeminiKey: () => void;
  onUpdated: (settings: ProviderSettingsPayload) => void;
}

export interface ProviderModalController {
  element: HTMLElement;
  open: (settings: ProviderSettingsPayload) => void;
  close: () => void;
}

export function createProviderModal(actions: ProviderModalActions): ProviderModalController {
  const backdrop = document.createElement("div");
  backdrop.className = "modal-backdrop is-hidden";

  const dialog = document.createElement("section");
  dialog.className = "modal-card modal-card-wide";
  dialog.setAttribute("role", "dialog");
  dialog.setAttribute("aria-modal", "true");
  dialog.setAttribute("aria-label", "Provider dan Model AI");

  const head = document.createElement("div");
  head.className = "modal-head";

  const title = document.createElement("h2");
  title.className = "modal-title";
  title.textContent = "Provider & Model AI";

  const closeBtn = document.createElement("button");
  closeBtn.type = "button";
  closeBtn.className = "icon-btn";
  closeBtn.textContent = "×";
  closeBtn.title = "Tutup";
  closeBtn.setAttribute("aria-label", "Tutup modal provider");

  head.append(title, closeBtn);

  const tabs = document.createElement("div");
  tabs.className = "provider-tabs";

  const geminiTabBtn = document.createElement("button");
  geminiTabBtn.type = "button";
  geminiTabBtn.className = "provider-tab is-active";
  geminiTabBtn.textContent = "Gemini API";

  const openaiTabBtn = document.createElement("button");
  openaiTabBtn.type = "button";
  openaiTabBtn.className = "provider-tab";
  openaiTabBtn.textContent = "OpenAI-Compat / Ollama";

  tabs.append(geminiTabBtn, openaiTabBtn);

  // Gemini Panel
  const geminiPanel = document.createElement("div");
  geminiPanel.className = "provider-panel";

  const presetLabel = document.createElement("span");
  presetLabel.className = "modal-helper";
  presetLabel.textContent = "Preset cepat Gemini:";

  const presetRow = document.createElement("div");
  presetRow.className = "preset-chips";

  const geminiModelInput = document.createElement("input");
  geminiModelInput.type = "text";
  geminiModelInput.className = "modal-input";
  geminiModelInput.placeholder = "Nama model Gemini (mis. gemini-3.5-flash-lite)";

  const presetButtons: HTMLButtonElement[] = [];
  for (const preset of GEMINI_PRESETS) {
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = "preset-chip";
    btn.textContent = preset;
    btn.addEventListener("click", () => {
      geminiModelInput.value = preset;
      syncPresetHighlight();
    });
    presetButtons.push(btn);
    presetRow.append(btn);
  }

  const syncPresetHighlight = () => {
    const val = geminiModelInput.value.trim();
    for (const btn of presetButtons) {
      btn.classList.toggle("is-selected", btn.textContent === val);
    }
  };

  geminiModelInput.addEventListener("input", syncPresetHighlight);

  const geminiKeyRow = document.createElement("div");
  geminiKeyRow.className = "provider-key-row";

  const geminiKeyStatus = document.createElement("span");
  geminiKeyStatus.className = "modal-helper";

  const openGeminiKeyBtn = document.createElement("button");
  openGeminiKeyBtn.type = "button";
  openGeminiKeyBtn.className = "pill-btn pill-btn-mood";
  openGeminiKeyBtn.textContent = "Atur Gemini Key";

  geminiKeyRow.append(geminiKeyStatus, openGeminiKeyBtn);
  geminiPanel.append(presetLabel, presetRow, geminiModelInput, geminiKeyRow);

  // OpenAI-Compat / Ollama Panel
  const openaiPanel = document.createElement("div");
  openaiPanel.className = "provider-panel is-hidden";

  const baseUrlLabel = document.createElement("span");
  baseUrlLabel.className = "modal-helper";
  baseUrlLabel.textContent = "Base URL (Ollama default: http://localhost:11434/v1):";

  const baseUrlInput = document.createElement("input");
  baseUrlInput.type = "url";
  baseUrlInput.className = "modal-input";
  baseUrlInput.placeholder = "http://localhost:11434/v1";

  const openaiModelLabel = document.createElement("span");
  openaiModelLabel.className = "modal-helper";
  openaiModelLabel.textContent = "Model Ollama terpasang di laptop:";

  const ollamaPickerRow = document.createElement("div");
  ollamaPickerRow.className = "ollama-picker-row";

  const ollamaModelSelect = document.createElement("select");
  ollamaModelSelect.className = "modal-input modal-select";
  ollamaModelSelect.setAttribute("aria-label", "Pilih model Ollama terpasang");

  const refreshOllamaBtn = document.createElement("button");
  refreshOllamaBtn.type = "button";
  refreshOllamaBtn.className = "icon-btn ollama-refresh-btn";
  refreshOllamaBtn.textContent = "↻";
  refreshOllamaBtn.title = "Muat ulang daftar model Ollama";
  refreshOllamaBtn.setAttribute("aria-label", "Muat ulang daftar model Ollama");

  ollamaPickerRow.append(ollamaModelSelect, refreshOllamaBtn);

  const ollamaPickerStatus = document.createElement("span");
  ollamaPickerStatus.className = "modal-helper";

  const openaiModelInput = document.createElement("input");
  openaiModelInput.type = "text";
  openaiModelInput.className = "modal-input is-hidden";
  openaiModelInput.placeholder = "Nama model OpenAI-compatible (mis. gpt-4o-mini)";

  const openaiKeyLabel = document.createElement("span");
  openaiKeyLabel.className = "modal-helper";
  openaiKeyLabel.textContent = "API Key Opsional (kosongkan untuk Ollama lokal):";

  const openaiKeyInput = document.createElement("input");
  openaiKeyInput.type = "password";
  openaiKeyInput.className = "modal-input";
  openaiKeyInput.placeholder = "Opsional: sk-...";
  openaiKeyInput.autocomplete = "off";

  const openaiKeyRow = document.createElement("div");
  openaiKeyRow.className = "provider-key-row";

  const openaiKeyStatus = document.createElement("span");
  openaiKeyStatus.className = "modal-helper";

  const clearOpenaiKeyBtn = document.createElement("button");
  clearOpenaiKeyBtn.type = "button";
  clearOpenaiKeyBtn.className = "pill-btn pill-btn-danger";
  clearOpenaiKeyBtn.textContent = "Hapus Key";

  openaiKeyRow.append(openaiKeyStatus, clearOpenaiKeyBtn);
  openaiPanel.append(
    baseUrlLabel,
    baseUrlInput,
    openaiModelLabel,
    ollamaPickerRow,
    ollamaPickerStatus,
    openaiModelInput,
    openaiKeyLabel,
    openaiKeyInput,
    openaiKeyRow,
  );

  const feedback = document.createElement("p");
  feedback.className = "modal-feedback is-hidden";

  const footer = document.createElement("div");
  footer.className = "modal-actions";

  const saveBtn = document.createElement("button");
  saveBtn.type = "button";
  saveBtn.className = "pill-btn pill-btn-accent";
  saveBtn.textContent = "Simpan & Terapkan";

  footer.append(saveBtn);
  dialog.append(head, tabs, geminiPanel, openaiPanel, feedback, footer);
  backdrop.append(dialog);

  let selectedProvider: "gemini" | "openai_compat" = "gemini";
  let clearOpenaiKey = false;
  let installedOllamaModels: LocalOllamaModel[] = [];

  const renderOllamaModelOptions = (preferredModel?: string) => {
    const previousSelection = preferredModel?.trim() || ollamaModelSelect.value.trim();
    ollamaModelSelect.innerHTML = "";

    if (installedOllamaModels.length === 0) {
      const emptyOpt = document.createElement("option");
      emptyOpt.value = "";
      emptyOpt.textContent = "Belum ada model Ollama terpasang";
      ollamaModelSelect.append(emptyOpt);
      ollamaModelSelect.disabled = true;
      ollamaPickerStatus.textContent =
        "Tidak ada model ditemukan. Jalankan `ollama pull <model>` lalu klik muat ulang.";
      return;
    }

    ollamaModelSelect.disabled = false;
    for (const model of installedOllamaModels) {
      const opt = document.createElement("option");
      opt.value = model.name;
      opt.textContent = `${model.name}${formatModelSize(model.size_bytes)}`;
      ollamaModelSelect.append(opt);
    }

    const matched = installedOllamaModels.some((m) => m.name === previousSelection);
    if (matched) {
      ollamaModelSelect.value = previousSelection;
      ollamaPickerStatus.textContent = `${installedOllamaModels.length} model terdeteksi di laptop.`;
    } else {
      ollamaModelSelect.value = installedOllamaModels[0].name;
      ollamaPickerStatus.textContent = `${installedOllamaModels.length} model terdeteksi (otomatis pilih ${installedOllamaModels[0].name}).`;
    }
  };

  const syncOpenAiModelMode = () => {
    const useLocalPicker = isLocalOllamaUrl(baseUrlInput.value);
    ollamaPickerRow.classList.toggle("is-hidden", !useLocalPicker);
    ollamaPickerStatus.classList.toggle("is-hidden", !useLocalPicker);
    openaiModelInput.classList.toggle("is-hidden", useLocalPicker);
    openaiModelLabel.textContent = useLocalPicker
      ? "Model Ollama terpasang di laptop:"
      : "Nama Model (Remote / Custom):";
  };

  const loadLocalOllamaModels = async (preferredModel?: string) => {
    refreshOllamaBtn.disabled = true;
    ollamaPickerStatus.textContent = "Memindai model Ollama lokal…";
    try {
      installedOllamaModels = await actions.onListOllamaModels();
      renderOllamaModelOptions(preferredModel);
    } catch (err: unknown) {
      installedOllamaModels = [];
      renderOllamaModelOptions(preferredModel);
      const msg = err instanceof Error ? err.message : String(err);
      ollamaPickerStatus.textContent = `Gagal memindai model lokal: ${msg}`;
    } finally {
      refreshOllamaBtn.disabled = false;
    }
  };

  const setFeedback = (text: string | null, isError = false) => {
    if (!text) {
      feedback.classList.add("is-hidden");
      feedback.textContent = "";
      return;
    }
    feedback.textContent = text;
    feedback.classList.toggle("is-error", isError);
    feedback.classList.remove("is-hidden");
  };

  const selectTab = (provider: "gemini" | "openai_compat") => {
    selectedProvider = provider;
    const isGemini = provider === "gemini";
    geminiTabBtn.classList.toggle("is-active", isGemini);
    openaiTabBtn.classList.toggle("is-active", !isGemini);
    geminiPanel.classList.toggle("is-hidden", !isGemini);
    openaiPanel.classList.toggle("is-hidden", isGemini);
  };

  const close = () => {
    backdrop.classList.add("is-hidden");
    openaiKeyInput.value = "";
    clearOpenaiKey = false;
    setFeedback(null);
  };

  geminiTabBtn.addEventListener("click", () => selectTab("gemini"));
  openaiTabBtn.addEventListener("click", () => selectTab("openai_compat"));
  baseUrlInput.addEventListener("input", syncOpenAiModelMode);
  refreshOllamaBtn.addEventListener("click", () => {
    void loadLocalOllamaModels();
  });
  closeBtn.addEventListener("click", close);
  backdrop.addEventListener("click", (event) => {
    if (event.target === backdrop) {
      close();
    }
  });

  openGeminiKeyBtn.addEventListener("click", () => {
    close();
    actions.onOpenGeminiKey();
  });

  clearOpenaiKeyBtn.addEventListener("click", () => {
    clearOpenaiKey = true;
    openaiKeyInput.value = "";
    openaiKeyStatus.textContent = "Key akan dihapus saat disimpan.";
    clearOpenaiKeyBtn.disabled = true;
  });

  saveBtn.addEventListener("click", () => {
    const useLocalPicker = isLocalOllamaUrl(baseUrlInput.value);
    const chosenOpenAiModel = useLocalPicker
      ? ollamaModelSelect.value.trim()
      : openaiModelInput.value.trim();

    if (selectedProvider === "openai_compat" && useLocalPicker && !chosenOpenAiModel) {
      setFeedback(
        "Belum ada model Ollama terpasang. Jalankan `ollama pull <model>` terlebih dahulu.",
        true,
      );
      return;
    }

    saveBtn.disabled = true;
    setFeedback("Menyimpan konfigurasi…");

    void actions
      .onSave({
        active_provider: selectedProvider,
        gemini_model: geminiModelInput.value.trim(),
        openai_base_url: baseUrlInput.value.trim(),
        openai_model: chosenOpenAiModel,
        openai_api_key: openaiKeyInput.value.trim() || null,
        clear_openai_key: clearOpenaiKey,
      })
      .then((updated) => {
        actions.onUpdated(updated);
        setFeedback(`Aktif: ${updated.active_model_display}`);
        window.setTimeout(close, 300);
      })
      .catch((err: unknown) => {
        const msg = err instanceof Error ? err.message : String(err);
        setFeedback(msg, true);
      })
      .finally(() => {
        saveBtn.disabled = false;
      });
  });

  return {
    element: backdrop,
    open(settings: ProviderSettingsPayload) {
      geminiModelInput.value = settings.gemini_model;
      syncPresetHighlight();
      baseUrlInput.value = settings.openai_base_url;
      openaiModelInput.value = settings.openai_model;
      openaiKeyInput.value = "";
      clearOpenaiKey = false;
      syncOpenAiModelMode();
      void loadLocalOllamaModels(settings.openai_model);

      geminiKeyStatus.textContent = settings.gemini_key_status.has_api_key
        ? `Key Gemini aktif (${settings.gemini_key_status.masked_preview ?? "••••"})`
        : "Key Gemini belum diatur";

      openaiKeyStatus.textContent = settings.openai_key_status.has_api_key
        ? `Key tersimpan (${settings.openai_key_status.masked_preview ?? "••••"})`
        : "Tanpa API key (cocok untuk Ollama lokal)";
      clearOpenaiKeyBtn.disabled =
        !settings.openai_key_status.has_api_key || settings.openai_key_status.source === "env";

      selectTab(settings.active_provider === "openai_compat" ? "openai_compat" : "gemini");
      setFeedback(null);
      backdrop.classList.remove("is-hidden");
    },
    close,
  };
}
