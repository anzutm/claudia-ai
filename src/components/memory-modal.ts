import type { MemoryItem } from "../lib/ipc";

export interface MemoryModalActions {
  onList: () => Promise<MemoryItem[]>;
  onAdd: (category: string, content: string, importance: number) => Promise<MemoryItem>;
  onDelete: (id: string) => Promise<void>;
  onExtractNow: () => Promise<number>;
}

export interface MemoryModalController {
  element: HTMLElement;
  open: () => void;
  close: () => void;
}

export function createMemoryModal(actions: MemoryModalActions): MemoryModalController {
  const backdrop = document.createElement("div");
  backdrop.className = "modal-backdrop is-hidden";

  const dialog = document.createElement("section");
  dialog.className = "modal-card modal-card-wide";
  dialog.setAttribute("role", "dialog");
  dialog.setAttribute("aria-modal", "true");
  dialog.setAttribute("aria-label", "Memori Jangka Panjang Claudia");

  const head = document.createElement("div");
  head.className = "modal-head";

  const title = document.createElement("h2");
  title.className = "modal-title";
  title.textContent = "Memori Claudia";

  const closeBtn = document.createElement("button");
  closeBtn.type = "button";
  closeBtn.className = "icon-btn";
  closeBtn.textContent = "×";
  closeBtn.title = "Tutup";
  closeBtn.setAttribute("aria-label", "Tutup modal memori");

  head.append(title, closeBtn);

  const toolbar = document.createElement("div");
  toolbar.className = "memory-toolbar";

  const helper = document.createElement("span");
  helper.className = "modal-helper";
  helper.textContent = "Fakta jangka panjang yang diingat Claudia lintas sesi.";

  const extractBtn = document.createElement("button");
  extractBtn.type = "button";
  extractBtn.className = "pill-btn pill-btn-mood";
  extractBtn.textContent = "Ekstrak dari Chat Sekarang";

  toolbar.append(helper, extractBtn);

  const addForm = document.createElement("form");
  addForm.className = "memory-add-form";

  const categorySelect = document.createElement("select");
  categorySelect.className = "memory-select";
  categorySelect.setAttribute("aria-label", "Kategori memori");
  for (const cat of ["preference", "project", "habit", "personal"]) {
    const opt = document.createElement("option");
    opt.value = cat;
    opt.textContent = cat;
    categorySelect.append(opt);
  }

  const contentInput = document.createElement("input");
  contentInput.type = "text";
  contentInput.className = "modal-input";
  contentInput.placeholder = "Tambah fakta baru (mis. Suka kopi tanpa gula)";

  const addBtn = document.createElement("button");
  addBtn.type = "submit";
  addBtn.className = "pill-btn pill-btn-accent";
  addBtn.textContent = "Tambah";

  addForm.append(categorySelect, contentInput, addBtn);

  const feedback = document.createElement("p");
  feedback.className = "modal-feedback is-hidden";

  const listEl = document.createElement("div");
  listEl.className = "memory-list";

  dialog.append(head, toolbar, addForm, feedback, listEl);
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

  const renderList = (items: MemoryItem[]) => {
    listEl.replaceChildren();
    if (items.length === 0) {
      const empty = document.createElement("p");
      empty.className = "memory-empty";
      empty.textContent = "Belum ada memori tersimpan.";
      listEl.append(empty);
      return;
    }

    for (const item of items) {
      const row = document.createElement("div");
      row.className = "memory-item";

      const meta = document.createElement("div");
      meta.className = "memory-item-meta";

      const badge = document.createElement("span");
      badge.className = "memory-cat-badge";
      badge.textContent = item.category;

      const stars = document.createElement("span");
      stars.className = "memory-importance";
      stars.textContent = "★".repeat(Math.min(5, Math.max(1, item.importance)));

      const delBtn = document.createElement("button");
      delBtn.type = "button";
      delBtn.className = "attachment-remove";
      delBtn.textContent = "×";
      delBtn.title = "Hapus memori";
      delBtn.setAttribute("aria-label", "Hapus memori");
      delBtn.addEventListener("click", () => {
        delBtn.disabled = true;
        void actions
          .onDelete(item.id)
          .then(() => refreshList())
          .catch((err: unknown) => {
            const msg = err instanceof Error ? err.message : String(err);
            setFeedback(msg, true);
          });
      });

      meta.append(badge, stars, delBtn);

      const text = document.createElement("p");
      text.className = "memory-item-text";
      text.textContent = item.content;

      row.append(meta, text);
      listEl.append(row);
    }
  };

  const refreshList = async () => {
    try {
      const items = await actions.onList();
      renderList(items);
    } catch (err: unknown) {
      const msg = err instanceof Error ? err.message : String(err);
      setFeedback(msg, true);
    }
  };

  const close = () => {
    backdrop.classList.add("is-hidden");
    setFeedback(null);
  };

  closeBtn.addEventListener("click", close);
  backdrop.addEventListener("click", (event) => {
    if (event.target === backdrop) {
      close();
    }
  });

  addForm.addEventListener("submit", (event) => {
    event.preventDefault();
    const content = contentInput.value.trim();
    if (!content) {
      setFeedback("Isi memori tidak boleh kosong.", true);
      return;
    }

    addBtn.disabled = true;
    setFeedback(null);
    void actions
      .onAdd(categorySelect.value, content, 3)
      .then(() => {
        contentInput.value = "";
        setFeedback("Memori tersimpan.");
        return refreshList();
      })
      .catch((err: unknown) => {
        const msg = err instanceof Error ? err.message : String(err);
        setFeedback(msg, true);
      })
      .finally(() => {
        addBtn.disabled = false;
      });
  });

  extractBtn.addEventListener("click", () => {
    extractBtn.disabled = true;
    setFeedback("Mengekstrak memori dari obrolan…");
    void actions
      .onExtractNow()
      .then((count) => {
        setFeedback(
          count > 0
            ? `${count} memori baru/diperbarui.`
            : "Belum ada fakta baru yang perlu disimpan.",
        );
        return refreshList();
      })
      .catch((err: unknown) => {
        const msg = err instanceof Error ? err.message : String(err);
        setFeedback(msg, true);
      })
      .finally(() => {
        extractBtn.disabled = false;
      });
  });

  return {
    element: backdrop,
    open() {
      setFeedback(null);
      backdrop.classList.remove("is-hidden");
      void refreshList();
    },
    close,
  };
}
