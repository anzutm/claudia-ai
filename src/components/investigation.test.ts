import { expect, it, vi } from "vitest";
import { createChatFeed } from "./chat-feed";

it("shows evidence as text and submits only the single-use ID on explicit analysis", async () => {
  const onResumeRead = vi.fn(async () => {});
  const feed = createChatFeed({
    onReplySelect: vi.fn(),
    onRetry: vi.fn(),
    onOpenApiKey: vi.fn(),
    onResumeRead,
    onConfirmAction: vi.fn(),
    onRejectAction: vi.fn(),
  });
  feed.appendInvestigation({
    phase: "preview",
    id: "preview-id",
    provider: "Gemini · test-model",
    question: "Is it break time?",
    prediction: "The display may be stale.",
    observation: {
      source: "pomodoro_control", observed_at: 1797574200,
      data: "<img src=x onerror=alert(1)>", clipped: false,
    },
  });
  expect(feed.element.textContent).toContain("<img src=x onerror=alert(1)>");
  expect(feed.element.querySelector("img")).toBeNull();
  expect(onResumeRead).not.toHaveBeenCalled();
  const analyze = [...feed.element.querySelectorAll("button")].find(b => b.textContent === "Analyze");
  expect(analyze).toBeDefined();
  analyze!.click();
  analyze!.click();
  await vi.waitFor(() => expect(onResumeRead).toHaveBeenCalledExactlyOnceWith("preview-id", false));
});

it("discards approved evidence without invoking the model when the user chooses Done", async () => {
  const onResumeRead = vi.fn(async () => {});
  const onRejectAction = vi.fn(async (id: string) => ({
    action_id: id,
    status: "rejected",
    message: "Discarded",
  }));
  const feed = createChatFeed({
    onReplySelect: vi.fn(), onRetry: vi.fn(), onOpenApiKey: vi.fn(),
    onResumeRead, onConfirmAction: vi.fn(), onRejectAction,
  });
  feed.appendInvestigation({
    phase: "preview", id: "preview-id", provider: "Local Ollama",
    question: "Which phase is active?", prediction: "The display could be stale.",
    observation: { source: "pomodoro_control", observed_at: 1797574200, data: "Break", clipped: false },
  });
  const done = [...feed.element.querySelectorAll("button")].find(b => b.textContent === "Done");
  expect(done).toBeDefined();
  done!.click();
  await vi.waitFor(() => expect(feed.element.textContent).not.toContain("Break"));
  expect(onRejectAction).toHaveBeenCalledExactlyOnceWith("preview-id");
  expect(onResumeRead).not.toHaveBeenCalled();
});
