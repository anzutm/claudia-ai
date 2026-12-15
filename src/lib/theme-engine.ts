export type ClaudiaEmotion =
  | "neutral"
  | "happy"
  | "thinking"
  | "smug"
  | "worried"
  | "annoyed";

export type TimePeriod = "morning" | "afternoon" | "dusk" | "night";

export interface AmbientThemeTokens {
  emotion: ClaudiaEmotion;
  timePeriod: TimePeriod;
  ambientPrimary: string;
  ambientSecondary: string;
  borderTint: string;
  avatarRing: string;
  avatarGlow: string;
}

const VALID_EMOTIONS: ReadonlySet<ClaudiaEmotion> = new Set([
  "neutral",
  "happy",
  "thinking",
  "smug",
  "worried",
  "annoyed",
]);

export function normalizeEmotion(raw: string | null | undefined): ClaudiaEmotion {
  const lower = (raw ?? "").trim().toLowerCase() as ClaudiaEmotion;
  return VALID_EMOTIONS.has(lower) ? lower : "neutral";
}

export function resolveTimePeriod(hour: number): TimePeriod {
  const h = ((Math.floor(hour) % 24) + 24) % 24;
  if (h >= 5 && h <= 10) return "morning";
  if (h >= 11 && h <= 15) return "afternoon";
  if (h >= 16 && h <= 19) return "dusk";
  return "night";
}

function emotionPalette(emotion: ClaudiaEmotion): {
  primary: string;
  border: string;
  ring: string;
  glow: string;
} {
  switch (emotion) {
    case "happy":
      return {
        primary: "rgba(245, 195, 141, 0.085)",
        border: "rgba(111, 227, 200, 0.20)",
        ring: "#6fe3c8",
        glow: "rgba(111, 227, 200, 0.24)",
      };
    case "thinking":
      return {
        primary: "rgba(129, 187, 255, 0.105)",
        border: "rgba(130, 176, 255, 0.20)",
        ring: "#9bc2ff",
        glow: "rgba(130, 176, 255, 0.22)",
      };
    case "smug":
      return {
        primary: "rgba(242, 198, 109, 0.07)",
        border: "rgba(242, 198, 109, 0.22)",
        ring: "#f2c66d",
        glow: "rgba(242, 198, 109, 0.25)",
      };
    case "worried":
      return {
        primary: "rgba(156, 152, 214, 0.055)",
        border: "rgba(156, 152, 214, 0.18)",
        ring: "#b3b0de",
        glow: "rgba(156, 152, 214, 0.20)",
      };
    case "annoyed":
      return {
        primary: "rgba(248, 113, 113, 0.06)",
        border: "rgba(248, 113, 113, 0.22)",
        ring: "#f49797",
        glow: "rgba(248, 113, 113, 0.22)",
      };
    case "neutral":
    default:
      return {
        primary: "rgba(126, 184, 244, 0.105)",
        border: "rgba(255, 255, 255, 0.12)",
        ring: "var(--accent)",
        glow: "rgba(229, 229, 229, 0.16)",
      };
  }
}

function timeSecondaryTint(period: TimePeriod): string {
  switch (period) {
    case "morning":
      return "rgba(165, 206, 245, 0.04)";
    case "afternoon":
      return "rgba(220, 224, 232, 0.03)";
    case "dusk":
      return "rgba(242, 186, 120, 0.045)";
    case "night":
      return "rgba(135, 132, 196, 0.045)";
  }
}

export function resolveAmbientTheme(
  rawEmotion: string,
  hour: number,
  enabled: boolean,
): AmbientThemeTokens {
  const emotion = normalizeEmotion(rawEmotion);
  const timePeriod = resolveTimePeriod(hour);

  if (!enabled) {
    return {
      emotion,
      timePeriod,
      ambientPrimary: "transparent",
      ambientSecondary: "transparent",
      borderTint: "var(--border-divider)",
      avatarRing: "var(--accent)",
      avatarGlow: "color-mix(in srgb, var(--accent) 18%, transparent)",
    };
  }

  const emo = emotionPalette(emotion);
  return {
    emotion,
    timePeriod,
    ambientPrimary: emo.primary,
    ambientSecondary: timeSecondaryTint(timePeriod),
    borderTint: emo.border,
    avatarRing: emo.ring,
    avatarGlow: emo.glow,
  };
}

export function applyAmbientTheme(
  rootEl: HTMLElement,
  rawEmotion: string,
  enabled: boolean,
  date: Date = new Date(),
): AmbientThemeTokens {
  const tokens = resolveAmbientTheme(rawEmotion, date.getHours(), enabled);
  rootEl.setAttribute("data-dynamic-tint", enabled ? "on" : "off");
  rootEl.setAttribute("data-emotion", tokens.emotion);
  rootEl.setAttribute("data-time-period", tokens.timePeriod);

  rootEl.style.setProperty("--ambient-tint-primary", tokens.ambientPrimary);
  rootEl.style.setProperty("--ambient-tint-secondary", tokens.ambientSecondary);
  rootEl.style.setProperty("--ambient-border-tint", tokens.borderTint);
  rootEl.style.setProperty("--avatar-ring-color", tokens.avatarRing);
  rootEl.style.setProperty("--avatar-glow-color", tokens.avatarGlow);

  return tokens;
}
