export type ChatSender = "claudia" | "user";

export interface ChatMessage {
  sender: ChatSender;
  text: string;
  timestamp: string;
}

export interface ChatFeedController {
  element: HTMLElement;
  appendMessage: (sender: ChatSender, text: string, timestamp?: string) => void;
}

function formatNowTime(): string {
  const now = new Date();
  return now.toLocaleTimeString([], {
    hour: "2-digit",
    minute: "2-digit",
    hour12: false,
  });
}

function buildMessageRow(message: ChatMessage): HTMLElement {
  const row = document.createElement("article");
  row.className = `message-row ${message.sender === "claudia" ? "is-claudia" : "is-user"}`;

  const senderEl = document.createElement("span");
  senderEl.className = "message-sender";
  senderEl.textContent = message.sender === "claudia" ? "Claudia" : "You";

  const bubble = document.createElement("div");
  bubble.className = "message-bubble";
  bubble.textContent = message.text;

  const timeEl = document.createElement("span");
  timeEl.className = "message-time";
  timeEl.textContent = message.timestamp;

  row.append(senderEl, bubble, timeEl);
  return row;
}

export function createChatFeed(initialMessages: ChatMessage[]): ChatFeedController {
  const feed = document.createElement("main");
  feed.className = "chat-feed";
  feed.setAttribute("aria-live", "polite");

  const appendMessage = (sender: ChatSender, text: string, timestamp?: string) => {
    const row = buildMessageRow({
      sender,
      text,
      timestamp: timestamp ?? formatNowTime(),
    });
    feed.append(row);
    feed.scrollTo({
      top: feed.scrollHeight,
      behavior: "smooth",
    });
  };

  for (const msg of initialMessages) {
    feed.append(buildMessageRow(msg));
  }

  requestAnimationFrame(() => {
    feed.scrollTop = feed.scrollHeight;
  });

  return {
    element: feed,
    appendMessage,
  };
}
