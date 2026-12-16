import { listen } from "@tauri-apps/api/event";
import { cancelDownload, listDownloads, showDownloadFolder, type DownloadSnapshot } from "../lib/ipc";

export function createDownloadPanel(): HTMLElement {
  const panel = document.createElement("details");
  panel.className = "downloads-panel";
  panel.hidden = true;
  const title = document.createElement("summary");
  title.textContent = "Downloads";
  const list = document.createElement("div");
  list.className = "downloads-list";
  panel.append(title, list);

  const rows = new Map<string, { element: HTMLElement; revision: number; dispose: () => void }>();

  function update(job: DownloadSnapshot): void {
    const existing = rows.get(job.id);
    if (existing && existing.revision >= job.revision) return;
    const active = ["queued", "downloading", "merging"].includes(job.status);
    if (existing) {
      existing.dispose();
      rows.set(job.id, { ...existing, revision: job.revision, dispose: bindRow(existing.element, job, active) });
    } else {
      const row = document.createElement("div");
      row.className = "download-row";
      list.prepend(row);
      rows.set(job.id, { element: row, revision: job.revision, dispose: bindRow(row, job, active) });
      if (active) panel.open = true;
    }
    while (rows.size > 8) {
      const first = rows.entries().next().value;
      if (!first) break;
      first[1].dispose();
      first[1].element.remove();
      rows.delete(first[0]);
    }
    panel.hidden = false;
  }

  function bindRow(row: HTMLElement, job: DownloadSnapshot, active: boolean): () => void {
    const hadFocus = row.contains(document.activeElement);
    const info = document.createElement("div");
    const label = document.createElement("strong");
    label.textContent = job.filename ?? `YouTube · ${job.video_id}`;
    const status = document.createElement("p");
    status.textContent = job.percent === null ? job.message : `${job.message} ${job.percent}%`;
    if (job.percent === null) status.setAttribute("role", "status");
    info.append(label, status);
    if (job.percent !== null) {
      const progress = document.createElement("progress");
      progress.max = 100;
      progress.value = job.percent;
      progress.setAttribute("aria-label", "Download progress");
      info.append(progress);
    }
    row.replaceChildren(info);

    let disposed = false;
    if (active || job.status === "saved") {
      const button = document.createElement("button");
      button.type = "button";
      button.className = "pill-btn";
      button.textContent = active ? "Cancel" : "Show in folder";
      button.addEventListener("click", () => {
        button.disabled = true;
        if (active) status.textContent = "Cancelling…";
        void (active ? cancelDownload(job.id) : showDownloadFolder(job.id))
          .catch((error: unknown) => {
            if (!disposed) {
              status.textContent = String(error);
              button.disabled = false;
            }
          })
          .finally(() => {
            if (!disposed && !active) button.disabled = false;
          });
      });
      row.append(button);
      if (hadFocus) button.focus({ preventScroll: true });
    } else if (hadFocus) {
      title.focus({ preventScroll: true });
    }
    return () => { disposed = true; };
  }

  void (async () => {
    try {
      await listen<DownloadSnapshot>("claudia://download-changed", ({ payload }) => update(payload));
      const snapshot = await listDownloads();
      snapshot.reverse().forEach(update);
    } catch (error: unknown) {
      console.warn("[claudia] Download panel unavailable", error);
    }
  })();

  return panel;
}
