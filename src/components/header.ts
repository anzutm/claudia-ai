import type { FocusSnapshot } from "../lib/ipc";

export interface HeaderActions {
  onToggleSidebar: () => void;
  onToggleFocus: (indefinite: boolean) => void;
  onResetSession: () => void;
  onOpenApiKey: () => void;
  onHide: () => void;
}

export interface HeaderController {
  element: HTMLElement;
  setApiKeyConfigured: (configured: boolean) => void;
  setFocusState: (state: FocusSnapshot) => void;
  setBusy: (busy: boolean) => void;
}

function createActionButton(
  title: string,
  ariaLabel: string,
  svgMarkup: string,
  onClick: (event: MouseEvent) => void,
  extraClass?: string,
): HTMLButtonElement {
  const btn = document.createElement("button");
  btn.type = "button";
  btn.className = extraClass ? `icon-btn ${extraClass}` : "icon-btn";
  btn.title = title;
  btn.setAttribute("aria-label", ariaLabel);
  btn.innerHTML = svgMarkup;

  btn.addEventListener("mousedown", (event) => {
    event.stopPropagation();
  });

  btn.addEventListener("click", (event) => {
    onClick(event);
  });

  return btn;
}

export function createHeader(actionsConfig: HeaderActions): HeaderController {
  const header = document.createElement("header");
  header.className = "chat-header";
  header.setAttribute("data-tauri-drag-region", "");

  const left = document.createElement("div");
  left.className = "chat-header-left";
  left.setAttribute("data-tauri-drag-region", "");

  const sidebarToggleBtn = createActionButton(
    "Buka atau tutup sidebar",
    "Toggle sidebar",
    `<svg width="18" height="18" viewBox="0 0 18 18" fill="none" aria-hidden="true">
      <path d="M3 5h12M3 9h12M3 13h12" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"/>
    </svg>`,
    () => actionsConfig.onToggleSidebar(),
    "sidebar-toggle-btn",
  );

  const title = document.createElement("h2");
  title.className = "chat-header-title";
  title.textContent = "Obrolan";
  title.setAttribute("data-tauri-drag-region", "");

  left.append(sidebarToggleBtn, title);

  const actions = document.createElement("div");
  actions.className = "chat-header-actions";

  const focusBtn = createActionButton(
    "Mode Fokus: nonaktif (Klik: 25 menit · Shift+Klik: tanpa batas)",
    "Toggle Mode Fokus",
    `<svg width="17" height="17" viewBox="0 0 16 16" fill="none" aria-hidden="true">
      <path d="M12.5 9.8A4.8 4.8 0 0 1 6.2 3.5a4.8 4.8 0 1 0 6.3 6.3Z" stroke="currentColor" stroke-width="1.45" stroke-linejoin="round"/>
    </svg>`,
    (event) => actionsConfig.onToggleFocus(event.shiftKey),
  );
  focusBtn.setAttribute("aria-pressed", "false");

  const focusBadge = document.createElement("span");
  focusBadge.className = "focus-timer-badge is-hidden";
  focusBadge.setAttribute("aria-hidden", "true");
  focusBtn.append(focusBadge);

  const resetBtn = createActionButton(
    "Muat ulang sesi obrolan",
    "Muat ulang sesi obrolan",
    `<svg width="17" height="17" viewBox="0 0 16 16" fill="none" aria-hidden="true">
      <path d="M13 8a5 5 0 1 1-1.46-3.54M13 3.5v2.75h-2.75" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/>
    </svg>`,
    () => actionsConfig.onResetSession(),
  );

  const keyBtn = createActionButton(
    "Pengaturan Gemini API Key",
    "Pengaturan Gemini API Key",
    `<svg width="17" height="17" viewBox="0 0 16 16" fill="none" aria-hidden="true">
      <circle cx="5.5" cy="9.5" r="2.75" stroke="currentColor" stroke-width="1.5"/>
      <path d="M7.6 7.4L12.75 2.25M10.75 4.25l1.5 1.5" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/>
    </svg>`,
    () => actionsConfig.onOpenApiKey(),
  );

  const keyDot = document.createElement("span");
  keyDot.className = "key-warning-dot is-hidden";
  keyDot.setAttribute("aria-hidden", "true");
  keyBtn.append(keyDot);

  const hideBtn = createActionButton(
    "Minimize ke tray",
    "Minimize ke tray",
    `<svg width="17" height="17" viewBox="0 0 16 16" fill="none" aria-hidden="true">
      <path d="M3.5 8.5H12.5" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"/>
    </svg>`,
    () => actionsConfig.onHide(),
  );

  actions.append(focusBtn, resetBtn, keyBtn, hideBtn);
  header.append(left, actions);

  return {
    element: header,
    setApiKeyConfigured(configured: boolean) {
      keyDot.classList.toggle("is-hidden", configured);
    },
    setFocusState(state: FocusSnapshot) {
      focusBtn.classList.toggle("is-focus-active", state.enabled);
      focusBtn.setAttribute("aria-pressed", String(state.enabled));

      if (!state.enabled) {
        focusBadge.classList.add("is-hidden");
        focusBadge.textContent = "";
        focusBtn.title = "Mode Fokus: nonaktif (Klik: 25 menit · Shift+Klik: tanpa batas)";
        return;
      }

      if (state.remaining_secs !== null && state.remaining_secs > 0) {
        const mins = Math.max(1, Math.ceil(state.remaining_secs / 60));
        focusBadge.textContent = `${mins}m`;
        focusBadge.classList.remove("is-hidden");
        focusBtn.title = `Mode Fokus aktif (sisa ~${mins} menit) — klik untuk matikan`;
      } else {
        focusBadge.classList.add("is-hidden");
        focusBadge.textContent = "";
        focusBtn.title = "Mode Fokus aktif — klik untuk matikan";
      }
    },
    setBusy(busy: boolean) {
      resetBtn.disabled = busy;
    },
  };
}
