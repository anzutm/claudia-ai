function appendSafeLink(container: HTMLElement, label: string, rawUrl: string): void {
  if (!/^https?:\/\//i.test(rawUrl)) {
    container.append(document.createTextNode(label));
    return;
  }
  const anchor = document.createElement("a");
  anchor.className = "msg-link";
  anchor.href = rawUrl;
  anchor.target = "_blank";
  anchor.rel = "noopener noreferrer";
  anchor.textContent = label;
  container.append(anchor);
}

function appendInlineFormattedText(container: HTMLElement, text: string): void {
  const tokenPattern =
    /`([^`\n]+)`|\[([^\]\n]+)\]\((https?:\/\/[^\s)]+)\)|(https?:\/\/[^\s<>()]+)|\*\*([^*\n]+)\*\*|\*([^*\n]+)\*/g;
  let lastIndex = 0;
  let match: RegExpExecArray | null;

  while ((match = tokenPattern.exec(text)) !== null) {
    if (match.index > lastIndex) {
      container.append(document.createTextNode(text.slice(lastIndex, match.index)));
    }

    if (match[1] !== undefined) {
      const code = document.createElement("code");
      code.className = "msg-inline-code";
      code.textContent = match[1];
      container.append(code);
    } else if (match[2] !== undefined && match[3] !== undefined) {
      appendSafeLink(container, match[2], match[3]);
    } else if (match[4] !== undefined) {
      const raw = match[4];
      const cleaned = raw.replace(/[.,!?;:]+$/, "");
      const trailing = raw.slice(cleaned.length);
      appendSafeLink(container, cleaned, cleaned);
      if (trailing) {
        container.append(document.createTextNode(trailing));
      }
    } else if (match[5] !== undefined) {
      const strong = document.createElement("strong");
      strong.textContent = match[5];
      container.append(strong);
    } else if (match[6] !== undefined) {
      const em = document.createElement("em");
      em.textContent = match[6];
      container.append(em);
    }

    lastIndex = tokenPattern.lastIndex;
  }

  if (lastIndex < text.length) {
    container.append(document.createTextNode(text.slice(lastIndex)));
  }
}

function appendRichTextBlock(container: HTMLElement, rawText: string): void {
  const lines = rawText.split("\n");
  let plainLines: string[] = [];
  let listEl: HTMLUListElement | null = null;

  const flushPlain = () => {
    if (plainLines.length === 0) return;
    const textSpan = document.createElement("span");
    textSpan.className = "msg-text-segment";
    appendInlineFormattedText(textSpan, plainLines.join("\n"));
    container.append(textSpan);
    plainLines = [];
  };

  for (const line of lines) {
    const bulletMatch = /^\s*[-*]\s+(.+)$/.exec(line);
    if (bulletMatch) {
      flushPlain();
      if (!listEl) {
        listEl = document.createElement("ul");
        listEl.className = "msg-list";
        container.append(listEl);
      }
      const li = document.createElement("li");
      appendInlineFormattedText(li, bulletMatch[1]);
      listEl.append(li);
    } else {
      listEl = null;
      plainLines.push(line);
    }
  }

  flushPlain();
}

export function renderSafeMessageContent(container: HTMLElement, content: string): void {
  container.replaceChildren();

  const fencePattern = /```([a-zA-Z0-9_-]*)\n?([\s\S]*?)```/g;
  let lastIndex = 0;
  let match: RegExpExecArray | null;

  while ((match = fencePattern.exec(content)) !== null) {
    const before = content.slice(lastIndex, match.index).replace(/\n+$/, "");
    if (before.length > 0) {
      appendRichTextBlock(container, before);
    }

    const pre = document.createElement("pre");
    pre.className = "msg-code-block";

    const codeText = match[2].replace(/^\n+|\n+$/g, "");
    const lang = match[1]?.trim();

    const header = document.createElement("div");
    header.className = "msg-code-header";

    const langBadge = document.createElement("span");
    langBadge.className = "msg-code-lang";
    langBadge.textContent = lang || "code";

    const copyBtn = document.createElement("button");
    copyBtn.type = "button";
    copyBtn.className = "msg-code-copy";
    copyBtn.textContent = "Copy";
    copyBtn.setAttribute("aria-label", "Copy code");
    let resetTimer: number | null = null;
    copyBtn.addEventListener("click", () => {
      void navigator.clipboard?.writeText(codeText).then(() => {
        copyBtn.textContent = "Copied";
        copyBtn.classList.add("is-copied");
        if (resetTimer !== null) window.clearTimeout(resetTimer);
        resetTimer = window.setTimeout(() => {
          copyBtn.textContent = "Copy";
          copyBtn.classList.remove("is-copied");
          resetTimer = null;
        }, 1500);
      }).catch(() => {});
    });

    header.append(langBadge, copyBtn);
    pre.append(header);

    const code = document.createElement("code");
    code.textContent = codeText;
    pre.append(code);
    container.append(pre);

    lastIndex = fencePattern.lastIndex;
  }

  const remaining = content.slice(lastIndex).replace(/^\n+/, "");
  if (remaining.length > 0 || container.childNodes.length === 0) {
    appendRichTextBlock(container, remaining);
  }
}
