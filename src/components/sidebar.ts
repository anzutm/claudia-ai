import type { AmbientContextPreview } from "../lib/ipc";

export interface SidebarCallbacks {
  onRefreshContext: () => void;
  onToggleContext: (enabled: boolean) => void;
  onOpenProvider: () => void;
  onOpenMemory: () => void;
}

export interface SidebarController {
  element: HTMLElement;
  setExpression: (expression: string) => void;
  setModelName: (model: string, tooltip?: string) => void;
  isContextEnabled: () => boolean;
  setContextEnabled: (enabled: boolean) => void;
  setContextLoading: (loading: boolean) => void;
  updateContextPreview: (preview: AmbientContextPreview) => void;
}

export function createSidebar(callbacks: SidebarCallbacks): SidebarController {
  const sidebar = document.createElement("aside");
  sidebar.className = "app-sidebar";
  sidebar.setAttribute("aria-label", "Profil Claudia dan konteks sistem");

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

  badges.append(onlineBadge, moodBadge);
  profile.append(avatarFrame, nameEl, roleEl, badges);

  // Context Section
  const contextSec = document.createElement("section");
  contextSec.className = "sidebar-context";
  contextSec.setAttribute("aria-label", "Konteks saat ini");

  const contextHead = document.createElement("div");
  contextHead.className = "sidebar-context-head";

  const contextToggle = document.createElement("button");
  contextToggle.type = "button";
  contextToggle.className = "context-section-toggle";
  contextToggle.textContent = "Konteks saat ini";
  contextToggle.title = "Klik untuk mengaktifkan atau menonaktifkan konteks desktop saat chat";
  contextToggle.setAttribute("aria-label", "Toggle konteks saat ini");
  contextToggle.setAttribute("aria-pressed", "true");

  const refreshBtn = document.createElement("button");
  refreshBtn.type = "button";
  refreshBtn.className = "icon-btn";
  refreshBtn.title = "Muat ulang konteks saat ini";
  refreshBtn.setAttribute("aria-label", "Muat ulang konteks saat ini");
  refreshBtn.innerHTML = `<svg width="17" height="17" viewBox="0 0 16 16" fill="none" aria-hidden="true">
    <path d="M13 8a5 5 0 1 1-1.46-3.54M13 3.5v2.75h-2.75" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/>
  </svg>`;

  contextHead.append(contextToggle, refreshBtn);

  // Card 1: Sedang diputar
  const mediaCard = document.createElement("div");
  mediaCard.className = "context-card";

  const mediaLabel = document.createElement("span");
  mediaLabel.className = "context-card-label";
  mediaLabel.textContent = "Sedang diputar";

  const mediaTitle = document.createElement("span");
  mediaTitle.className = "context-media-title";
  mediaTitle.textContent = "Tidak ada media";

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
  appKey.textContent = "Aplikasi";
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
  ramTrack.setAttribute("aria-label", "Pemakaian RAM");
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
  tempKey.textContent = "Suhu";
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
  modelBtn.title = "Ganti provider atau model AI";
  modelBtn.setAttribute("aria-label", "Ganti provider atau model AI");
  modelBtn.addEventListener("click", () => {
    callbacks.onOpenProvider();
  });

  const memoryBtn = document.createElement("button");
  memoryBtn.type = "button";
  memoryBtn.className = "sidebar-footer-btn sidebar-memory-btn";
  memoryBtn.textContent = "Memori";
  memoryBtn.title = "Kelola memori jangka panjang Claudia";
  memoryBtn.setAttribute("aria-label", "Kelola memori jangka panjang Claudia");
  memoryBtn.addEventListener("click", () => {
    callbacks.onOpenMemory();
  });

  footer.append(modelBtn, memoryBtn);

  sidebar.append(profile, contextSec, footer);

  let contextEnabled = true;

  const applyContextEnabled = (enabled: boolean) => {
    contextEnabled = enabled;
    contextToggle.classList.toggle("is-off", !enabled);
    contextToggle.setAttribute("aria-pressed", String(enabled));
    contextToggle.textContent = enabled ? "Konteks saat ini" : "Konteks nonaktif";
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
      const clean = expression.trim() || "neutral";
      moodBadge.textContent = `Mood: ${clean}`;
    },
    setModelName(model: string, tooltip?: string) {
      modelBtn.textContent = `Model: ${model}`;
      if (tooltip) {
        modelBtn.title = `Ganti provider atau model AI (${tooltip})`;
      } else {
        modelBtn.title = "Ganti provider atau model AI";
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
        mediaTitle.textContent = "Tidak ada media";
        mediaTitle.removeAttribute("title");
        mediaArtist.textContent = "—";
        mediaArtist.removeAttribute("title");
      }

      const win = preview.snapshot.active_window;
      if (win) {
        const displayApp = win.redacted
          ? "[privasi]"
          : win.class || win.title || "—";
        appVal.textContent = displayApp;
        appVal.title = win.redacted ? "[tersembunyi demi privasi]" : win.title || win.class;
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
