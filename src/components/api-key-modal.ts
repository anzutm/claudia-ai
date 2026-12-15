import type { ApiKeyStatus } from "../lib/ipc";

export interface ApiKeyModalActions {
  onSave: (apiKey: string) => Promise<ApiKeyStatus>;
  onClear: () => Promise<ApiKeyStatus>;
  onStatusUpdated: (status: ApiKeyStatus) => void;
}

export interface ApiKeyModalController {
  element: HTMLElement;
  isOpen: () => boolean;
  open: (status: ApiKeyStatus) => void;
  close: () => void;
  updateStatus: (status: ApiKeyStatus) => void;
}

function formatStatusLabel(status: ApiKeyStatus): string {
  if (!status.has_api_key) {
    return "Status: No Gemini API key configured";
  }
  if (status.source === "env") {
    return `Status: Active via env CLAUDIA_GEMINI_API_KEY (${status.masked_preview ?? "••••"})`;
  }
  return `Status: Saved in secrets.toml (${status.masked_preview ?? "••••"})`;
}

export function createApiKeyModal(actions: ApiKeyModalActions): ApiKeyModalController {
  const backdrop = document.createElement("div");
  backdrop.className = "modal-backdrop is-hidden";

  const dialog = document.createElement("section");
  dialog.className = "modal-card";
  dialog.setAttribute("role", "dialog");
  dialog.setAttribute("aria-modal", "true");
  dialog.setAttribute("aria-label", "Gemini API Key");

  const head = document.createElement("div");
  head.className = "modal-head";

  const title = document.createElement("h2");
  title.className = "modal-title";
  title.textContent = "Gemini API Key";

  const closeIconBtn = document.createElement("button");
  closeIconBtn.type = "button";
  closeIconBtn.className = "icon-btn";
  closeIconBtn.textContent = "×";
  closeIconBtn.title = "Close";
  closeIconBtn.setAttribute("aria-label", "Close modal");

  head.append(title, closeIconBtn);

  const statusLine = document.createElement("p");
  statusLine.className = "modal-status";

  const helperText = document.createElement("p");
  helperText.className = "modal-helper";
  helperText.textContent =
    "Stored locally in ~/.config/claudia/secrets.toml (0600 mode), separate from the repository.";

  const form = document.createElement("form");
  form.className = "modal-form";

  const input = document.createElement("input");
  input.type = "password";
  input.className = "modal-input";
  input.placeholder = "Paste Gemini API key (AIza...)";
  input.setAttribute("aria-label", "Gemini API key");
  input.autocomplete = "off";
  input.spellcheck = false;

  const feedback = document.createElement("p");
  feedback.className = "modal-feedback is-hidden";

  const btnRow = document.createElement("div");
  btnRow.className = "modal-actions";

  const clearBtn = document.createElement("button");
  clearBtn.type = "button";
  clearBtn.className = "pill-btn pill-btn-danger";
  clearBtn.textContent = "Clear";

  const saveBtn = document.createElement("button");
  saveBtn.type = "submit";
  saveBtn.className = "pill-btn pill-btn-accent";
  saveBtn.textContent = "Save";

  btnRow.append(clearBtn, saveBtn);
  form.append(input, feedback, btnRow);
  dialog.append(head, statusLine, helperText, form);
  backdrop.append(dialog);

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

  const applyStatus = (status: ApiKeyStatus) => {
    statusLine.textContent = formatStatusLabel(status);
    clearBtn.disabled = !status.has_api_key || status.source === "env";
  };

  const close = () => {
    backdrop.classList.add("is-hidden");
    input.value = "";
    setFeedback(null);
  };

  closeIconBtn.addEventListener("click", close);
  backdrop.addEventListener("click", (event) => {
    if (event.target === backdrop) {
      close();
    }
  });

  form.addEventListener("submit", (event) => {
    event.preventDefault();
    const raw = input.value.trim();
    if (!raw) {
      setFeedback("Please enter an API key first.", true);
      return;
    }

    saveBtn.disabled = true;
    clearBtn.disabled = true;
    setFeedback("Saving API key…");

    void actions
      .onSave(raw)
      .then((newStatus) => {
        applyStatus(newStatus);
        actions.onStatusUpdated(newStatus);
        input.value = "";
        setFeedback("API key saved securely.");
        window.setTimeout(close, 350);
      })
      .catch((err: unknown) => {
        const message = err instanceof Error ? err.message : String(err);
        setFeedback(message, true);
      })
      .finally(() => {
        saveBtn.disabled = false;
      });
  });

  clearBtn.addEventListener("click", () => {
    saveBtn.disabled = true;
    clearBtn.disabled = true;
    setFeedback("Clearing API key…");

    void actions
      .onClear()
      .then((newStatus) => {
        applyStatus(newStatus);
        actions.onStatusUpdated(newStatus);
        setFeedback(
          newStatus.source === "env"
            ? "Key file cleared, but env CLAUDIA_GEMINI_API_KEY is still active."
            : "API key cleared.",
        );
      })
      .catch((err: unknown) => {
        const message = err instanceof Error ? err.message : String(err);
        setFeedback(message, true);
      })
      .finally(() => {
        saveBtn.disabled = false;
      });
  });

  return {
    element: backdrop,
    isOpen: () => !backdrop.classList.contains("is-hidden"),
    open(status: ApiKeyStatus) {
      applyStatus(status);
      setFeedback(null);
      backdrop.classList.remove("is-hidden");
      input.focus();
    },
    close,
    updateStatus: applyStatus,
  };
}
