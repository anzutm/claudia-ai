export interface HeaderController {
  element: HTMLElement;
  setSubtitle: (text: string, title?: string) => void;
}

export function createHeader(onHide: () => void): HeaderController {
  const header = document.createElement("header");
  header.className = "app-header";
  header.setAttribute("data-tauri-drag-region", "");

  const identity = document.createElement("div");
  identity.className = "header-identity";
  identity.setAttribute("data-tauri-drag-region", "");

  const dot = document.createElement("span");
  dot.className = "status-dot";
  dot.setAttribute("aria-hidden", "true");
  dot.setAttribute("data-tauri-drag-region", "");

  const titles = document.createElement("div");
  titles.className = "header-titles";
  titles.setAttribute("data-tauri-drag-region", "");

  const name = document.createElement("span");
  name.className = "header-name";
  name.textContent = "Claudia";
  name.setAttribute("data-tauri-drag-region", "");

  const subtitle = document.createElement("span");
  subtitle.className = "header-subtitle";
  subtitle.textContent = "Online · initializing";
  subtitle.setAttribute("data-tauri-drag-region", "");

  titles.append(name, subtitle);
  identity.append(dot, titles);

  const actions = document.createElement("div");
  actions.className = "header-actions";

  const hideBtn = document.createElement("button");
  hideBtn.type = "button";
  hideBtn.className = "icon-btn";
  hideBtn.title = "Hide to tray";
  hideBtn.setAttribute("aria-label", "Hide to tray");
  hideBtn.innerHTML = `<svg width="14" height="14" viewBox="0 0 16 16" fill="none" aria-hidden="true">
    <path d="M3.5 9.5H12.5" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"/>
  </svg>`;

  hideBtn.addEventListener("mousedown", (event) => {
    event.stopPropagation();
  });

  hideBtn.addEventListener("click", () => {
    onHide();
  });

  actions.append(hideBtn);
  header.append(identity, actions);

  return {
    element: header,
    setSubtitle(text: string, title?: string) {
      subtitle.textContent = text;
      if (title) {
        subtitle.title = title;
      } else {
        subtitle.removeAttribute("title");
      }
    },
  };
}
