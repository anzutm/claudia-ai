import { createChatFeed, type ChatMessage } from "./components/chat-feed";
import { createComposer } from "./components/composer";
import { createHeader } from "./components/header";
import { createSpriteStage } from "./components/sprite-stage";
import { getConfig, getConfigPath, hideWindow } from "./lib/ipc";

const DUMMY_MESSAGES: ChatMessage[] = [
  {
    sender: "claudia",
    text: "Overlay siap. Aku standby di sudut desktop-mu.",
    timestamp: "20:40",
  },
  {
    sender: "user",
    text: "Halo Claudia, cek fondasi M0 dulu ya.",
    timestamp: "20:41",
  },
  {
    sender: "claudia",
    text: "Siap. Tray, close-to-tray, dan config lokal berjalan di M0.",
    timestamp: "20:41",
  },
];

function applyOpacity(opacity: number): void {
  const clamped = Math.min(0.98, Math.max(0.65, opacity));
  document.documentElement.style.setProperty("--window-opacity", clamped.toFixed(2));
}

async function bootstrap(): Promise<void> {
  const root = document.querySelector<HTMLElement>("#app");
  if (!root) return;

  const header = createHeader(() => {
    void hideWindow();
  });
  const spriteStage = createSpriteStage("neutral");
  const chatFeed = createChatFeed(DUMMY_MESSAGES);
  const composer = createComposer((text) => {
    chatFeed.appendMessage("user", text);
  });

  root.append(header.element, spriteStage.element, chatFeed.element, composer.element);

  try {
    const [config, configPath] = await Promise.all([getConfig(), getConfigPath()]);
    applyOpacity(config.appearance.opacity);
    header.setSubtitle(`Online · ${config.provider.active} · config ready`, configPath);
  } catch {
    header.setSubtitle("Online · local shell");
  }
}

window.addEventListener("DOMContentLoaded", () => {
  void bootstrap();
});
