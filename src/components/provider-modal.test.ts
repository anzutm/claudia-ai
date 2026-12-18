import { expect, it, vi } from "vitest";
import type { ProviderSettingsPayload } from "../lib/ipc";
import { createProviderModal } from "./provider-modal";

it("preserves an unavailable manual model until a replacement is explicitly selected", async () => {
  const key = { has_api_key: false, source: "none", masked_preview: null };
  const settings: ProviderSettingsPayload = {
    active_provider: "openai_compat",
    active_model_display: "ollama · manual:3b",
    gemini_model: "gemini",
    openai_base_url: "http://localhost:11434/v1",
    openai_model: "manual:3b",
    gemini_key_status: key,
    openai_key_status: key,
  };
  const onSave = vi.fn(async () => settings);
  const modal = createProviderModal({
    onSave, onUpdated: vi.fn(), onOpenGeminiKey: vi.fn(),
    onListOllamaModels: async () => [{ name: "other:3b", size_bytes: 1024 }],
  });
  document.body.append(modal.element);
  try {
    modal.open(settings);
    await Promise.resolve();
    const picker = modal.element.querySelector<HTMLSelectElement>('select')!;
    expect(picker.value).toBe("manual:3b");
    modal.element.querySelector<HTMLButtonElement>(".modal-actions .pill-btn-accent")!.click();
    expect(onSave).toHaveBeenCalledWith(expect.objectContaining({ openai_model: "manual:3b" }));
    await Promise.resolve();
  } finally {
    modal.element.remove();
  }
});
