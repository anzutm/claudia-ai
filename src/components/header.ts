import { bindModalDismissal } from "../lib/modal";
import { bindPopup, icon } from "./ambang";
import type {
  FocusSnapshot,
  OverlayStateSnapshot,
  ResourceGuardSnapshot,
} from "../lib/ipc";

export interface HeaderActions {
  onToggleContext: () => void;
  onOpenProvider: () => void;
  onToggleTint: () => void;
  onToggleSidebar: () => void;
  onOpenSearch: () => void;
  onOpenMemory: () => void;
  onToggleSound: () => void;
  onToggleOverlay: () => void;
  onToggleResourceGuard: (manualOff: boolean) => void;
  onToggleFocus: (indefinite: boolean) => void;
  onResetSession: () => void;
  onOpenApiKey: () => void;
  onHide: () => void;
}

export interface HeaderController {
  element: HTMLElement;
  settings: HTMLDialogElement;
  setContext: (enabled: boolean) => void;
  setTint: (enabled: boolean) => void;
  setModel: (model: string) => void;
  setApiKeyConfigured: (configured: boolean) => void;
  setOverlayState: (state: OverlayStateSnapshot) => void;
  setResourceGuardState: (state: ResourceGuardSnapshot) => void;
  setFocusState: (state: FocusSnapshot) => void;
  setSoundMuted: (muted: boolean) => void;
  setBusy: (busy: boolean) => void;
}

const SOUND_ON_ICON = `<svg width="17" height="17" viewBox="0 0 16 16" fill="none" aria-hidden="true">
  <path d="M3 6.2h2.4L8.8 3.5v9L5.4 9.8H3a.8.8 0 0 1-.8-.8V7a.8.8 0 0 1 .8-.8Z" stroke="currentColor" stroke-width="1.45" stroke-linejoin="round"/>
  <path d="M11 5.6a3.4 3.4 0 0 1 0 4.8M12.9 3.9a5.8 5.8 0 0 1 0 8.2" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/>
</svg>`;

const SOUND_MUTED_ICON = `<svg width="17" height="17" viewBox="0 0 16 16" fill="none" aria-hidden="true">
  <path d="M3 6.2h2.4L8.8 3.5v9L5.4 9.8H3a.8.8 0 0 1-.8-.8V7a.8.8 0 0 1 .8-.8Z" stroke="currentColor" stroke-width="1.45" stroke-linejoin="round"/>
  <path d="M11 6l3 4M14 6l-3 4" stroke="currentColor" stroke-width="1.45" stroke-linecap="round"/>
</svg>`;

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
    "Toggle sidebar",
    "Toggle sidebar",
    icon("sidebar"),
    () => actionsConfig.onToggleSidebar(),
    "sidebar-toggle-btn",
  );

  const title = document.createElement("h2");
  title.className = "chat-header-title";
  title.innerHTML = "Claudia" + icon("stars");
  title.setAttribute("data-tauri-drag-region", "");

  left.append(sidebarToggleBtn, title);

  const actions = document.createElement("div");
  actions.className = "chat-header-actions";

  const searchBtn = createActionButton(
    "Search history (Ctrl+F)",
    "Search chat history",
    `<svg width="17" height="17" viewBox="0 0 16 16" fill="none" aria-hidden="true">
      <circle cx="7" cy="7" r="4.5" stroke="currentColor" stroke-width="1.5"/>
      <path d="M10.4 10.4L13.5 13.5" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/>
    </svg>`,
    () => actionsConfig.onOpenSearch(),
  );

  const memoryBtn = createActionButton(
    "Claudia Memory & Summary",
    "Open Claudia Memory",
    `<svg width="17" height="17" viewBox="0 0 16 16" fill="none" aria-hidden="true">
      <path d="M5.5 3.2A2.3 2.3 0 0 0 3.2 5.5v5A2.3 2.3 0 0 0 5.5 12.8h.5V3.2h-.5ZM10.5 3.2a2.3 2.3 0 0 1 2.3 2.3v5a2.3 2.3 0 0 1-2.3 2.3H10V3.2h.5Z" stroke="currentColor" stroke-width="1.4" stroke-linejoin="round"/>
      <path d="M6 6.2h4M6 9.8h4" stroke="currentColor" stroke-width="1.35" stroke-linecap="round"/>
    </svg>`,
    () => actionsConfig.onOpenMemory(),
  );

  const soundBtn = createActionButton(
    "Notification sound: on (click to mute)",
    "Toggle notification sound",
    SOUND_ON_ICON,
    () => actionsConfig.onToggleSound(),
  );
  soundBtn.setAttribute("aria-pressed", "true");

  const overlayBtn = createActionButton(
    "Peek Mode: On (click to hide floating companion)",
    "Toggle Peek Mode",
    `<svg width="17" height="17" viewBox="0 0 16 16" fill="none" aria-hidden="true">
      <rect x="2" y="3" width="12" height="10" rx="2.2" stroke="currentColor" stroke-width="1.4"/>
      <circle cx="10.5" cy="9.5" r="1.9" fill="currentColor"/>
    </svg>`,
    () => actionsConfig.onToggleOverlay(),
  );
  overlayBtn.setAttribute("aria-pressed", "true");

  const guardBtn = createActionButton(
    "Gaming Mode: Auto (idle) — Click: Force On · Shift+Click: Disable",
    "Toggle Gaming / Resource Guard Mode",
    `<svg width="17" height="17" viewBox="0 0 16 16" fill="none" aria-hidden="true">
      <rect x="2.2" y="4.5" width="11.6" height="7" rx="3.2" stroke="currentColor" stroke-width="1.4"/>
      <path d="M5.4 6.7v2.6M4.1 8h2.6" stroke="currentColor" stroke-width="1.35" stroke-linecap="round"/>
      <circle cx="10.4" cy="7.3" r="0.7" fill="currentColor"/>
      <circle cx="11.8" cy="8.7" r="0.7" fill="currentColor"/>
    </svg>`,
    (event) => actionsConfig.onToggleResourceGuard(event.shiftKey),
  );
  guardBtn.setAttribute("aria-pressed", "false");

  const focusBtn = createActionButton(
    "Focus Mode: off (Click: 25m · Shift+Click: indefinite)",
    "Toggle Focus Mode",
    `<svg width="17" height="17" viewBox="0 0 16 16" fill="none" aria-hidden="true">
      <path d="M12.5 9.8A4.8 4.8 0 0 1 6.2 3.5a4.8 4.8 0 1 0 6.3 6.3Z" stroke="currentColor" stroke-width="1.45" stroke-linejoin="round"/>
    </svg>`,
    (event) => actionsConfig.onToggleFocus(event.shiftKey),
  );
  focusBtn.setAttribute("aria-pressed", "false");

  const focusBadge = document.createElement("span");
  focusBadge.className = "focus-timer-badge is-hidden";
  focusBadge.setAttribute("aria-hidden", "true");
  left.append(focusBadge);

  const resetBtn = createActionButton(
    "Start new chat",
    "New chat",
    `<svg width="17" height="17" viewBox="0 0 16 16" fill="none" aria-hidden="true">
      <path d="M9.2 3.2H4.5A1.5 1.5 0 0 0 3 4.7v6.8a1.5 1.5 0 0 0 1.5 1.5h6.8a1.5 1.5 0 0 0 1.5-1.5V6.8" stroke="currentColor" stroke-width="1.45" stroke-linecap="round"/>
      <path d="M12.5 2.5v3.4M10.8 4.2h3.4" stroke="currentColor" stroke-width="1.45" stroke-linecap="round"/>
    </svg>`,
    () => actionsConfig.onResetSession(),
  );

  const keyBtn = createActionButton(
    "Gemini API Key settings",
    "Gemini API Key settings",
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
    "Minimize to tray",
    "Minimize to tray",
    `<svg width="17" height="17" viewBox="0 0 16 16" fill="none" aria-hidden="true">
      <path d="M3.5 8.5H12.5" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"/>
    </svg>`,
    () => actionsConfig.onHide(),
  );

  const context = createActionButton("Desktop context", "Desktop context", icon("monitor"),
    actionsConfig.onToggleContext, "context-indicator");
  const more = createActionButton("More options", "More options", icon("more"), () => {}, "more-btn");
  const menu = document.createElement("div");
  menu.className = "popup options";
  bindPopup(more, menu);

  const settings = document.createElement("dialog");
  settings.className = "modal-backdrop";
  settings.setAttribute("aria-label", "Settings");
  settings.innerHTML = `<section class="modal-card settings">
    <div class="modal-head"><h2 class="modal-title">Settings</h2>
      <button class="icon-btn" aria-label="Close settings">${icon("close")}</button>
    </div>
  </section>`;
  const card = settings.querySelector("section")!;
  const closeSettings = () => settings.close();
  card.querySelector("button")!.onclick = closeSettings;
  bindModalDismissal(settings, closeSettings);
  const preferences = createActionButton("Settings", "Settings", icon("settings"), () => {
    more.focus();
    if (!settings.open) settings.showModal();
  });
  const provider = createActionButton("Provider and model", "Provider and model", icon("model"),
    actionsConfig.onOpenProvider);
  const tint = createActionButton("Ambient tint", "Ambient tint", icon("stars"), actionsConfig.onToggleTint);
  const contextSetting = createActionButton("Desktop context", "Desktop context", icon("monitor"), actionsConfig.onToggleContext);
  const addRow = (parent: HTMLElement, btn: HTMLButtonElement, label: string) => {
    const row = document.createElement("div");
    row.className = "option-row";
    const text = document.createElement("span");
    text.textContent = label;
    btn.append(text);
    row.append(btn);
    parent.append(row);
    return row;
  };
  addRow(menu, resetBtn, "New chat");
  addRow(menu, memoryBtn, "Memory inspector");
  addRow(menu, preferences, "Settings");
  const model = document.createElement("small");
  addRow(card, provider, "Provider & model");
  provider.append(model);
  addRow(card, keyBtn, "Gemini API key");
  addRow(card, contextSetting, "Desktop context");
  addRow(card, tint, "Ambient tint");
  addRow(card, soundBtn, "Notification sound");
  addRow(card, overlayBtn, "Floating Peek");
  addRow(card, focusBtn, "Focus mode");
  addRow(card, guardBtn, "Gaming mode");
  const hint = document.createElement("p");
  hint.className = "modal-helper";
  hint.textContent = "Shift + click for indefinite focus or to disable automatic gaming mode.";
  card.append(hint);
  actions.append(context, searchBtn, more, hideBtn);
  header.append(left, actions, menu);

  return {
    element: header,
    settings,
    setModel(value) { model.textContent = value; },
    setContext(enabled) {
      context.title = enabled ? "Desktop context on" : "Desktop context off";
      for (const btn of [context, contextSetting]) btn.setAttribute("aria-pressed", String(enabled));
    },
    setTint(enabled) { tint.setAttribute("aria-pressed", String(enabled)); },
    setApiKeyConfigured(configured: boolean) {
      keyDot.classList.toggle("is-hidden", configured);
      more.classList.toggle("needs-key", !configured);
    },
    setOverlayState(state: OverlayStateSnapshot) {
      overlayBtn.classList.toggle("is-overlay-active", state.enabled);
      overlayBtn.setAttribute("aria-pressed", String(state.enabled));
      overlayBtn.dataset.status = !state.enabled ? "Off" : state.suppressed_by_guard ? "Paused" : "On";
      if (!state.enabled) {
        overlayBtn.title = "Peek Mode: Off (click to enable floating companion)";
      } else if (state.suppressed_by_guard) {
        overlayBtn.title = "Peek Mode: Paused during Gaming Mode (click to disable)";
      } else {
        overlayBtn.title = "Peek Mode: On (click to hide floating companion)";
      }
    },
    setResourceGuardState(state: ResourceGuardSnapshot) {
      guardBtn.classList.toggle("is-guard-active", state.active);
      guardBtn.classList.toggle("is-guard-off", state.mode === "manual_off");
      guardBtn.setAttribute("aria-pressed", String(state.active));
      guardBtn.dataset.status = state.active ? "Active" : state.mode === "manual_off" ? "Off" : "Auto";

      if (state.mode === "manual_off") {
        guardBtn.title = "Gaming Mode: Disabled manually — click to restore Auto";
      } else if (state.active) {
        const reasonPart = state.reason ? ` (${state.reason})` : "";
        const vramPart = state.vram_unloaded ? " · VRAM Free" : "";
        guardBtn.title = `Gaming Mode active${reasonPart}${vramPart} — click to return Auto`;
      } else {
        guardBtn.title = "Gaming Mode: Auto (idle) — Click: Force On · Shift+Click: Disable";
      }
    },
    setFocusState(state: FocusSnapshot) {
      focusBtn.classList.toggle("is-focus-active", state.enabled);
      focusBtn.setAttribute("aria-pressed", String(state.enabled));

      if (!state.enabled) {
        focusBadge.classList.add("is-hidden");
        focusBadge.textContent = "";
        focusBtn.title = "Focus Mode: off (Click: 25m · Shift+Click: indefinite)";
        return;
      }

      if (state.remaining_secs !== null && state.remaining_secs > 0) {
        const mins = Math.max(1, Math.ceil(state.remaining_secs / 60));
        focusBadge.textContent = `${mins}m`;
        focusBadge.classList.remove("is-hidden");
        focusBtn.title = `Focus Mode active (~${mins}m left) — click to disable`;
      } else {
        focusBadge.classList.remove("is-hidden");
        focusBadge.textContent = "Focus";
        focusBtn.title = "Focus Mode active — click to disable";
      }
    },
    setSoundMuted(muted: boolean) {
      soundBtn.querySelector("svg")!.outerHTML = muted ? SOUND_MUTED_ICON : SOUND_ON_ICON;
      soundBtn.classList.toggle("is-sound-muted", muted);
      soundBtn.setAttribute("aria-pressed", String(!muted));
      soundBtn.title = muted
        ? "Notification sound: muted (click to unmute)"
        : "Notification sound: on (click to mute)";
      soundBtn.setAttribute(
        "aria-label",
        muted ? "Unmute notification sound" : "Mute notification sound",
      );
    },
    setBusy(busy: boolean) {
      resetBtn.disabled = busy;
    },
  };
}
