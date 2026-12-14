export interface SpriteStageController {
  element: HTMLElement;
  setExpression: (expression: string) => void;
}

export function createSpriteStage(initialExpression = "neutral"): SpriteStageController {
  const stage = document.createElement("section");
  stage.className = "sprite-stage";
  stage.setAttribute("aria-label", "Claudia sprite stage");

  const img = document.createElement("img");
  img.className = "sprite-image is-hidden";
  img.alt = `Claudia (${initialExpression})`;

  const fallback = document.createElement("div");
  fallback.className = "sprite-fallback";

  const monogram = document.createElement("div");
  monogram.className = "sprite-monogram";
  monogram.textContent = "CD";
  monogram.setAttribute("aria-hidden", "true");

  const fallbackMeta = document.createElement("div");
  fallbackMeta.className = "sprite-fallback-meta";

  const fallbackName = document.createElement("span");
  fallbackName.className = "sprite-fallback-name";
  fallbackName.textContent = "Dia Viekone";

  const fallbackHint = document.createElement("span");
  fallbackHint.className = "sprite-fallback-hint";
  fallbackHint.textContent = "Sprite standby";

  fallbackMeta.append(fallbackName, fallbackHint);
  fallback.append(monogram, fallbackMeta);

  const badge = document.createElement("span");
  badge.className = "expression-badge";
  badge.textContent = initialExpression;

  const loadSprite = (expression: string) => {
    badge.textContent = expression;
    img.alt = `Claudia (${expression})`;
    img.src = `/sprites/${encodeURIComponent(expression)}.png`;
  };

  img.addEventListener("load", () => {
    img.classList.remove("is-hidden");
    fallback.classList.add("is-hidden");
  });

  img.addEventListener("error", () => {
    img.classList.add("is-hidden");
    fallback.classList.remove("is-hidden");
  });

  stage.append(img, fallback, badge);
  loadSprite(initialExpression);

  return {
    element: stage,
    setExpression(expression: string) {
      loadSprite(expression);
    },
  };
}
