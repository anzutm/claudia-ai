function appendInlineFormattedText(container: HTMLElement, text: string): void {
  const inlineCodePattern = /`([^`\n]+)`/g;
  let lastIndex = 0;
  let match: RegExpExecArray | null;

  while ((match = inlineCodePattern.exec(text)) !== null) {
    if (match.index > lastIndex) {
      container.append(document.createTextNode(text.slice(lastIndex, match.index)));
    }
    const code = document.createElement("code");
    code.className = "msg-inline-code";
    code.textContent = match[1];
    container.append(code);
    lastIndex = inlineCodePattern.lastIndex;
  }

  if (lastIndex < text.length) {
    container.append(document.createTextNode(text.slice(lastIndex)));
  }
}

export function renderSafeMessageContent(container: HTMLElement, content: string): void {
  container.replaceChildren();

  const fencePattern = /```([a-zA-Z0-9_-]*)\n?([\s\S]*?)```/g;
  let lastIndex = 0;
  let match: RegExpExecArray | null;

  while ((match = fencePattern.exec(content)) !== null) {
    const before = content.slice(lastIndex, match.index);
    if (before.length > 0) {
      const textSpan = document.createElement("span");
      textSpan.className = "msg-text-segment";
      appendInlineFormattedText(textSpan, before.replace(/\n+$/, ""));
      container.append(textSpan);
    }

    const pre = document.createElement("pre");
    pre.className = "msg-code-block";

    const lang = match[1]?.trim();
    if (lang) {
      const langBadge = document.createElement("span");
      langBadge.className = "msg-code-lang";
      langBadge.textContent = lang;
      pre.append(langBadge);
    }

    const code = document.createElement("code");
    code.textContent = match[2].replace(/^\n+|\n+$/g, "");
    pre.append(code);
    container.append(pre);

    lastIndex = fencePattern.lastIndex;
  }

  const remaining = content.slice(lastIndex);
  if (remaining.length > 0 || container.childNodes.length === 0) {
    const textSpan = document.createElement("span");
    textSpan.className = "msg-text-segment";
    appendInlineFormattedText(textSpan, remaining.replace(/^\n+/, ""));
    container.append(textSpan);
  }
}
