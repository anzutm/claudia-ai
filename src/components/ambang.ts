import { normalizeEmotion, type ClaudiaEmotion } from "../lib/theme-engine";

const paths = {
  search: "M17.5 10.5a7 7 0 1 1-14 0 7 7 0 1 1 14 0ZM16 16l5 5",
  memory: "M3 4h5q4 0 4 3 0-3 4-3h5v15h-5q-4 0-4 2 0-2-4-2H3zM12 7v14",
  sidebar: "M5 4h14q2 0 2 2v12q0 2-2 2H5q-2 0-2-2V6q0-2 2-2ZM9 4v16",
  stars: "M10 3Q11 11 18 12Q11 13 10 21Q9 13 2 12Q9 11 10 3ZM19 2v6m-3-3h6",
  more: "M5 12h.4M12 12h.4M19 12h.4",
  monitor: "M5 4h14q2 0 2 2v9q0 2-2 2H5q-2 0-2-2V6q0-2 2-2ZM12 17v4m-4 0h8",
  plus: "M12 4v16M4 12h16",
  send: "M12 20V4m-7 7 7-7 7 7",
  stop: "M7.5 7.5h9v9h-9Z",
  reply: "M10 6l-7 6 7 6v-4q8 0 11 5-1-10-11-10Z",
  close: "M6 6l12 12M6 18 18 6",
  expand: "M9 4H4v5M15 4h5v5M4 15v5h5m6 0h5v-5",
  settings: "M3 6h5m4 0h9M8 4v4m-5 4h11m4 0h3m-7-2v4M3 18h6m4 0h8M9 16v4",
  model: "M12 2l9 5v10l-9 5-9-5V7zM3 7l9 5 9-5M12 12v10",
};

export function icon(name: keyof typeof paths): string {
  return `<svg aria-hidden="true" width="19" height="19" viewBox="0 0 24 24" fill="none" stroke="currentColor"
    stroke-width="${name === "more" ? 3.2 : 1.7}" stroke-linecap="round" stroke-linejoin="round"><path d="${paths[name]}"/></svg>`;
}

// Avatars are pre-resized to 256px WebP; keep progressive downscaling only
// if an oversized custom image (>256px) is ever loaded.
const poses = new Map<ClaudiaEmotion, Promise<HTMLCanvasElement | null>>();
async function rasterize(mood: ClaudiaEmotion) {
  const img = new Image();
  img.decoding = "async";
  img.src = `/avatar/claudia-${mood}.webp`;
  try {
    await img.decode();
    if (img.naturalWidth <= 256 && img.naturalHeight <= 256) {
      const canvas = document.createElement("canvas");
      canvas.width = img.naturalWidth || 256;
      canvas.height = img.naturalHeight || 256;
      const ctx = canvas.getContext("2d");
      if (!ctx) return null;
      ctx.drawImage(img, 0, 0, canvas.width, canvas.height);
      return canvas;
    }
    let source: HTMLImageElement | HTMLCanvasElement = img;
    for (const size of [768, 384, 256]) {
      const canvas = document.createElement("canvas");
      canvas.width = canvas.height = size;
      const ctx = canvas.getContext("2d");
      if (!ctx) return null;
      ctx.imageSmoothingQuality = "high";
      ctx.drawImage(source, 0, 0, size, size);
      source = canvas;
    }
    return source instanceof HTMLCanvasElement ? source : null;
  } catch {
    return null;
  }
}

export function createPortrait(host: HTMLElement) {
  host.classList.add("portrait");
  const layers = document.createElement("span");
  layers.className = "poses";
  layers.textContent = "C";
  layers.setAttribute("aria-hidden", "true");
  const sill = document.createElement("span");
  sill.className = "sill";
  host.append(layers, sill);
  let requested: ClaudiaEmotion | undefined;
  const setExpression = async (raw: string) => {
    const mood = normalizeEmotion(raw);
    if (requested === mood) return;
    requested = mood;
    let frame = layers.querySelector<HTMLCanvasElement>("." + mood);
    if (!frame) {
      const pending = poses.get(mood) ?? rasterize(mood);
      poses.set(mood, pending);
      const source = await pending;
      if (requested !== mood || layers.querySelector("." + mood)) return;
      if (!source) {
        if (mood !== "neutral") void setExpression("neutral");
        else layers.textContent = "C";
        return;
      }
      frame = document.createElement("canvas");
      frame.width = frame.height = source.width;
      frame.className = mood;
      const ctx = frame.getContext("2d");
      if (!ctx) return;
      ctx.drawImage(source, 0, 0);
      if (!layers.childElementCount) layers.textContent = "";
      layers.append(frame);
    }
    layers.querySelector(".visible")?.classList.remove("visible");
    frame.classList.add("visible");
  };
  void setExpression("neutral");
  return setExpression;
}

export function bindPopup(trigger: HTMLButtonElement, popup: HTMLElement) {
  const setOpen = (open: boolean) => {
    popup.hidden = !open;
    trigger.setAttribute("aria-expanded", String(open));
    if (open) popup.querySelector<HTMLButtonElement>("button:not(:disabled)")?.focus();
  };
  setOpen(false);
  trigger.addEventListener("click", () => setOpen(Boolean(popup.hidden)));
  popup.addEventListener("click", (event) => {
    if (event.target instanceof Element && event.target.closest("button")) setOpen(false);
  });
  for (const type of ["pointerdown", "focusin"]) {
    document.addEventListener(type, (event) => {
      const target = event.target;
      if (!popup.hidden && target instanceof Node && !popup.contains(target) && !trigger.contains(target)) {
        setOpen(false);
      }
    });
  }
  document.addEventListener("keydown", (event) => {
    if (event.key === "Escape" && !popup.hidden) {
      event.stopPropagation();
      setOpen(false);
      trigger.focus();
    }
  });
}
