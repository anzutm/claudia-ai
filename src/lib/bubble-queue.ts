import type { MessageRecord } from "./ipc";

export interface BubbleQueueCallbacks {
  onShowTyping: () => void;
  onHideTyping: () => void;
  onAppendMessage: (message: MessageRecord, index: number, emotion: string) => void;
  onEmotionChange: (emotion: string) => void;
}

function computeDelayMs(text: string): number {
  const estimate = 650 + text.length * 18;
  return Math.min(1800, Math.max(750, estimate));
}

export class BubbleQueue {
  private readonly callbacks: BubbleQueueCallbacks;
  private runToken = 0;
  private activeTimer: number | null = null;
  private activeResolve: (() => void) | null = null;
  private remainingMessages: MessageRecord[] = [];
  private activeEmotion = "neutral";
  private nextIndex = 0;

  constructor(callbacks: BubbleQueueCallbacks) {
    this.callbacks = callbacks;
  }

  private clearActiveWait(): void {
    if (this.activeTimer !== null) {
      window.clearTimeout(this.activeTimer);
      this.activeTimer = null;
    }
    if (this.activeResolve !== null) {
      const resolve = this.activeResolve;
      this.activeResolve = null;
      resolve();
    }
  }

  cancel(): void {
    this.runToken += 1;
    this.remainingMessages = [];
    this.clearActiveWait();
    this.callbacks.onHideTyping();
  }

  flush(): void {
    const pending = this.remainingMessages;
    const emotion = this.activeEmotion;
    let idx = this.nextIndex;
    this.runToken += 1;
    this.remainingMessages = [];
    this.nextIndex = 0;
    this.clearActiveWait();
    this.callbacks.onHideTyping();

    for (const msg of pending) {
      this.callbacks.onAppendMessage(msg, idx, emotion);
      idx += 1;
    }
  }

  async play(messages: MessageRecord[], emotion: string): Promise<void> {
    this.flush();
    if (messages.length === 0) {
      this.callbacks.onEmotionChange(emotion);
      return;
    }

    const token = this.runToken;
    this.remainingMessages = [...messages];
    this.activeEmotion = emotion;
    this.nextIndex = 0;
    this.callbacks.onEmotionChange(emotion);

    for (let idx = 0; idx < messages.length; idx += 1) {
      const msg = messages[idx];
      if (idx > 0) {
        this.callbacks.onShowTyping();
        await this.waitMs(computeDelayMs(msg.content), token);
        if (token !== this.runToken) return;
      }

      this.callbacks.onHideTyping();
      this.remainingMessages.shift();
      this.nextIndex = idx + 1;
      this.callbacks.onAppendMessage(msg, idx, emotion);
    }

    if (token === this.runToken) {
      this.remainingMessages = [];
      this.nextIndex = 0;
      this.callbacks.onHideTyping();
    }
  }

  private waitMs(ms: number, token: number): Promise<void> {
    return new Promise((resolve) => {
      if (token !== this.runToken) {
        resolve();
        return;
      }
      this.activeResolve = resolve;
      this.activeTimer = window.setTimeout(() => {
        this.activeTimer = null;
        this.activeResolve = null;
        resolve();
      }, ms);
    });
  }
}
