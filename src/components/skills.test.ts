import { it, expect, vi } from "vitest";
import { createComposer } from "./composer";
import { createChatFeed } from "./chat-feed";
import type { SkillCard, SkillDecision } from "../lib/ipc";

function feed() {
  return createChatFeed({
    onReplySelect: vi.fn(), onOpenApiKey: vi.fn(), onRetry: vi.fn(),
    onResumeRead: vi.fn(), onConfirmAction: vi.fn(), onRejectAction: vi.fn(),
  });
}
const preview: SkillCard = {
  kind: "review", launches: [], approved: [], id: "opaque", name: "study", choice: "save",
  instruction: "<img src='secret'> Focus for 25 minutes",
  steps: ["Focus 25 min", "Timer 30 min"],
};

it("discloses the selected teaching provider before sending and blocks attached instructions", () => {
  const onSend = vi.fn();
  const composer = createComposer({ onSend, onProfile: vi.fn(), onCaptureScreenshot: vi.fn(), onAttachClipboard: vi.fn() });
  const input = composer.element.querySelector("textarea")!;
  composer.setTeachingProvider("gemini", "gemini-2.5-flash");
  input.value = "/teach study Enable focus";
  input.dispatchEvent(new Event("input"));
  expect(composer.element.textContent).toContain("gemini-2.5-flash");
  expect(composer.element.textContent).toContain("Gemini receives");
  composer.setTeachingProvider("openai_compat","qwen2.5:3b");
  expect(composer.element.textContent).toContain("qwen2.5:3b");
  expect(composer.element.textContent).not.toContain("Gemini receives");
  composer.setReplyTarget({ id: "old", sender: "user", snippet: "private" });
  composer.element.querySelector<HTMLButtonElement>(".composer-send")!.click();
  expect(onSend).not.toHaveBeenCalled();
  expect(input.value).toContain("study");
});

it("renders the entire proposal as inert text and accepts a single bound decision", async () => {
  const chat = feed();
  const requests: SkillDecision[] = [];
  chat.appendSkill(preview, async decision => {
    requests.push(decision);
    return { kind:"result", lines:["Saved locally"] };
  });
  const panel = chat.element;
  expect(panel.querySelector("img")).toBeNull();
  expect(panel.textContent).toContain("<img");
  expect(panel.textContent).toMatch(/Focus 25 min.*Timer 30 min/s);
  const button = [...panel.querySelectorAll("button")].find(b => b.textContent==="Save skill")!;
  button.click();
  button.click();
  await vi.waitFor(() => expect(panel.textContent).toContain("Saved locally"));
  expect(requests).toEqual([{id:"opaque",choice:"save"}]);
  expect(panel.textContent).not.toContain("secret");
});

it("replaces a stale review with a warning and requires explicit delete review", async () => {
  const chat=feed();
  const decide=vi.fn(async ():Promise<SkillCard>=>({kind:"review",launches:[],approved:[],id:"delete-token",choice:"delete",name:"study",steps:["Timer 25"],instruction:null}));
  chat.appendSkill({...preview,choice:"run",instruction:null},decide);
  expect(chat.element.textContent).toContain("Run once");
  expect(chat.element.textContent).toContain("reset");
  chat.appendSkill({kind:"list",entries:[{id:"row",name:"study",steps:["Timer 25"]}]},decide);
  expect(chat.element.textContent).not.toContain("Run once");
  const button = [...chat.element.querySelectorAll("button")].find(b=>b.textContent==="Delete")!;
  button.click();
  await vi.waitFor(()=>expect(chat.element.textContent).toContain("Confirm delete"));
  expect(decide).toHaveBeenCalledExactlyOnceWith({deleteId:"row"});
});

it("requires separate consent for the exact launch steps before a four-step run", async () => {
  const chat = feed();
  const card: SkillCard = {
    kind: "review", id: "run-1", name: "work", choice: "run", instruction: null,
    steps: ["Open Alpha (alpha.desktop)", "Enable Focus Mode for 25 min", "Open Beta (beta.desktop)", "Timer 25 min"],
    launches: [0, 2], approved: [],
  };
  const requests: SkillDecision[] = [];
  chat.appendSkill(card, async decision => {
    requests.push(decision);
    if ("step" in decision) {
      card.approved = [...card.approved, decision.step];
      return card;
    }
    return { kind: "result", lines: ["Requests sent"] };
  });
  const button = (text: string) => [...chat.element.querySelectorAll("button")].find(b => b.textContent === text)!;
  expect(button("Run once").disabled).toBe(true);
  expect(chat.element.textContent).toContain("network");
  expect(chat.element.textContent).toMatch(/alpha.desktop.*25 min.*beta.desktop.*25 min/s);
  button("Open once").click();
  await vi.waitFor(() => expect(button("Undo")).toBeDefined());
  expect(button("Run once").disabled).toBe(true);
  button("Open once").click();
  await vi.waitFor(() => expect(button("Run once").disabled).toBe(false));
  button("Run once").click();
  expect(requests).toEqual([
    {id:"run-1",step:0,selected:true}, {id:"run-1",step:2,selected:true}, {id:"run-1",choice:"run"},
  ]);
});
