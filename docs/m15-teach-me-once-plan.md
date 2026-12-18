# M15 — Teach Me Once

**Four-step extension approved, implemented and closed · 18 December 2026.** Verified under [AGENTS.md](../AGENTS.md). Skills now support one to four ordered steps. Hyprland workspace integration is deferred. M13 and [M14](m14-intelligent-investigation-plan.md) stay closed.

## Four-step extension

### Four ordered actions and safe app launching

Teach a work session in main chat. The example assumes both apps are installed and permitted.

> **You** — /teach coding Buka Visual Studio Code lalu buka Firefox lalu aktifkan mode fokus 25 menit lalu pasang timer 25 menit
>
> **Review** — coding
> 1. Open Visual Studio Code (`code.desktop`)
> 2. Open Firefox (`firefox.desktop`)
> 3. Enable Focus Mode for 25 min
> 4. Start a 25 min timer
>
> **Save skill** · **Discard**

Saving launches nothing. Later, `/run coding` shows all four steps, the exact app names and desktop IDs, and the existing timer replacement warning. Require an explicit **Open once** selection for each listed app before **Run once** becomes available. Selecting an app only records consent for the pending review. **Cancel** discards all selections. A run starts after final confirmation. Warn that apps may reuse an existing session or access the network themselves.

### Contract and authority

1. **Keep the order fixed.** Accept 1–4 steps in total. Allow multiple distinct apps, at most one Focus Mode step and one regular timer or Pomodoro start. Keep the existing argument limits. Reject duplicate desktop IDs even through different aliases, extra fields, conflicting timers and a fifth step as a whole. Never trim a workflow to fit. The two-step example below remains valid.
2. **Use the user's words for launches.** For routines containing launches, ask for one action per line or clauses separated by `then` or `lalu`. Parse each explicit launch clause locally with [app_intent and validate_chat_action](../src-tauri/src/actions/validator.rs). Each must name exactly one installed app. Reject questions, negations, ambiguous clauses, paths, URLs, flags, arguments and close requests. If parsing fails, show a concrete rewrite. Never synthesize an open command from model output or treat `/run coding` as direct app intent.
3. **Keep app identity local.** Build each `launch_app` step in Rust from the validated clause with a null value. Keep its position. For mixed routines, send only the remaining numbered instructions and the small focus/timer contract to the selected model once. Require one valid answer per remaining position in order. Reject omissions, extra steps or any model-produced launch. All-launch routines need zero calls. Preserve the existing free-form teaching path for routines without app launches. Never send an installed-app inventory, resolved IDs, workspace data or receipts to the model.
4. **Resolve exactly.** Reuse the [XDG index and policy](../src-tauri/src/actions/app_index.rs). Require a unique exact app name, desktop ID, ID stem or explicit user alias with an exact destination. Reject fuzzy, keyword and executable-only matches and missing or ambiguous aliases. Check local actions are enabled and apply the existing block checks to the requested name and resolved entry. A standing grant cannot skip review. Do not change ordinary chat permissions or add a general execution tool.
5. **Pin what was reviewed.** Keep the [SQLite table and review lifecycle](../src-tauri/src/commands/skills/mod.rs). Continue reading version 1 with its original limits. Write extended definitions as version 2, with ordered typed steps. For each launch store the normalized app reference, display name, desktop ID and a local fingerprint of the effective launcher location and file contents. Store no raw instruction, command line, script, secret or permission. Unsupported versions remain listable and deletable. Never upgrade or retarget a saved routine silently.
6. **Recheck before effects.** Resolve at draft, save, run preview and whole-run preflight. Check the effective XDG entry afresh immediately before each launch, including precedence overrides. The two-minute index cache alone cannot authorize a launch. Reject missing, hidden, changed, blocked or redirected entries and ask the user to review a newly taught definition. A preflight failure runs zero steps. Bind each per-app consent to the immutable review ID and step index in Rust. Require all consents at final confirmation and consume them once. Keep the ten-minute expiry, session/provider binding, reset and permission checks. Accept no frontend-supplied executable or replacement target.
7. **Dispatch serially.** Extend the closed skill dispatcher with the validated launch variant and reuse [LaunchedApps::open](../src-tauri/src/actions/launcher.rs) through GIO. Pass no user arguments. Report “launch request sent” on acknowledgement. Window readiness, ownership, and placement are separate facts. Preserve existing window tracking and close restrictions. On failure or uncertain delivery stop, show each prior result and mark remaining steps skipped. Never retry, close an app to roll back, or resume on restart.

**Resource budget.** Keep manual provider selection, Stop, the shared turn guard and the [provider boundaries](#chat-and-provider-boundary) below. No inference for review, list, save, delete, replay or idle. Ollama stays at 4K by default with one local slot and about 2 GB AI VRAM on the 4 GB GPU. Preserve Gemini's API limits and 1,024-token output cap. Do no background indexing or extra window polling. Apps consume their own resources. Show all targets before launch so the user can decline a heavy session.

### Hyprland feasibility

**Defer workspace writes from the four-step release.** Read-only checks on the installed Hyprland 0.57.2 returned numeric IDs from `activeworkspace` and `workspaces`. Claudia already has a [bounded hyprctl helper](../src-tauri/src/overlay.rs). Hyprland documents [workspace focus](https://wiki.hypr.land/0.57.0/configuring/core/dispatchers/) and [synchronous hyprctl calls](https://wiki.hypr.land/0.57.0/configuring/core/advanced-configuration/using-hyprctl/). No workspace was switched. A browser can hand off to an existing process, so focusing a workspace cannot guarantee app placement.

If separately approved, limit a first trial to one explicit **Focus existing workspace N** step counting toward four. Require a positive numeric ID present on the current Hyprland instance and separate one-time consent. Recheck availability before any effects. If already active, report a no-op. Otherwise use a fixed backend operation with only the validated integer, then verify the active ID once. Fail closed on unsupported sessions, missing targets, timeout or mismatch. No arbitrary Lua, shell input, workspace creation, window moves, placement promises, persistent monitoring or automatic switch back. Ordinary skills must still run on X11 and other desktops.

### Extension verification record · 18 December 2026

All seven gates passed. TypeScript, the production build, Cargo check, Clippy with warnings denied and whitespace checks were clean. Vitest passed **21 tests** and Rust passed **147 tests**. The two existing launcher tests for isolated Hyprland sessions with Zenity and Chromium stayed ignored.

[Backend tests](../src-tauri/src/commands/skills/tests.rs) used temporary desktop entries, SQLite, a fresh review store, local HTTP fixtures for both adapters and a recording dispatcher. The GIO tests covered ordinary direct launch and rejection of a stale fingerprint at handoff. Acknowledgement does not guarantee a new window. [Frontend tests](../src/components/skills.test.ts) checked separate launch consent. Both four-step cards fit the 420×640 Chromium preview.

- [x] Test version 1 compatibility and version 2 round trips, including restart, changed model, offline replay and deletion. Cover one through four ordered steps and reject five, duplicates, conflicting timers and model-injected apps.
- [x] Use synthetic XDG entries to test aliases, ambiguous names, paths, flags, missing apps, changed launcher contents, overrides and revoked permissions. Verify zero dispatch on invalid preflight or missing consent, including expired, forged and double-clicked decisions.
- [x] Test Indonesian and English teaching with both provider adapters. Count zero requests for launch-only routines and replay, at most one for mixed teaching. Verify the payload excludes local launch details. Check all four steps and consent controls remain readable and reachable at 420×640.
- [x] Record ordered dispatch with fakes, including handoff, step-three failure, uncertain delivery, policy changes and skipped steps. Recheck ordinary direct launch and verified close. Run all seven project gates. Any future workspace trial requires isolated Hyprland checks and an unsupported-desktop case.

### Live Gemini and offline verification · 18 December 2026

Passed in the native Claudia webview with isolated storage and a virtual Wayland session. The manually selected `gemini-3.5-flash-lite` handled one Indonesian mixed teaching request. Saving, undoing approval and cancelling caused no desktop effects. The original configuration stayed unchanged. Ollama was skipped.

- After restart with only loopback networking and no API key, `/skills` listed the saved routine. Replay launched Zenity, activated Focus Mode for 15 minutes, launched a test app that wrote a marker and set a 12-minute local reminder in that order. Lucid was unavailable by design. The test checked reminder creation, not delivery.
- An English four-app routine was taught and run offline. Each app required **Open once** before **Run once**. The receipts matched the requested order and all four markers appeared. Both routines ran with zero model requests. A fresh run required fresh approval.
- The backend rejected incomplete, mismatched and reused approvals. Changing the third launcher after review blocked the entire run before the first launch. Duplicate apps, paths, flags, close requests, partial names, missing apps and a fifth action were rejected. The fifth-action error gave generic app syntax guidance without naming the four-step limit.

## Original MVP · What the user gets

The sections below record the original version 1 contract and verification. The [four-step extension](#four-step-extension) supersedes its two-step limit and app exclusion for new routines with launches.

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

The approved MVP supports **one or two local actions** covering focus sessions, regular timers and Lucid Pomodoro. These already have bounded inputs and visible effects. Keep app launch behind its existing direct-intent checks. Exclude clipboard, files, URLs, web search, downloads, media toggles and every other action. No scripts, nested skills, variables, delayed steps, schedules, implicit triggers, imports, sharing, model-generated permissions or changes to repository skills.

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

## Implementation order

1. Write failing parser and contract tests, then add the strict Rust step types, validator adapter and SQLite migration with round-trip tests.
2. Add explicit chat routing, one provider call and the Rust review lifecycle. Test with stub providers, an in-memory database and a recording dispatcher before connecting real actions.
3. Wire the guarded runner and local management operations through [Tauri registration](../src-tauri/src/lib.rs), typed IPC and [main chat](../src/main.ts). Reuse existing card styles and disable consumed controls. Leave module names, layout details and helper extraction to the implementer.

## Original MVP acceptance checklist

- [x] Synthetic English and Indonesian teaching fixtures produce the same reviewed routine through both provider adapters. Verify call counts, minimal payload, Stop, provider failure and no automatic switching. Listing and replay work offline after restart without loading a model.
- [x] Save and discard have zero desktop effects. Confirm restart persistence, duplicate rejection, delete and reteach, migration over existing data, and safe handling of unknown versions.
- [x] Reject forbidden or third actions, bad shapes, conflicting timers, out-of-range durations, disabled actions, stale or forged approvals, changed rows and double clicks. Show a valid but unwanted second step and verify discard leaves no row or effect. Verify plain chat, Peek, existing approvals, M13 limits and M14 investigation still behave as before.
- [x] Verify ordered execution once, cancellation before dispatch, policy change between steps, missing Lucid binary, partial failure and uncertain timeout with fakes. Assert one fallback reminder when the process cannot start and zero on timeout. Confirm no automatic continuation. Check the 420×640 preview shows every value before approval.
- [x] Run all [project gates](../AGENTS.md) and record results before closure. Use synthetic inputs and avoid changing the user's provider, permissions or live timers during verification.

```sh
npx tsc --noEmit
npm test
npm run build
cargo check --manifest-path src-tauri/Cargo.toml
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml
git diff --check
```

## Verification record · 18 December 2026

All seven gates passed. TypeScript, the production build, Cargo check, Clippy with warnings denied and whitespace checks were clean. Vitest passed 20 tests in nine files. Rust passed 139 tests. Two existing launcher tests were ignored by design because they require isolated Hyprland sessions with Zenity or Chromium.

- [Workflow tests](../src-tauri/src/commands/skills/tests.rs) used synthetic English and Indonesian instructions with the Gemini and Ollama-compatible adapters against loopback HTTP fixtures. Each teaching request contained one instruction and the contract. The skill name stayed local. The tests covered cancellation, provider errors, malformed output, approval expiry and replay, duplicate names, policy changes and partial execution.
- In-memory SQLite retained definitions when the review state was recreated and the simulated provider changed. Listing and replay used no inference. A recording dispatcher checked order and effects. [Timer tests](../src-tauri/src/actions/mod.rs) checked one local reminder on failure to start Lucid and none on uncertain delivery.
- [Card tests](../src/components/skills.test.ts) and [chat cancellation](../src/skills-chat.test.ts) covered inert rendering, explicit confirmation, duplicate clicks and Stop. Both two-step review cards fit a 420×640 headless Chromium viewport with the application components and styles.
- These checks used synthetic responses and simulated desktop effects. They do not measure live model accuracy, hardware usage or native WebKitGTK rendering. No live provider selection, grants or timers were changed.
