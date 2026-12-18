# M15 — Teach Me Once

**Proposed for review · 18 December 2026.** Implementation awaits approval under [AGENTS.md](../AGENTS.md). M13 and [M14](m14-intelligent-investigation-plan.md) stay closed.

## What the user gets

Teach a named routine in ordinary language once. Review the exact actions Claudia understood, save them locally, then run the same steps by name even when the model is offline. No retraining, repeated planning or model selection changes.

> **You** — /teach study Aktifkan mode fokus selama 25 menit lalu pasang timer 25 menit.
>
> **Claudia** — **study** · 1. Enable Focus Mode for 25 min. 2. Start a 25 min timer. Both start now when run, in that order. Saving will only store this routine on this device.
>
> **Save skill** · **Discard**
>
> **Later** — /run study
>
> **Claudia** — **study** · 1. Enable Focus Mode for 25 min. 2. Start a 25 min timer. This may reset an existing focus period or timer. A local reminder is used if Lucid is unavailable.
>
> **Run once** · **Cancel**
>
> **Result** — Focus Mode enabled for 25 min. Lucid timer started for 25 min.

Illustrative success path. Show the actual timer backend reported by the action. The second step starts after the first command returns, without waiting for the focus period to end.

## Approaches and scope

| Approach | Trade-off |
| --- | --- |
| **Fixed steps and values, selected by the user** | Review exactly what will repeat. A different duration needs a separately taught routine. |
| Adjustable duration on invocation | Fewer saved variants, but introduces parameter binding, range checks and a different preview on each run. Defer. |

The remaining choices are MVP proposals. Start with **one or two local actions** covering focus sessions, regular timers and Lucid Pomodoro. These already have bounded inputs and visible effects. Keep app launch behind its existing direct-intent checks. Exclude clipboard, files, URLs, web search, downloads, media toggles and every other action. No scripts, nested skills, variables, delayed steps, schedules, implicit triggers, imports, sharing, model-generated permissions or changes to repository skills.

## Chat and provider boundary

- Recognize exact leading tokens `/teach`, `/run` and `/skills` on user input in [main chat](../src/main.ts). Route through a typed skill command returning a transient card, since ordinary chat expects persisted messages. Rust parses the input independently. Reserve those tokens in [send_message](../src-tauri/src/commands/chat.rs) before shortcuts or context collection to prevent fallthrough. Reject quotes, attachments, clipboard input, Peek and malformed reserved commands locally. Show syntax and an example in the empty `/skills` view.
- `/teach <name> <instruction>` takes a single ASCII name matching `[a-z][a-z0-9_-]{0,31}` after lowercasing and 1–500 trimmed characters of instruction. Check name availability and local actions enabled before inference. Keep the name in Rust. Show the active provider/model in the composer and indicate that Gemini receives the instruction when selected.
- Use the [M14 single JSON generation pattern](../src-tauri/src/commands/investigation.rs) with `CHAT_TURN`, Stop and the existing provider timeout. Send only the instruction and compact step contract. No persona, history, memory, ambient data, other routines or tool results. One foreground request at most. Cancellation, malformed output or provider failure ends the attempt without saving, retrying or switching provider.
- **Ollama** uses the selected local model, existing admission checks, 4,096-token default, one inference slot and ~2 GB AI VRAM target with desktop headroom on the 4 GB GPU. **Gemini** uses the manually selected API model, its context limits and existing 1,024-token output cap. No Ollama startup, GPU checks or local slot for Gemini. No inference during idle, review, saving, listing, deletion or replay.
- `/run <name>` accepts only an exact normalized name. `/run study 45` returns usage. Missing names suggest `/skills`. That local list shows names and ordered steps, with confirmed **Delete** per entry. Deletion removes the definition only. To change a definition, delete and teach again. No silent overwrite or fuzzy execution.

## One small contract

Ask for the entire ordered proposal or `{"steps":[]}` if any requested part is ambiguous, unsupported or missing a required value. Example response for **study** follows.

```json
{"steps":[{"action":"set_focus_mode","target":"on","value":"25"},{"action":"set_timer","target":"Timer","value":"25"}]}
```

| Existing action | Exact target | Exact value | What review must show |
| --- | --- | --- | --- |
| `set_focus_mode` | `"on"` | Decimal string, 1–240 minutes | Enable Focus Mode and its duration |
| `set_timer` | `"Timer"` | Decimal string, 1–240 minutes | Regular timer duration and local reminder fallback |
| `pomodoro_control` | `"start"` | JSON null | Start Lucid Pomodoro using Lucid's current settings. No promised duration or fallback |

Use a constant timer label because the [existing fallback](../src-tauri/src/actions/mod.rs) can put it in chat history. Reject custom labels. Allow each action once and at most one timer or Pomodoro start. Preserve order. Reject missing or extra fields, aliases, noncanonical numbers, unknown actions and invalid combinations as a whole. Example guidance for a 300-minute request is “Use a duration from 1 to 240 minutes and teach again.” Never clamp, drop a step or repair by calling a model.

Rust maps each accepted step to the existing [ToolRequest](../src-tauri/src/llm/mod.rs) with a local reason, runs [validate_tool_request](../src-tauri/src/actions/validator.rs) and checks the resulting variant and arguments match exactly. Build previews from those values. The user checks intent by comparing the original instruction with the draft. A valid but unrequested timer or an omitted step can reach review. Make every step visible and allow discard and rephrasing. No second model judge or new model-callable tool.

## Storage, approval and execution

1. **Draft.** Keep one pending review in Rust memory following the [single-use pattern](../src-tauri/src/commands/read_turn.rs). Bind a random opaque ID to purpose, name, immutable steps, [ApprovalContext](../src-tauri/src/actions/mod.rs) and a ten-minute expiry. Bind existing rows by ID too. Discard stale generation results if the session or provider context changed. A new review replaces the old one. Reset, cancellation, expiry and restart invalidate pending decisions.
2. **Save.** Only **Save skill** revalidates and inserts a reviewed definition through [SQLite migrations](../src-tauri/src/db/mod.rs) and parameterized queries. One table `user_skills(id, name UNIQUE, schema_version, steps_json)` with a fresh UUID primary key per insert. Definitions survive chat reset and model changes. Fail closed on unknown versions or corrupt steps and still allow deletion. Keep the teaching text, cards and receipts out of persistent chat, logs, memory and provider prompts after teaching. Store no grants, credentials or raw model output.
3. **Authorize.** Use [typed IPC](../src/lib/ipc.ts) and a small [inline card](../src/components/chat-feed.ts) rendering inert text. The decision endpoint accepts only review ID and a matching choice. Consume once under the shared turn guard. Reject stale context, wrong purpose, changed rows or replayed IDs. Keep workflow IDs separate from ordinary action confirmation. Saving grants no execution rights. **Run once** explicitly authorizes all displayed steps for this invocation, even when an ordinary action has a standing grant. Never create or change such grants. Listing and confirmed deletion remain available when local actions are disabled.
4. **Run.** Reload and preflight the entire workflow before dispatch. Before each step recheck context, current action settings and validation. Stop on any mismatch. Reuse the [validated action dispatcher](../src-tauri/src/actions/mod.rs) sequentially, once per approved step, with no database lock across awaits. Warn about timer replacement before approval. Do not probe or stop existing timers.
5. **Report.** Append one local result per step in order. Mark completed, failed, uncertain on an ambiguous timeout, or skipped. Stop at the first problem. If focus succeeds but Lucid Pomodoro fails, say focus remains enabled and suggest checking Lucid before another run. No rollback, automatic retry or crash recovery execution. A restart loses the transient receipt and leaves any already applied effects to the underlying tools.

**Timer edge case.** Today a regular timer schedules a local reminder on any Lucid error. For workflows, share the existing timer helper and distinguish failure to start the IPC process from a command that may have reached Lucid. Only the former permits the local reminder. On timeout or unconfirmed delivery, report “Timer may have started. Check Lucid before trying again.” Skip remaining steps and schedule no second reminder. Carry this distinction as a Rust outcome before formatting errors. Preserve ordinary chat's existing fallback.

## Implementation order after approval

1. Write failing parser and contract tests, then add the strict Rust step types, validator adapter and SQLite migration with round-trip tests.
2. Add explicit chat routing, one provider call and the Rust review lifecycle. Test with stub providers, an in-memory database and a recording dispatcher before connecting real actions.
3. Wire the guarded runner and local management operations through [Tauri registration](../src-tauri/src/lib.rs), typed IPC and [main chat](../src/main.ts). Reuse existing card styles and disable consumed controls. Leave module names, layout details and helper extraction to the implementer.

## Acceptance checklist

- [ ] Synthetic English and Indonesian teaching fixtures produce the same reviewed routine through both provider adapters. Verify call counts, minimal payload, Stop, provider failure and no automatic switching. Listing and replay work offline after restart without loading a model.
- [ ] Save and discard have zero desktop effects. Confirm restart persistence, duplicate rejection, delete and reteach, migration over existing data, and safe handling of unknown versions.
- [ ] Reject forbidden or third actions, bad shapes, conflicting timers, out-of-range durations, disabled actions, stale or forged approvals, changed rows and double clicks. Show a valid but unwanted second step and verify discard leaves no row or effect. Verify plain chat, Peek, existing approvals, M13 limits and M14 investigation still behave as before.
- [ ] Verify ordered execution once, cancellation before dispatch, policy change between steps, missing Lucid binary, partial failure and uncertain timeout with fakes. Assert one fallback reminder when the process cannot start and zero on timeout. Confirm no automatic continuation. Check the 420×640 preview shows every value before approval.
- [ ] Run all [project gates](../AGENTS.md) and record results before closure. Use synthetic inputs and avoid changing the user's provider, permissions or live timers during verification.

```sh
npx tsc --noEmit
npm test
npm run build
cargo check --manifest-path src-tauri/Cargo.toml
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml
git diff --check
```
