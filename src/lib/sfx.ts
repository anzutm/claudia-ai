const STORAGE_KEY_MUTED = "claudia.sfx.muted";

interface EmotionToneProfile {
  baseFreq: number;
  overtoneRatio: number;
  overtoneMix: number;
  filterFreq: number;
  durationSec: number;
  gainScale: number;
}

const EMOTION_TONES: Record<string, EmotionToneProfile> = {
  happy: {
    baseFreq: 560,
    overtoneRatio: 2.0,
    overtoneMix: 0.2,
    filterFreq: 2600,
    durationSec: 0.155,
    gainScale: 1.0,
  },
  excited: {
    baseFreq: 585,
    overtoneRatio: 2.0,
    overtoneMix: 0.22,
    filterFreq: 2800,
    durationSec: 0.16,
    gainScale: 1.0,
  },
  smug: {
    baseFreq: 540,
    overtoneRatio: 1.5,
    overtoneMix: 0.18,
    filterFreq: 2400,
    durationSec: 0.15,
    gainScale: 0.96,
  },
  neutral: {
    baseFreq: 520,
    overtoneRatio: 2.0,
    overtoneMix: 0.16,
    filterFreq: 2250,
    durationSec: 0.145,
    gainScale: 0.95,
  },
  thinking: {
    baseFreq: 495,
    overtoneRatio: 1.5,
    overtoneMix: 0.14,
    filterFreq: 2000,
    durationSec: 0.14,
    gainScale: 0.88,
  },
  annoyed: {
    baseFreq: 475,
    overtoneRatio: 1.5,
    overtoneMix: 0.15,
    filterFreq: 1950,
    durationSec: 0.125,
    gainScale: 0.88,
  },
  worried: {
    baseFreq: 455,
    overtoneRatio: 1.5,
    overtoneMix: 0.12,
    filterFreq: 1800,
    durationSec: 0.165,
    gainScale: 0.82,
  },
  sad: {
    baseFreq: 445,
    overtoneRatio: 1.5,
    overtoneMix: 0.11,
    filterFreq: 1700,
    durationSec: 0.175,
    gainScale: 0.78,
  },
  sleepy: {
    baseFreq: 435,
    overtoneRatio: 1.5,
    overtoneMix: 0.1,
    filterFreq: 1650,
    durationSec: 0.175,
    gainScale: 0.76,
  },
  calm: {
    baseFreq: 465,
    overtoneRatio: 1.5,
    overtoneMix: 0.12,
    filterFreq: 1850,
    durationSec: 0.165,
    gainScale: 0.82,
  },
};

function readInitialMutedState(): boolean {
  try {
    return window.localStorage.getItem(STORAGE_KEY_MUTED) === "true";
  } catch {
    return false;
  }
}

function persistMutedState(muted: boolean): void {
  try {
    window.localStorage.setItem(STORAGE_KEY_MUTED, muted ? "true" : "false");
  } catch {
    // Ignore storage failures in restricted webviews.
  }
}

function getAudioContextConstructor(): typeof AudioContext | null {
  const win = window as unknown as {
    AudioContext?: typeof AudioContext;
    webkitAudioContext?: typeof AudioContext;
  };
  return win.AudioContext ?? win.webkitAudioContext ?? null;
}

export class ChatSfxController {
  private ctx: AudioContext | null = null;
  private muted: boolean;
  private unlocked = false;

  constructor() {
    this.muted = readInitialMutedState();
  }

  isMuted(): boolean {
    return this.muted;
  }

  setMuted(nextMuted: boolean): boolean {
    this.muted = nextMuted;
    persistMutedState(nextMuted);
    return this.muted;
  }

  toggleMuted(): boolean {
    const next = this.setMuted(!this.muted);
    if (!next) {
      this.unlock();
      this.playBubbleChime(0, "happy");
    }
    return next;
  }

  attachUnlockListeners(): void {
    const handleFirstGesture = () => {
      this.unlock();
      window.removeEventListener("pointerdown", handleFirstGesture);
      window.removeEventListener("keydown", handleFirstGesture);
    };
    window.addEventListener("pointerdown", handleFirstGesture, { passive: true });
    window.addEventListener("keydown", handleFirstGesture, { passive: true });
  }

  unlock(): void {
    this.unlocked = true;
    try {
      const ctx = this.ensureContext();
      if (ctx && ctx.state === "suspended") {
        void ctx.resume().catch(() => undefined);
      }
    } catch {
      // Never block UI if audio hardware/context is unavailable.
    }
  }

  private ensureContext(): AudioContext | null {
    if (!this.unlocked) {
      return null;
    }
    if (this.ctx) {
      return this.ctx;
    }
    const Ctor = getAudioContextConstructor();
    if (!Ctor) {
      return null;
    }
    this.ctx = new Ctor();
    return this.ctx;
  }

  playBubbleChime(bubbleIndex: number, emotion?: string | null): void {
    if (this.muted || !this.unlocked) {
      return;
    }

    try {
      const ctx = this.ensureContext();
      if (!ctx) {
        return;
      }
      if (ctx.state === "suspended") {
        void ctx.resume().catch(() => undefined);
      }

      const key = (emotion ?? "neutral").trim().toLowerCase();
      const tone = EMOTION_TONES[key] ?? EMOTION_TONES.neutral;

      const idx = Math.max(0, Math.floor(bubbleIndex));
      const stepOffsetHz = Math.min(idx, 4) * 28;
      const fundamentalFreq = tone.baseFreq + stepOffsetHz;
      const sequenceGainFactor = idx === 0 ? 1.0 : 0.75;

      // Gentle night-friendly master peak gain
      const peakGain = 0.085 * tone.gainScale * sequenceGainFactor;
      const now = ctx.currentTime;
      const attackSec = 0.014;
      const endTime = now + tone.durationSec;

      const filter = ctx.createBiquadFilter();
      filter.type = "lowpass";
      filter.frequency.setValueAtTime(tone.filterFreq, now);
      filter.Q.setValueAtTime(0.7, now);

      const masterGain = ctx.createGain();
      masterGain.gain.setValueAtTime(0.0001, now);
      masterGain.gain.linearRampToValueAtTime(peakGain, now + attackSec);
      masterGain.gain.exponentialRampToValueAtTime(0.0001, endTime);

      // Warm fundamental oscillator with subtle upward pop glide
      const oscMain = ctx.createOscillator();
      oscMain.type = "sine";
      oscMain.frequency.setValueAtTime(fundamentalFreq - 16, now);
      oscMain.frequency.exponentialRampToValueAtTime(fundamentalFreq, now + 0.028);

      // Soft glass chime overtone
      const oscOver = ctx.createOscillator();
      oscOver.type = "sine";
      oscOver.frequency.setValueAtTime(fundamentalFreq * tone.overtoneRatio, now);

      const overGain = ctx.createGain();
      overGain.gain.setValueAtTime(tone.overtoneMix, now);

      oscMain.connect(filter);
      oscOver.connect(overGain);
      overGain.connect(filter);
      filter.connect(masterGain);
      masterGain.connect(ctx.destination);

      oscMain.start(now);
      oscOver.start(now);
      oscMain.stop(endTime + 0.015);
      oscOver.stop(endTime + 0.015);

      oscMain.onended = () => {
        oscMain.disconnect();
        oscOver.disconnect();
        overGain.disconnect();
        filter.disconnect();
        masterGain.disconnect();
      };
    } catch {
      // Fail silently so SFX never disrupts chat animation.
    }
  }
}
