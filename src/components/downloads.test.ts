import { beforeEach, describe, expect, it, vi } from "vitest";
import type { DownloadSnapshot } from "../lib/ipc";

const mockState = vi.hoisted(() => ({
  handler: null as ((event: { payload: DownloadSnapshot }) => void) | null,
  snapshot: [] as DownloadSnapshot[],
  cancelDownload: vi.fn(async () => {}),
  dismissDownload: vi.fn(async () => {}),
  showDownloadFolder: vi.fn(async () => {}),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (_event: string, cb: (event: { payload: DownloadSnapshot }) => void) => {
    mockState.handler = cb;
    return () => {};
  }),
}));

vi.mock("../lib/ipc", () => ({
  listDownloads: vi.fn(async () => mockState.snapshot),
  cancelDownload: mockState.cancelDownload,
  dismissDownload: mockState.dismissDownload,
  showDownloadFolder: mockState.showDownloadFolder,
}));

import { createDownloadPanel } from "./downloads";

describe("createDownloadPanel", () => {
  beforeEach(() => {
    mockState.handler = null;
    mockState.snapshot = [];
    mockState.cancelDownload.mockClear();
    mockState.dismissDownload.mockClear();
    mockState.showDownloadFolder.mockClear();
  });

  it("renders jobs, ignores stale revisions, and syncs dismiss to backend", async () => {
    mockState.snapshot = [
      {
        id: "job-1",
        video_id: "dQw4w9WgXcQ",
        status: "saved",
        revision: 3,
        percent: null,
        message: "Video saved.",
        filename: "Demo.mp4",
        title: "Demo",
      },
    ];
    const onEmpty = vi.fn();
    const panel = createDownloadPanel(onEmpty);
    await vi.waitFor(() => {
      expect(panel.hidden).toBe(false);
    });

    expect(panel.querySelectorAll(".download-row")).toHaveLength(1);
    expect(panel.textContent).toContain("Demo.mp4");

    // Stale revision must be ignored.
    mockState.handler?.({
      payload: {
        id: "job-1",
        video_id: "dQw4w9WgXcQ",
        status: "downloading",
        revision: 2,
        percent: 40,
        message: "Downloading",
        filename: null,
        title: "Demo",
      },
    });
    expect(panel.textContent).toContain("Video saved.");

    const dismissBtn = panel.querySelector<HTMLButtonElement>("button.download-dismiss");
    dismissBtn?.click();

    expect(mockState.dismissDownload).toHaveBeenCalledWith("job-1");
    expect(panel.hidden).toBe(true);
    expect(onEmpty).toHaveBeenCalledTimes(1);
  });
});
