import type { SearchMessageHit } from "../lib/ipc";

export interface SearchModalActions {
  onSearch: (query: string) => Promise<SearchMessageHit[]>;
  onSelectHit: (hit: SearchMessageHit) => Promise<void>;
}

export interface SearchModalController {
  element: HTMLElement;
  isOpen: () => boolean;
  open: () => void;
  close: () => void;
}

function formatHitTime(epochMs: number): string {
  const date = new Date(epochMs);
  return date.toLocaleString([], {
    day: "2-digit",
    month: "short",
    hour: "2-digit",
    minute: "2-digit",
    hour12: false,
  });
}

function appendHighlightedSnippet(parent: HTMLElement, text: string, query: string): void {
  const words = query
    .trim()
    .split(/\s+/)
    .map((w) => w.trim())
    .filter((w) => w.length >= 2);

  if (words.length === 0) {
    parent.textContent = text;
    return;
  }

  const escaped = words.map((w) => w.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"));
  const regex = new RegExp(`(${escaped.join("|")})`, "gi");
  const parts = text.split(regex);

  for (let i = 0; i < parts.length; i += 1) {
    const part = parts[i];
    if (!part) continue;
    if (i % 2 === 1) {
      const mark = document.createElement("mark");
      mark.className = "search-highlight-mark";
      mark.textContent = part;
      parent.append(mark);
    } else {
      parent.append(document.createTextNode(part));
    }
  }
}

export function createSearchModal(actions: SearchModalActions): SearchModalController {
  const backdrop = document.createElement("div");
  backdrop.className = "modal-backdrop is-hidden";

  const dialog = document.createElement("section");
  dialog.className = "modal-card modal-card-wide";
  dialog.setAttribute("role", "dialog");
  dialog.setAttribute("aria-modal", "true");
  dialog.setAttribute("aria-label", "Cari Riwayat Obrolan");

  const head = document.createElement("div");
  head.className = "modal-head";

  const title = document.createElement("h2");
  title.className = "modal-title";
  title.textContent = "Cari Riwayat Obrolan";

  const closeBtn = document.createElement("button");
  closeBtn.type = "button";
  closeBtn.className = "icon-btn";
  closeBtn.textContent = "×";
  closeBtn.title = "Tutup (Esc)";
  closeBtn.setAttribute("aria-label", "Tutup pencarian");

  head.append(title, closeBtn);

  const searchInput = document.createElement("input");
  searchInput.type = "search";
  searchInput.className = "modal-input";
  searchInput.placeholder = "Cari kata kunci di sesi obrolan saat ini (Ctrl+F)…";
  searchInput.setAttribute("aria-label", "Kata kunci pencarian riwayat");

  const statusText = document.createElement("p");
  statusText.className = "modal-helper";
  statusText.textContent = "Ketik kata kunci untuk mencari pesan lalu klik untuk melompat ke sana.";

  const resultsList = document.createElement("div");
  resultsList.className = "search-results-list";

  dialog.append(head, searchInput, statusText, resultsList);
  backdrop.append(dialog);

  let debounceTimer: number | null = null;
  let searchSeq = 0;

  const close = () => {
    if (debounceTimer !== null) {
      window.clearTimeout(debounceTimer);
      debounceTimer = null;
    }
    backdrop.classList.add("is-hidden");
  };

  const renderResults = (hits: SearchMessageHit[], query: string) => {
    resultsList.replaceChildren();
    if (!query.trim()) {
      statusText.textContent =
        "Ketik kata kunci untuk mencari pesan lalu klik untuk melompat ke sana.";
      return;
    }

    if (hits.length === 0) {
      statusText.textContent = `Tidak ada pesan yang cocok untuk "${query.trim()}".`;
      return;
    }

    statusText.textContent = `Ditemukan ${hits.length} pesan pada sesi aktif:`;

    for (const hit of hits) {
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = "search-hit-btn";

      const meta = document.createElement("div");
      meta.className = "search-hit-meta";

      const who = document.createElement("span");
      who.className = hit.role === "user" ? "search-hit-sender is-user" : "search-hit-sender";
      who.textContent = hit.role === "user" ? "You" : "Claudia";

      const time = document.createElement("span");
      time.className = "search-hit-time";
      time.textContent = formatHitTime(hit.created_at);

      meta.append(who, time);

      const snippet = document.createElement("p");
      snippet.className = "search-hit-snippet";
      appendHighlightedSnippet(snippet, hit.content_snippet, query);

      btn.append(meta, snippet);
      btn.addEventListener("click", () => {
        btn.disabled = true;
        void actions
          .onSelectHit(hit)
          .then(() => close())
          .catch((err: unknown) => {
            const msg = err instanceof Error ? err.message : String(err);
            statusText.textContent = `Gagal melompat ke pesan: ${msg}`;
          })
          .finally(() => {
            btn.disabled = false;
          });
      });

      resultsList.append(btn);
    }
  };

  const runSearch = async (query: string) => {
    const token = ++searchSeq;
    const trimmed = query.trim();
    if (!trimmed) {
      renderResults([], "");
      return;
    }
    statusText.textContent = "Mencari di riwayat…";
    try {
      const hits = await actions.onSearch(trimmed);
      if (token !== searchSeq) return;
      renderResults(hits, trimmed);
    } catch (err: unknown) {
      if (token !== searchSeq) return;
      const msg = err instanceof Error ? err.message : String(err);
      statusText.textContent = `Pencarian gagal: ${msg}`;
      resultsList.replaceChildren();
    }
  };

  searchInput.addEventListener("input", () => {
    if (debounceTimer !== null) {
      window.clearTimeout(debounceTimer);
    }
    const q = searchInput.value;
    debounceTimer = window.setTimeout(() => {
      debounceTimer = null;
      void runSearch(q);
    }, 200);
  });

  closeBtn.addEventListener("click", close);
  backdrop.addEventListener("click", (event) => {
    if (event.target === backdrop) {
      close();
    }
  });

  return {
    element: backdrop,
    isOpen: () => !backdrop.classList.contains("is-hidden"),
    open() {
      backdrop.classList.remove("is-hidden");
      requestAnimationFrame(() => {
        searchInput.focus();
        searchInput.select();
      });
    },
    close,
  };
}
