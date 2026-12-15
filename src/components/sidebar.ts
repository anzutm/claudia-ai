import type { AmbientContextPreview, ResourceGuardSnapshot } from "../lib/ipc";
import { normalizeEmotion } from "../lib/theme-engine";

export interface SidebarCallbacks {
  onRefreshContext: () => void;
  onToggleContext: (enabled: boolean) => void;
  onOpenProvider: () => void;
  onToggleDynamicTint: (enabled: boolean) => void;
}

export interface SidebarController {
  element: HTMLElement;
  setExpression: (expression: string) => void;
  setResourceGuardState: (state: ResourceGuardSnapshot) => void;
  setDynamicTintEnabled: (enabled: boolean) => void;
  setModelName: (model: string, tooltip?: string) => void;
  isContextEnabled: () => boolean;
  setContextEnabled: (enabled: boolean) => void;
  setContextLoading: (loading: boolean) => void;
  updateContextPreview: (preview: AmbientContextPreview) => void;
}

export function createSidebar(callbacks: SidebarCallbacks): SidebarController {
  const sidebar = document.createElement("aside");
  sidebar.className = "app-sidebar";
  sidebar.setAttribute("aria-label", "Claudia profile and system context");

  // Profile Section (draggable)
  const profile = document.createElement("div");
  profile.className = "sidebar-profile";
  profile.setAttribute("data-tauri-drag-region", "");

  const avatarFrame = document.createElement("div");
  avatarFrame.className = "sidebar-avatar-frame";
  avatarFrame.setAttribute("data-tauri-drag-region", "");

  const avatarImg = document.createElement("img");
  avatarImg.className = "sidebar-avatar-img";
  avatarImg.src = "/avatar/claudia.jpg";
  avatarImg.alt = "Claudia (Dia Viekone)";
  avatarImg.decoding = "async";
  avatarImg.setAttribute("data-tauri-drag-region", "");

  const monogram = document.createElement("span");
  monogram.className = "sidebar-avatar-monogram is-hidden";
  monogram.textContent = "CD";
  monogram.setAttribute("aria-hidden", "true");

  avatarImg.addEventListener("error", () => {
    avatarImg.classList.add("is-hidden");
    monogram.classList.remove("is-hidden");
  });

  avatarFrame.append(avatarImg, monogram);

  const nameEl = document.createElement("h1");
  nameEl.className = "sidebar-name";
  nameEl.textContent = "Claudia";
  nameEl.setAttribute("data-tauri-drag-region", "");

  const roleEl = document.createElement("p");
  roleEl.className = "sidebar-role";
  roleEl.textContent = "Dia Viekone · Companion";
  roleEl.setAttribute("data-tauri-drag-region", "");

  const badges = document.createElement("div");
  badges.className = "sidebar-badges";

  const onlineBadge = document.createElement("span");
  onlineBadge.className = "status-pill status-pill-online";
  onlineBadge.innerHTML = `<span class="status-pill-dot" aria-hidden="true"></span><span>Online</span>`;

  const moodBadge = document.createElement("span");
  moodBadge.className = "status-pill status-pill-mood";
  moodBadge.textContent = "Mood: neutral";
  moodBadge.dataset.mood = "neutral";

  const guardBadge = document.createElement("span");
  guardBadge.className = "status-pill status-pill-guard is-hidden";
  guardBadge.textContent = "VRAM Free · Gaming Mode";

  badges.append(onlineBadge, moodBadge, guardBadge);
  profile.append(avatarFrame, nameEl, roleEl, badges);

  // Context Section
  const contextSec = document.createElement("section");
  contextSec.className = "sidebar-context";
  contextSec.setAttribute("aria-label", "Current context");

  const contextHead = document.createElement("div");
  contextHead.className = "sidebar-context-head";

  const contextToggle = document.createElement("button");
  contextToggle.type = "button";
  contextToggle.className = "context-section-toggle";
  contextToggle.textContent = "Current context";
  contextToggle.title = "Click to toggle desktop context during chat";
  contextToggle.setAttribute("aria-label", "Toggle current context");
  contextToggle.setAttribute("aria-pressed", "true");

  const refreshBtn = document.createElement("button");
  refreshBtn.type = "button";
  refreshBtn.className = "icon-btn";
  refreshBtn.title = "Refresh current context";
  refreshBtn.setAttribute("aria-label", "Refresh current context");
  refreshBtn.innerHTML = `<svg width="17" height="17" viewBox="0 0 16 16" fill="none" aria-hidden="true">
    <path d="M13 8a5 5 0 1 1-1.46-3.54M13 3.5v2.75h-2.75" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/>
  </svg>`;

  contextHead.append(contextToggle, refreshBtn);

  // Card 1: Sedang diputar
  const mediaCard = document.createElement("div");
  mediaCard.className = "context-card";

  const mediaLabel = document.createElement("span");
  mediaLabel.className = "context-card-label";
  mediaLabel.textContent = "Now playing";

  const mediaTitle = document.createElement("span");
  mediaTitle.className = "context-media-title";
  mediaTitle.textContent = "No media";

  const mediaArtist = document.createElement("span");
  mediaArtist.className = "context-media-artist";
  mediaArtist.textContent = "—";

  mediaCard.append(mediaLabel, mediaTitle, mediaArtist);

  // Card 2: Sistem
  const sysCard = document.createElement("div");
  sysCard.className = "context-card";

  const appRow = document.createElement("div");
  appRow.className = "context-stat-row";
  const appKey = document.createElement("span");
  appKey.className = "context-stat-key";
  appKey.textContent = "App";
  const appVal = document.createElement("span");
  appVal.className = "context-stat-val";
  appVal.textContent = "—";
  appRow.append(appKey, appVal);

  const ramRow = document.createElement("div");
  ramRow.className = "context-stat-row";
  const ramKey = document.createElement("span");
  ramKey.className = "context-stat-key";
  ramKey.textContent = "RAM";
  const ramVal = document.createElement("span");
  ramVal.className = "context-stat-val";
  ramVal.textContent = "—";
  ramRow.append(ramKey, ramVal);

  const ramTrack = document.createElement("div");
  ramTrack.className = "ram-progress-track";
  ramTrack.setAttribute("role", "progressbar");
  ramTrack.setAttribute("aria-label", "RAM usage");
  ramTrack.setAttribute("aria-valuemin", "0");
  ramTrack.setAttribute("aria-valuemax", "100");
  ramTrack.setAttribute("aria-valuenow", "0");

  const ramFill = document.createElement("div");
  ramFill.className = "ram-progress-fill";
  ramTrack.append(ramFill);

  const tempRow = document.createElement("div");
  tempRow.className = "context-stat-row";
  const tempKey = document.createElement("span");
  tempKey.className = "context-stat-key";
  tempKey.textContent = "Temp";
  const tempVal = document.createElement("span");
  tempVal.className = "context-stat-val";
  tempVal.textContent = "—";
  tempRow.append(tempKey, tempVal);

  sysCard.append(appRow, ramRow, ramTrack, tempRow);
  contextSec.append(contextHead, mediaCard, sysCard);

  // Footer: Model switcher button + Memory drawer button
  const footer = document.createElement("div");
  footer.className = "sidebar-footer-actions";

  const modelBtn = document.createElement("button");
  modelBtn.type = "button";
  modelBtn.className = "sidebar-footer-btn";
  modelBtn.textContent = "Model: —";
  modelBtn.title = "Switch AI provider or model";
  modelBtn.setAttribute("aria-label", "Switch AI provider or model");
  modelBtn.addEventListener("click", () => {
    callbacks.onOpenProvider();
  });

  const tintBtn = document.createElement("button");
  tintBtn.type = "button";
  tintBtn.className = "sidebar-footer-btn sidebar-tint-btn is-active";
  tintBtn.title = "Dynamic frosted tint: On (click to disable)";
  tintBtn.setAttribute("aria-label", "Toggle dynamic frosted tint");
  tintBtn.setAttribute("aria-pressed", "true");
  tintBtn.innerHTML = `<svg width="15" height="15" viewBox="0 0 16 16" fill="none" aria-hidden="true">
    <path d="M8 2.2l1.2 3.1L12.3 6.5 9.2 7.7 8 10.8 6.8 7.7 3.7 6.5l3.1-1.2L8 2.2Z" stroke="currentColor" stroke-width="1.35" stroke-linejoin="round"/>
    <path d="M12.3 10.4l.6 1.4 1.4.6-1.4.6-.6 1.4-.6-1.4-1.4-.6 1.4-.6.6-1.4Z" fill="currentColor"/>
  </svg>`;

  let dynamicTintEnabled = true;
  const applyTintBtnState = (enabled: boolean) => {
    dynamicTintEnabled = enabled;
    tintBtn.classList.toggle("is-active", enabled);
    tintBtn.setAttribute("aria-pressed", String(enabled));
    tintBtn.title = enabled
      ? "Dynamic frosted tint: On (click for static mode)"
      : "Dynamic frosted tint: Off (click to enable)";
  };

  tintBtn.addEventListener("click", () => {
    const next = !dynamicTintEnabled;
    applyTintBtnState(next);
    callbacks.onToggleDynamicTint(next);
  });

  footer.append(modelBtn, tintBtn);

  sidebar.append(profile, contextSec, footer);

  let contextEnabled = true;
  let currentEmotion = "neutral";
  let pulseTimerId: number | null = null;
  let avatarReqToken = 0;
  const missingAvatarUrls = new Set<string>();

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
    const tryIndex = (idx: number) => {
      if (token !== avatarReqToken || idx >= candidates.length) {
        return;
      }
      const url = candidates[idx];
      if (missingAvatarUrls.has(url)) {
        tryIndex(idx + 1);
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
        tryIndex(idx + 1);
      };
      probe.src = url;
    };

    tryIndex(0);
  };

  const applyContextEnabled = (enabled: boolean) => {
    contextEnabled = enabled;
    contextToggle.classList.toggle("is-off", !enabled);
    contextToggle.setAttribute("aria-pressed", String(enabled));
    contextToggle.textContent = enabled ? "Current context" : "Context disabled";
    mediaCard.classList.toggle("is-muted", !enabled);
    sysCard.classList.toggle("is-muted", !enabled);
    refreshBtn.disabled = !enabled;
  };

  contextToggle.addEventListener("click", () => {
    applyContextEnabled(!contextEnabled);
    callbacks.onToggleContext(contextEnabled);
  });

  refreshBtn.addEventListener("click", () => {
    if (contextEnabled) {
      callbacks.onRefreshContext();
    }
  });

  return {
    element: sidebar,
    setExpression(expression: string) {
      const normalized = normalizeEmotion(expression);
      moodBadge.textContent = `Mood: ${normalized}`;
      moodBadge.dataset.mood = normalized;

      if (normalized !== currentEmotion) {
        currentEmotion = normalized;
        avatarFrame.classList.remove("is-mood-pulse");
        void avatarFrame.offsetWidth;
        avatarFrame.classList.add("is-mood-pulse");
        if (pulseTimerId !== null) {
          window.clearTimeout(pulseTimerId);
        }
        pulseTimerId = window.setTimeout(() => {
          avatarFrame.classList.remove("is-mood-pulse");
          pulseTimerId = null;
        }, 340);
      }

      resolveAvatarForEmotion(normalized);
    },
    setResourceGuardState(state: ResourceGuardSnapshot) {
      guardBadge.classList.toggle("is-hidden", !state.active);
      if (state.active) {
        guardBadge.textContent = state.vram_unloaded
          ? "VRAM Free · Gaming Mode"
          : "Gaming Mode Active";
        guardBadge.title = state.reason
          ? `${state.reason} — background LLM jobs paused`
          : "Background LLM jobs paused";
      } else {
        guardBadge.removeAttribute("title");
      }
    },
    setDynamicTintEnabled(enabled: boolean) {
      applyTintBtnState(enabled);
    },
    setModelName(model: string, tooltip?: string) {
      modelBtn.textContent = `Model: ${model}`;
      if (tooltip) {
        modelBtn.title = `Switch AI provider or model (${tooltip})`;
      } else {
        modelBtn.title = "Switch AI provider or model";
      }
    },
    isContextEnabled: () => contextEnabled,
    setContextEnabled(enabled: boolean) {
      applyContextEnabled(enabled);
    },
    setContextLoading(loading: boolean) {
      refreshBtn.classList.toggle("is-loading", loading);
    },
    updateContextPreview(preview: AmbientContextPreview) {
      const mpris = preview.snapshot.mpris;
      if (mpris && mpris.title) {
        mediaTitle.textContent = mpris.title;
        mediaTitle.title = mpris.title;
        const artistText = mpris.artist || mpris.player || mpris.status;
        mediaArtist.textContent = artistText;
        mediaArtist.title = artistText;
      } else {
        mediaTitle.textContent = "No media";
        mediaTitle.removeAttribute("title");
        mediaArtist.textContent = "—";
        mediaArtist.removeAttribute("title");
      }

      const win = preview.snapshot.active_window;
      if (win) {
        const displayApp = win.redacted
          ? "[private]"
          : win.class || win.title || "—";
        appVal.textContent = displayApp;
        appVal.title = win.redacted ? "[hidden for privacy]" : win.title || win.class;
      } else {
        appVal.textContent = "—";
        appVal.removeAttribute("title");
      }

      const sys = preview.snapshot.system;
      if (sys?.ram_used_percent !== null && sys?.ram_used_percent !== undefined) {
        const pct = Math.min(100, Math.max(0, Math.round(sys.ram_used_percent)));
        ramVal.textContent = `${pct}%`;
        if (sys.ram_used_gib !== null && sys.ram_total_gib !== null) {
          ramVal.title = `${sys.ram_used_gib.toFixed(1)} / ${sys.ram_total_gib.toFixed(1)} GiB`;
        }
        ramFill.style.width = `${pct}%`;
        ramTrack.setAttribute("aria-valuenow", String(pct));
      } else {
        ramVal.textContent = "—";
        ramVal.removeAttribute("title");
        ramFill.style.width = "0%";
        ramTrack.setAttribute("aria-valuenow", "0");
      }

      if (sys?.cpu_temp_c !== null && sys?.cpu_temp_c !== undefined) {
        tempVal.textContent = `${Math.round(sys.cpu_temp_c)}°C`;
        if (sys.gpu_temp_c !== null && sys.gpu_temp_c !== undefined) {
          tempVal.title = `CPU ${Math.round(sys.cpu_temp_c)}°C · GPU ${Math.round(sys.gpu_temp_c)}°C`;
        } else {
          tempVal.removeAttribute("title");
        }
      } else {
        tempVal.textContent = "—";
        tempVal.removeAttribute("title");
      }
    },
  };
}
