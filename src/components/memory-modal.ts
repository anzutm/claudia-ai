import { bindModalDismissal } from "../lib/modal";
import type { MemoryItem, SessionSummaryInfo } from "../lib/ipc";

const CATEGORIES = ["preference", "project", "habit", "personal"] as const;

export interface MemoryModalActions {
  onList: () => Promise<MemoryItem[]>;
  onAdd: (category: string, content: string, importance: number) => Promise<MemoryItem>;
  onUpdate: (
    id: string,
    category: string,
    content: string,
    importance: number,
  ) => Promise<MemoryItem>;
  onDelete: (id: string) => Promise<void>;
  onDeduplicate: () => Promise<number>;
  onGetSummary: () => Promise<SessionSummaryInfo>;
  onClearSummary: () => Promise<SessionSummaryInfo>;
  onSummarizeNow: () => Promise<boolean>;
  onExtractNow: () => Promise<number>;
}

export interface MemoryModalController {
  element: HTMLElement;
  open: () => void;
}

function formatUpdatedDate(epochMs: number): string {
  const date = new Date(epochMs);
  return date.toLocaleString([], {
    day: "2-digit",
    month: "short",
    hour: "2-digit",
    minute: "2-digit",
    hour12: false,
  });
}

function createCategorySelect(initialCategory: string): HTMLSelectElement {
  const select = document.createElement("select");
  select.className = "memory-select";
  select.setAttribute("aria-label", "Memory category");
  select.classList.add("visually-hidden-select");
  for (const cat of CATEGORIES) {
    const opt = document.createElement("option");
    opt.value = cat;
    opt.textContent = cat;
    select.append(opt);
  }
  select.value = CATEGORIES.includes(initialCategory as (typeof CATEGORIES)[number])
    ? initialCategory
    : "personal";
  return select;
}

function createImportanceSelect(initialImportance: number): HTMLSelectElement {
  const select = document.createElement("select");
  select.className = "memory-select memory-select-compact";
  select.setAttribute("aria-label", "Memory importance");
  for (let i = 1; i <= 5; i += 1) {
    const opt = document.createElement("option");
    opt.value = String(i);
    opt.textContent = `★${i}`;
    select.append(opt);
  }
  select.value = String(Math.min(5, Math.max(1, initialImportance)));
  return select;
}

export function createMemoryModal(actions: MemoryModalActions): MemoryModalController {
  const backdrop = document.createElement("dialog");
  backdrop.className = "modal-backdrop";

  const dialog = document.createElement("section");
  dialog.className = "modal-card modal-card-wide modal-card-memory";
  backdrop.setAttribute("aria-label", "Claudia Long-Term Memory");

  const head = document.createElement("div");
  head.className = "modal-head";

  const title = document.createElement("h2");
  title.className = "modal-title";
  title.textContent = "Memory & Summary";

  const closeBtn = document.createElement("button");
  closeBtn.type = "button";
  closeBtn.className = "icon-btn";
  closeBtn.textContent = "×";
  closeBtn.title = "Close";
  closeBtn.setAttribute("aria-label", "Close memory modal");

  head.append(title, closeBtn);

  // Rolling Summary Section
  const summaryCard = document.createElement("div");
  summaryCard.className = "summary-card";

  const summaryHead = document.createElement("div");
  summaryHead.className = "summary-card-head";

  const summaryTitle = document.createElement("span");
  summaryTitle.className = "summary-card-title";
  summaryTitle.textContent = "Rolling Session Summary";

  const summaryMeta = document.createElement("span");
  summaryMeta.className = "modal-helper";

  const resetSummaryBtn = document.createElement("button");
  resetSummaryBtn.type = "button";
  resetSummaryBtn.className = "pill-btn pill-btn-danger pill-btn-xs";
  resetSummaryBtn.textContent = "Reset Summary";

  const summarizeBtn = document.createElement("button");
  summarizeBtn.type = "button";
  summarizeBtn.className = "pill-btn pill-btn-xs";
  summarizeBtn.textContent = "Summarize Now";

  const summaryActions = document.createElement("div");
  summaryActions.className = "summary-card-actions";
  summaryActions.append(summarizeBtn, resetSummaryBtn);
  summaryHead.append(summaryTitle, summaryMeta, summaryActions);

  const summaryText = document.createElement("p");
  summaryText.className = "summary-card-body";
  summaryText.textContent = "Loading conversation summary…";

  summaryCard.append(summaryHead, summaryText);

  // Memory Toolbar
  const toolbar = document.createElement("div");
  toolbar.className = "memory-toolbar";

  const helper = document.createElement("span");
  helper.className = "modal-helper";
  helper.textContent = "Long-term facts Claudia remembers:";

  const toolbarActions = document.createElement("div");
  toolbarActions.className = "memory-toolbar-actions";

  const dedupBtn = document.createElement("button");
  dedupBtn.type = "button";
  dedupBtn.className = "pill-btn pill-btn-subtle";
  dedupBtn.textContent = "Clean Duplicates";

  const extractBtn = document.createElement("button");
  extractBtn.type = "button";
  extractBtn.className = "pill-btn pill-btn-mood";
  extractBtn.textContent = "Extract Now";

  toolbarActions.append(dedupBtn, extractBtn);
  toolbar.append(helper, toolbarActions);

  // Add Form
  const addForm = document.createElement("form");
  addForm.className = "memory-add-form";

  const categorySelect = createCategorySelect("preference");
  const categoryPicker = document.createElement("div");
  categoryPicker.className = "memory-category-picker";
  categoryPicker.setAttribute("aria-label", "Choose memory category");

  for (const category of CATEGORIES) {
    const categoryButton = document.createElement("button");
    categoryButton.type = "button";
    categoryButton.className = "memory-category-option";
    categoryButton.textContent = category;
    categoryButton.setAttribute("aria-pressed", String(category === categorySelect.value));
    categoryButton.addEventListener("click", () => {
      categorySelect.value = category;
      for (const button of categoryPicker.querySelectorAll("button")) {
        button.setAttribute("aria-pressed", String(button === categoryButton));
      }
    });
    categoryPicker.append(categoryButton);
  }

  const contentInput = document.createElement("input");
  contentInput.type = "text";
  contentInput.className = "modal-input";
  contentInput.placeholder = "Add a new fact (e.g. Prefers black coffee)";

  const addBtn = document.createElement("button");
  addBtn.type = "submit";
  addBtn.className = "pill-btn pill-btn-accent";
  addBtn.textContent = "Add";

  addForm.append(categorySelect, categoryPicker, contentInput, addBtn);

  // Filter Row
  const filterInput = document.createElement("input");
  filterInput.type = "search";
  filterInput.className = "modal-input memory-filter-input";
  filterInput.placeholder = "Filter memories (keyword or category)…";
  filterInput.setAttribute("aria-label", "Filter memories");

  const feedback = document.createElement("p");
  feedback.className = "modal-feedback is-hidden";

  const listEl = document.createElement("div");
  listEl.className = "memory-list";

  dialog.append(head, summaryCard, toolbar, addForm, filterInput, feedback, listEl);
  backdrop.append(dialog);

  let allItems: MemoryItem[] = [];
  let editingId: string | null = null;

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

  const renderSummary = (info: SessionSummaryInfo) => {
    const clean = info.summary?.trim() ?? "";
    if (!clean) {
      summaryText.textContent =
        "No conversation summary yet. Use Summarize Now to summarize older messages.";
      summaryText.classList.add("is-empty");
      summaryMeta.textContent = "";
      resetSummaryBtn.disabled = true;
      return;
    }

    summaryText.textContent = clean;
    summaryText.classList.remove("is-empty");
    summaryMeta.textContent = info.summary_updated_at
      ? formatUpdatedDate(info.summary_updated_at)
      : "";
    resetSummaryBtn.disabled = false;
  };

  const renderList = () => {
    listEl.replaceChildren();
    const filterTerm = filterInput.value.trim().toLowerCase();
    const filtered = filterTerm
      ? allItems.filter(
          (item) =>
            item.content.toLowerCase().includes(filterTerm) ||
            item.category.toLowerCase().includes(filterTerm),
        )
      : allItems;

    if (filtered.length === 0) {
      const empty = document.createElement("p");
      empty.className = "memory-empty";
      empty.textContent =
        allItems.length === 0
          ? "No memories saved yet."
          : "No memories match the filter.";
      listEl.append(empty);
      return;
    }

    for (const item of filtered) {
      const row = document.createElement("div");
      row.className = "memory-item";

      if (editingId === item.id) {
        const editForm = document.createElement("form");
        editForm.className = "memory-edit-form";

        const editRowTop = document.createElement("div");
        editRowTop.className = "memory-edit-controls";

        const editCat = createCategorySelect(item.category);
        const editCategoryPicker = document.createElement("div");
        editCategoryPicker.className = "memory-category-picker memory-category-picker-edit";
        for (const category of CATEGORIES) {
          const categoryButton = document.createElement("button");
          categoryButton.type = "button";
          categoryButton.className = "memory-category-option";
          categoryButton.textContent = category;
          categoryButton.setAttribute("aria-pressed", String(category === item.category));
          categoryButton.addEventListener("click", () => {
            editCat.value = category;
            editCategoryPicker.querySelectorAll("button").forEach((button) => {
              button.setAttribute("aria-pressed", String(button === categoryButton));
            });
          });
          editCategoryPicker.append(categoryButton);
        }
        const editImp = createImportanceSelect(item.importance);

        const saveEditBtn = document.createElement("button");
        saveEditBtn.type = "submit";
        saveEditBtn.className = "pill-btn pill-btn-accent pill-btn-xs";
        saveEditBtn.textContent = "Save";

        const cancelEditBtn = document.createElement("button");
        cancelEditBtn.type = "button";
        cancelEditBtn.className = "pill-btn pill-btn-subtle pill-btn-xs";
        cancelEditBtn.textContent = "Cancel";
        cancelEditBtn.addEventListener("click", () => {
          editingId = null;
          renderList();
        });

        editRowTop.append(editCat, editCategoryPicker, editImp, saveEditBtn, cancelEditBtn);

        const editInput = document.createElement("input");
        editInput.type = "text";
        editInput.className = "modal-input";
        editInput.value = item.content;
        editInput.setAttribute("aria-label", "Edit memory content");

        editForm.addEventListener("submit", (event) => {
          event.preventDefault();
          const nextContent = editInput.value.trim();
          if (!nextContent) {
            setFeedback("Memory content cannot be empty.", true);
            return;
          }
          saveEditBtn.disabled = true;
          void actions
            .onUpdate(item.id, editCat.value, nextContent, Number(editImp.value))
            .then(() => {
              editingId = null;
              setFeedback("Memory updated.");
              return refreshList();
            })
            .catch((err: unknown) => {
              const msg = err instanceof Error ? err.message : String(err);
              setFeedback(msg, true);
              saveEditBtn.disabled = false;
            });
        });

        editForm.append(editRowTop, editInput);
        row.append(editForm);
        listEl.append(row);
        requestAnimationFrame(() => editInput.focus());
        continue;
      }

      const meta = document.createElement("div");
      meta.className = "memory-item-meta";

      const badge = document.createElement("span");
      badge.className = "memory-cat-badge";
      badge.textContent = item.category;

      const stars = document.createElement("span");
      stars.className = "memory-importance";
      stars.textContent = "★".repeat(Math.min(5, Math.max(1, item.importance)));

      const timeLabel = document.createElement("span");
      timeLabel.className = "memory-item-time";
      timeLabel.textContent = formatUpdatedDate(item.updated_at);

      const editBtn = document.createElement("button");
      editBtn.type = "button";
      editBtn.className = "memory-action-link";
      editBtn.textContent = "Edit";
      editBtn.title = "Edit this memory";
      editBtn.setAttribute("aria-label", "Edit memory");
      editBtn.addEventListener("click", () => {
        editingId = item.id;
        setFeedback(null);
        renderList();
      });

      const delBtn = document.createElement("button");
      delBtn.type = "button";
      delBtn.className = "attachment-remove";
      delBtn.textContent = "×";
      delBtn.title = "Delete memory";
      delBtn.setAttribute("aria-label", "Delete memory");
      delBtn.addEventListener("click", () => {
        delBtn.disabled = true;
        void actions
          .onDelete(item.id)
          .then(() => {
            setFeedback("Memory deleted.");
            return refreshList();
          })
          .catch((err: unknown) => {
            const msg = err instanceof Error ? err.message : String(err);
            setFeedback(msg, true);
          });
      });

      meta.append(badge, stars, timeLabel, editBtn, delBtn);

      const text = document.createElement("p");
      text.className = "memory-item-text";
      text.textContent = item.content;

      row.append(meta, text);
      listEl.append(row);
    }
  };

  const refreshList = async () => {
    try {
      allItems = await actions.onList();
      renderList();
    } catch (err: unknown) {
      const msg = err instanceof Error ? err.message : String(err);
      setFeedback(msg, true);
    }
  };

  const refreshSummary = async () => {
    try {
      const info = await actions.onGetSummary();
      renderSummary(info);
    } catch (err: unknown) {
      const msg = err instanceof Error ? err.message : String(err);
      summaryText.textContent = `Failed to load summary: ${msg}`;
    }
  };

  const close = () => {
    editingId = null;
    backdrop.close();
    setFeedback(null);
  };

  closeBtn.addEventListener("click", close);
  bindModalDismissal(backdrop, close);
  filterInput.addEventListener("input", renderList);

  summarizeBtn.addEventListener("click", async () => {
    summarizeBtn.disabled = true;
    setFeedback("Summarizing older messages…");
    try {
      const updated = await actions.onSummarizeNow();
      await refreshSummary();
      setFeedback(updated ? "Summary updated." : "No older messages to summarize.");
    } catch (err: unknown) {
      setFeedback(err instanceof Error ? err.message : String(err), true);
    } finally {
      summarizeBtn.disabled = false;
    }
  });

  resetSummaryBtn.addEventListener("click", () => {
    resetSummaryBtn.disabled = true;
    void actions
      .onClearSummary()
      .then((info) => {
        renderSummary(info);
        setFeedback("Conversation summary reset.");
      })
      .catch((err: unknown) => {
        const msg = err instanceof Error ? err.message : String(err);
        setFeedback(msg, true);
        resetSummaryBtn.disabled = false;
      });
  });

  addForm.addEventListener("submit", (event) => {
    event.preventDefault();
    const content = contentInput.value.trim();
    if (!content) {
      setFeedback("Memory content cannot be empty.", true);
      return;
    }

    addBtn.disabled = true;
    setFeedback(null);
    void actions
      .onAdd(categorySelect.value, content, 3)
      .then(() => {
        contentInput.value = "";
        setFeedback("Memory saved.");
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

  dedupBtn.addEventListener("click", () => {
    dedupBtn.disabled = true;
    void actions
      .onDeduplicate()
      .then((merged) => {
        setFeedback(
          merged > 0
            ? `Merged ${merged} duplicate entry(ies).`
            : "No duplicate memories found.",
        );
        return refreshList();
      })
      .catch((err: unknown) => {
        const msg = err instanceof Error ? err.message : String(err);
        setFeedback(msg, true);
      })
      .finally(() => {
        dedupBtn.disabled = false;
      });
  });

  extractBtn.addEventListener("click", () => {
    extractBtn.disabled = true;
    setFeedback("Extracting memories from chat…");
    void actions
      .onExtractNow()
      .then((count) => {
        setFeedback(
          count > 0
            ? `${count} new/updated memory(ies).`
            : "No new facts to save yet.",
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
      editingId = null;
      filterInput.value = "";
      setFeedback(null);
      if (!backdrop.open) backdrop.showModal();
      filterInput.focus();
      void Promise.all([refreshList(), refreshSummary()]);
    },
  };
}
