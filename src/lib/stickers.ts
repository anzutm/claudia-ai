interface StickerMeta {
  caption: string;
  svg: string;
}

const STICKER_CATALOG: Record<string, StickerMeta> = {
  cheer: {
    caption: "Semangat terus!",
    svg: `<svg viewBox="0 0 96 96" class="sticker-svg" aria-hidden="true">
      <circle cx="48" cy="50" r="34" fill="#262626" stroke="var(--accent)" stroke-width="2"/>
      <path d="M22 44c2-18 14-27 26-27s24 9 26 27c-4-7-10-10-15-9-4 1-7 4-11 4s-7-3-11-4c-5-1-11 2-15 9Z" fill="#e6eaf8"/>
      <circle cx="48" cy="52" r="20" fill="#fde6da"/>
      <path d="M27 48c1-15 11-23 21-23s20 8 21 23c-5-5-12-7-21-7s-16 2-21 7Z" fill="#dfe4f6"/>
      <ellipse cx="40" cy="52" rx="3" ry="4" fill="#4f8ef7"/>
      <ellipse cx="56" cy="52" rx="3" ry="4" fill="#4f8ef7"/>
      <circle cx="41" cy="50.5" r="1.1" fill="#ffffff"/>
      <circle cx="57" cy="50.5" r="1.1" fill="#ffffff"/>
      <ellipse cx="34" cy="57" rx="3.5" ry="2" fill="#f7a8b8" opacity="0.7"/>
      <ellipse cx="62" cy="57" rx="3.5" ry="2" fill="#f7a8b8" opacity="0.7"/>
      <path d="M43 59q5 5 10 0" fill="none" stroke="#9e5a52" stroke-width="2" stroke-linecap="round"/>
      <path d="M75 24l2 5 5 2-5 2-2 5-2-5-5-2 5-2 2-5Z" fill="var(--mood-text)"/>
      <circle cx="21" cy="30" r="2.5" fill="var(--online-text)"/>
    </svg>`,
  },
  smug: {
    caption: "Heh, jago kan?",
    svg: `<svg viewBox="0 0 96 96" class="sticker-svg" aria-hidden="true">
      <circle cx="48" cy="50" r="34" fill="#262626" stroke="var(--mood-text)" stroke-width="2"/>
      <circle cx="48" cy="52" r="20" fill="#fde6da"/>
      <path d="M26 48c2-16 12-24 22-24s20 8 22 24c-6-6-13-8-22-8s-16 2-22 8Z" fill="#dfe4f6"/>
      <path d="M36 51h7" stroke="#394c7a" stroke-width="2.2" stroke-linecap="round"/>
      <ellipse cx="56" cy="52" rx="3.2" ry="3.5" fill="#4f8ef7"/>
      <circle cx="57" cy="50.8" r="1" fill="#ffffff"/>
      <path d="M43 59c3 2.5 7 2 11-1" fill="none" stroke="#9e5a52" stroke-width="2" stroke-linecap="round"/>
      <path d="M72 28l6-3M73 34l6 1" stroke="var(--mood-text)" stroke-width="2" stroke-linecap="round"/>
    </svg>`,
  },
  shy: {
    caption: "Uhuk... makasih.",
    svg: `<svg viewBox="0 0 96 96" class="sticker-svg" aria-hidden="true">
      <circle cx="48" cy="50" r="34" fill="#262626" stroke="#f7a8b8" stroke-width="2"/>
      <circle cx="48" cy="52" r="20" fill="#fde6da"/>
      <path d="M26 48c2-16 12-24 22-24s20 8 22 24c-6-6-13-8-22-8s-16 2-22 8Z" fill="#dfe4f6"/>
      <path d="M37 51q3-2.5 6 0M53 51q3-2.5 6 0" fill="none" stroke="#394c7a" stroke-width="2" stroke-linecap="round"/>
      <ellipse cx="35" cy="56" rx="4.5" ry="2.4" fill="#f792a6" opacity="0.85"/>
      <ellipse cx="61" cy="56" rx="4.5" ry="2.4" fill="#f792a6" opacity="0.85"/>
      <path d="M45 60q3 2 6 0" fill="none" stroke="#9e5a52" stroke-width="1.8" stroke-linecap="round"/>
    </svg>`,
  },
  sleepy: {
    caption: "Hoaaam... udah malam.",
    svg: `<svg viewBox="0 0 96 96" class="sticker-svg" aria-hidden="true">
      <circle cx="48" cy="50" r="34" fill="#262626" stroke="var(--accent)" stroke-width="2"/>
      <circle cx="48" cy="53" r="20" fill="#fde6da"/>
      <path d="M26 49c2-16 12-24 22-24s20 8 22 24c-6-6-13-8-22-8s-16 2-22 8Z" fill="#dfe4f6"/>
      <path d="M36 53q4 2.5 8 0M52 53q4 2.5 8 0" fill="none" stroke="#394c7a" stroke-width="2" stroke-linecap="round"/>
      <circle cx="48" cy="61" r="2.2" fill="#d98c84"/>
      <text x="66" y="31" fill="var(--accent)" font-size="11" font-weight="700">z</text>
      <text x="74" y="24" fill="var(--mood-text)" font-size="9" font-weight="700">z</text>
    </svg>`,
  },
  thinking: {
    caption: "Hmm, bentar ya...",
    svg: `<svg viewBox="0 0 96 96" class="sticker-svg" aria-hidden="true">
      <circle cx="48" cy="50" r="34" fill="#262626" stroke="var(--online-text)" stroke-width="2"/>
      <circle cx="48" cy="52" r="20" fill="#fde6da"/>
      <path d="M26 48c2-16 12-24 22-24s20 8 22 24c-6-6-13-8-22-8s-16 2-22 8Z" fill="#dfe4f6"/>
      <ellipse cx="40" cy="51" rx="2.8" ry="3.5" fill="#4f8ef7"/>
      <ellipse cx="56" cy="51" rx="2.8" ry="3.5" fill="#4f8ef7"/>
      <circle cx="41" cy="49.5" r="1" fill="#ffffff"/>
      <circle cx="57" cy="49.5" r="1" fill="#ffffff"/>
      <path d="M44 60h7" stroke="#9e5a52" stroke-width="2" stroke-linecap="round"/>
      <circle cx="72" cy="28" r="4" fill="var(--online-text)" opacity="0.85"/>
      <circle cx="66" cy="36" r="2.2" fill="var(--online-text)" opacity="0.75"/>
    </svg>`,
  },
  pat: {
    caption: "Puk-puk~ istirahat dulu.",
    svg: `<svg viewBox="0 0 96 96" class="sticker-svg" aria-hidden="true">
      <circle cx="48" cy="50" r="34" fill="#262626" stroke="var(--online-text)" stroke-width="2"/>
      <circle cx="48" cy="53" r="20" fill="#fde6da"/>
      <path d="M26 49c2-16 12-24 22-24s20 8 22 24c-6-6-13-8-22-8s-16 2-22 8Z" fill="#dfe4f6"/>
      <path d="M36 53q4-3 8 0M52 53q4-3 8 0" fill="none" stroke="#394c7a" stroke-width="2" stroke-linecap="round"/>
      <ellipse cx="34" cy="57" rx="3.8" ry="2.1" fill="#f7a8b8" opacity="0.8"/>
      <ellipse cx="62" cy="57" rx="3.8" ry="2.1" fill="#f7a8b8" opacity="0.8"/>
      <path d="M44 60q4 3.5 8 0" fill="none" stroke="#9e5a52" stroke-width="2" stroke-linecap="round"/>
      <path d="M34 25c4-4 10-4 14 0 4-4 10-4 14 0" fill="none" stroke="var(--mood-text)" stroke-width="2.2" stroke-linecap="round"/>
    </svg>`,
  },
};

export function buildStickerElement(rawId: string): HTMLElement | null {
  const id = rawId.trim().toLowerCase();
  const meta = STICKER_CATALOG[id];
  if (!meta) return null;

  const box = document.createElement("div");
  box.className = "sticker-bubble";

  const mediaWrap = document.createElement("div");
  mediaWrap.className = "sticker-media";

  const img = document.createElement("img");
  img.className = "sticker-img";
  img.alt = `Stiker Claudia (${id})`;

  const svgHost = document.createElement("div");
  svgHost.className = "sticker-svg-host is-hidden";
  svgHost.innerHTML = meta.svg;

  const STICKER_TO_AVATAR: Record<string, string> = {
    cheer: "happy",
    smug: "smug",
    shy: "happy",
    sleepy: "neutral",
    thinking: "thinking",
    pat: "happy",
  };
  const fallbackEmotion = STICKER_TO_AVATAR[id] ?? "neutral";
  const candidates = [
    `/stickers/${encodeURIComponent(id)}.png`,
    `/stickers/${encodeURIComponent(id)}.webp`,
    `/avatar/claudia-${fallbackEmotion}.png`,
  ];

  let idx = 0;
  img.addEventListener("error", () => {
    idx += 1;
    if (idx < candidates.length) {
      img.src = candidates[idx];
      return;
    }
    img.classList.add("is-hidden");
    svgHost.classList.remove("is-hidden");
  });

  img.src = candidates[0];

  const caption = document.createElement("span");
  caption.className = "sticker-caption";
  caption.textContent = meta.caption;

  mediaWrap.append(img, svgHost);
  box.append(mediaWrap, caption);
  return box;
}
