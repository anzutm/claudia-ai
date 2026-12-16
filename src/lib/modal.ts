export function bindModalDismissal(backdrop: HTMLDialogElement, close: () => void): void {
  backdrop.addEventListener("cancel", (event) => {
    event.preventDefault();
    close();
  });
  backdrop.addEventListener("click", (event) => {
    if (event.target === backdrop) close();
  });
}
