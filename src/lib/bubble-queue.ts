import type { MessageRecord } from "./ipc";

export interface BubbleQueueCallbacks {
  onShowTyping: () => void;
  onHideTyping: () => void;
  onAppendMessage: (message: MessageRecord) => void;
  onEmotionChange: (emotion: string) => void;
}

function computeDelayMs(text: string): number {
  const estimate = 180 + text.length * 4;
  return Math.min(400, Math.max(220, estimate));
}

export class BubbleQueue {
  private readonly callbacks: BubbleQueueCallbacks;
  private runToken = 0;
  private activeTimer: number | null = null;

  constructor(callbacks: BubbleQueueCallbacks) {
    this.callbacks = callbacks;
  }

  cancel(): void {
    this.runToken += 1;
    if (this.activeTimer !== null) {
      window.clearTimeout(this.activeTimer);
      this.activeTimer = null;
    }
    this.callbacks.onHideTyping();
  }

  async play(messages: MessageRecord[], emotion: string): Promise<void> {
    this.cancel();
    if (messages.length === 0) {
      this.callbacks.onEmotionChange(emotion);
      return;
    }

    const token = this.runToken;
    this.callbacks.onEmotionChange(emotion);
    this.callbacks.onShowTyping();

    for (let idx = 0; idx < messages.length; idx += 1) {
      const msg = messages[idx];
      if (idx > 0) {
        await this.waitMs(computeDelayMs(msg.content), token);
        if (token !== this.runToken) return;
      }

      this.callbacks.onAppendMessage(msg);

      if (idx < messages.length - 1) {
        this.callbacks.onShowTyping();
      }
    }

    if (token === this.runToken) {
      this.callbacks.onHideTyping();
    }
  }

  private waitMs(ms: number, token: number): Promise<void> {
    return new Promise((resolve) => {
      if (token !== this.runToken) {
        resolve();
        return;
      }
      this.activeTimer = window.setTimeout(() => {
        this.activeTimer = null;
        resolve();
      }, ms);
    });
  }
}
