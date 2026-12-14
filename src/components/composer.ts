export interface ComposerController {
  element: HTMLElement;
  focus: () => void;
}

export function createComposer(onSend: (text: string) => void): ComposerController {
  const form = document.createElement("form");
  form.className = "composer";

  const textarea = document.createElement("textarea");
  textarea.className = "composer-input";
  textarea.rows = 1;
  textarea.placeholder = "Message Claudia… (Enter to send)";
  textarea.setAttribute("aria-label", "Message input");

  const sendBtn = document.createElement("button");
  sendBtn.type = "submit";
  sendBtn.className = "composer-send";
  sendBtn.textContent = "Send";
  sendBtn.disabled = true;

  const syncLayout = () => {
    textarea.style.height = "auto";
    textarea.style.height = `${Math.min(textarea.scrollHeight, 96)}px`;
    sendBtn.disabled = textarea.value.trim().length === 0;
  };

  const submitMessage = () => {
    const text = textarea.value.trim();
    if (!text) return;

    onSend(text);
    textarea.value = "";
    syncLayout();
    textarea.focus();
  };

  textarea.addEventListener("input", syncLayout);

  textarea.addEventListener("keydown", (event) => {
    if (event.key === "Enter" && !event.shiftKey) {
      event.preventDefault();
      submitMessage();
    }
  });

  form.addEventListener("submit", (event) => {
    event.preventDefault();
    submitMessage();
  });

  form.append(textarea, sendBtn);

  return {
    element: form,
    focus() {
      textarea.focus();
    },
  };
}
