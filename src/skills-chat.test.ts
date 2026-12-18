import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { expect, it, vi } from "vitest";

it("routes teaching outside chat and clears Stop when the cancelled request finishes", async () => {
  document.body.innerHTML = '<div id="app"></div>';
  let cancel!: (reason: Error) => void;
  const teaching = new Promise<never>((_, reject) => { cancel = reject; });
  const calls: string[] = [];
  mockIPC((cmd) => {
    calls.push(cmd);
    if (cmd === "list_downloads") return [];
    if (cmd === "bootstrap_app_state") return {
      config: { appearance: {}, context: { enabled: false } },
      provider_settings: { active_provider: "gemini", gemini_model: "gemini-test", active_model_display: "gemini-test" },
      api_key_status: { has_api_key: true }, focus_state: { enabled: false },
      overlay_state: { enabled: false }, resource_guard_state: { active: false, mode: "auto" },
      chat_history: { session_id: "synthetic", messages: [], welcome_message: "Welcome" },
    };
    if (cmd === "skill_command") return teaching;
    if (cmd === "cancel_chat_generation") {
      cancel(new Error("Cancelled"));
      return true;
    }
  }, { shouldMockEvents: true });
  try {
    await import("./main");
    window.dispatchEvent(new Event("DOMContentLoaded"));
    await vi.waitFor(() => expect(document.body.textContent).toContain("Welcome"));
    const text = document.querySelector<HTMLTextAreaElement>(".composer-input")!;
    const send = document.querySelector<HTMLButtonElement>(".composer-send")!;
    text.value = "/teach study Fokus 25 menit";
    text.dispatchEvent(new Event("input"));
    send.click();
    await vi.waitFor(() => expect(calls).toContain("skill_command"));
    send.click();
    await vi.waitFor(() => expect(text.value).toContain("/teach study"));
    expect(calls).not.toContain("send_message");
    expect(document.querySelector(".typing-indicator")?.classList.contains("is-hidden")).toBe(true);
  } finally {
    clearMocks();
    document.body.replaceChildren();
  }
});
