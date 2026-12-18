import type { SkillCard, SkillDecision } from "../lib/ipc";

export function skillVerb(text: string) {
  return /^\/(teach|run|skills)(?=\s|$)/u.exec(text.trimStart())?.[1];
}

export type DecideSkill = (decision: SkillDecision) => Promise<SkillCard>;

export function renderSkill(card: SkillCard, decide: DecideSkill, scroll: () => void) {
  const panel = document.createElement("div");
  panel.className = "action-card skill-card";
  const line = (value: string) => {
    const p = document.createElement("p");
    p.className = "action-card-reason";
    p.textContent = value;
    panel.append(p);
    return p;
  };
  const showSteps = (steps: string[]) => steps.forEach((step, i) => line(`${i + 1}. ${step}`));
  const launches = card.kind === "review" ? card.launches : [];
  const approved = card.kind === "review" ? card.approved : [];
  const actions = (...choices: [string, SkillDecision][]) => {
    const footer = document.createElement("div");
    footer.className = "action-card-actions";
    for (const [label, decision] of choices) {
      const button = document.createElement("button");
      button.type = "button";
      button.className = "pill-btn";
      if ("choice" in decision && ["save", "run"].includes(decision.choice)) {
        button.classList.add("pill-btn-accent");
      }
      if ("choice" in decision && decision.choice === "run") {
        button.disabled = launches.some(i => !approved.includes(i));
      }
      if ("step" in decision && card.kind === "review") {
        button.setAttribute("aria-label", `${label} · ${card.steps[decision.step]}`);
      }
      button.textContent = label;
      button.onclick = async () => {
        if (button.disabled) return;
        panel.querySelectorAll("button").forEach(b => { b.disabled = true; });
        try {
          const next = await decide(decision);
          panel.replaceWith(renderSkill(next, decide, scroll));
        } catch (error) {
          panel.replaceChildren();
          line(error instanceof Error ? error.message : String(error));
        }
        scroll();
      };
      footer.append(button);
    }
    panel.append(footer);
    return footer;
  };
  if (card.kind === "result") {
    panel.setAttribute("role", "status");
    card.lines.forEach(line);
  } else if (card.kind === "list") {
    line("Local skills · /teach study Focus for 25 minutes · /run study");
    line("Up to four steps. Use then or lalu between steps, e.g. open Firefox then focus for 25 minutes.");
    if (!card.entries.length) line("No skills saved yet.");
    for (const entry of card.entries) {
      line(entry.name);
      showSteps(entry.steps);
      actions(["Delete", { deleteId: entry.id }]);
    }
  } else {
    const { choice, id } = card;
    line(card.name);
    if (card.instruction) line(card.instruction);
    card.steps.forEach((step, i) => {
      const text = line(`${i + 1}. ${step}`);
      if (choice === "run" && launches.includes(i)) {
        const selected = approved.includes(i);
        const row = actions([selected ? "Undo" : "Open once", { id, step: i, selected: !selected }]);
        row.classList.add("skill-launch");
        row.prepend(text);
      }
    });
    if (launches.length) line("Apps may reuse an existing session or access the network.");
    const info = {
      save: "Save locally without running. Check every step before saving.",
      run: launches.length === card.steps.length
        ? "Run once sends the selected launch requests in order."
        : "Steps start in order and may reset an existing focus period or timer.",
      delete: "Delete this definition? Running timers will continue.",
    };
    line(info[choice]);
    const labels = { save: "Save skill", run: "Run once", delete: "Confirm delete" };
    actions([choice === "save" ? "Discard" : "Cancel", { id, choice: "cancel" }],
      [labels[choice], { id, choice }]);
  }
  return panel;
}
