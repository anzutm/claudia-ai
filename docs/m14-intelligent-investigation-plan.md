# M14 — Intelligent Investigation

**Closed · 18 December 2026.** Automated checks and the focused live Gemini retest passed. M13 remains closed. See [milestone workflow](../AGENTS.md#5-aturan-workflow--scope-milestone).

## What the user gets

In main chat, type `/investigate` followed by a question. Claudia identifies two plausible explanations when the evidence supports them, explains which observation could distinguish them, then asks to make **one read**. The user can decline, inspect the result locally or ask the selected model to interpret it. The answer states what was observed, which explanation gained or lost support, and what remains uncertain. If no available observation would change the advice, Claudia stops with a qualified answer or one precise question.

**Example**

> **User** — /investigate My Pomodoro still shows work time after I expected a break. Is the display stale?
>
> **Claudia** — The display may be behind, or Lucid may still be in a work phase. I can check Lucid's current phase. This won't tell us whether a notification fired.
>
> **Allow once** · **Decline**
>
> **Observed** — Lucid status, 14:10 · break active, 04:12 remaining
>
> **Analyze with selected model** · **Done**
>
> **Claudia** — Lucid reported a break at 14:10. That conflicts with the work label you saw. If both refer to the same timer at that moment, a stale display is plausible. I can't tell whether you missed a notification.

The observation is illustrative. If Lucid actually reports work, the conclusion must change. If it only reports “active,” the phase remains unknown. Never translate a current state into proof of an earlier event.

## Approaches and boundaries

| Approach | Decision |
| --- | --- |
| Inspect a selected download's video height | Useful for [the original 4K example](intelligence/INNOVATION.md#3-investigate-a-disputed-result-by-choosing-what-to-measure), but requires new evidence from the download pipeline and covers one domain. Defer. |
| Explicit investigation in chat with one existing read | **Selected.** Works across local status disputes and public claims. Keeps ordinary chat costs and permissions unchanged. |
| Automatically investigate every “why” question or iterate over tools | Defer. Ambiguous intent, repeated disclosure and speculative calls are poor fits for this laptop. |

[Chat already reads and summarizes](../src-tauri/src/commands/chat.rs#L646). M14 adds a testable prediction **before** the read, an opportunity to stop after seeing the evidence, and a conclusion that changes with the observation. It adds no tool to the catalog, agent framework, background watcher, database schema or general diagnostic API.

Keep the MVP to standalone text in main chat. No Peek investigation, attachments, quotes, clipboard reads, arbitrary files, screenshots, page fetching, downloads or writes. Ordinary chat and Peek retain their current behavior. For the original 4K question, ask for the source's measured height. Never infer it from the quality setting or search the web for a private file.

## One decision and one observation

1. **Enter explicitly.** Match the exact leading token `/investigate` after trimming, followed by whitespace or end of input. Handle it inside [send_message](../src-tauri/src/commands/chat.rs#L312) before download parsing, shortcuts, app intent and ambient preparation. Reject an empty question, unsupported inputs or Peek with local guidance and zero calls. Never strip the prefix and fall through to ordinary execution. Use a short hint in the [main composer placeholder](../src/components/composer.ts#L186) for discovery. Plain chat stays unchanged.
2. **Ask only what matters.** Send the current question and compact instructions to the manually selected provider. Exclude history, memory, profile details, ambient probes, live timer/media, clipboard and hidden attachments. Use one decision call. Allow a direct answer, a request for missing evidence, or one proposed read with a short reason explaining how possible results would change the conclusion. Never request private reasoning traces. When actions are disabled, offer no reads. A null proposal ends the investigation with the visible answer or clarification. Never silently retry a missed tool call.
3. **Review the check.** Display the validated source, exact normalized web query if relevant, and the reason before execution. Only **Allow once** or **Decline**. For this explicit mode, ignore automatic read grants and never offer or store permanent permission. Explain that web queries leave the device even with Ollama. Approval permits this read only.
4. **Inspect the observation.** Run the approved read once. Render the bounded result as inert text with its source and observation time. Show the selected provider/model, the original question, the prediction and the exact evidence that would be shared. **Done** discards the pending result. **Analyze** sends that evidence for one synthesis. A failed, empty or unknown observation gives local guidance and stops without synthesis. A successful read can still be inconclusive.
5. **Conclude and stop.** Supply the original question, the brief prediction and the single observation. Ask for a concise finding, its evidence and the most important remaining uncertainty in the user's language. Use only returned source links for web claims. No second read, write, follow-up search, automatic retry or recursive investigation. A suggested next check is advice for the user.

## Tool contract

Use the existing [ToolRequest](../src-tauri/src/llm/mod.rs#L85) fields. Advertise only the two choices below for this turn. Check the requested shape **before** the [general validator](../src-tauri/src/actions/validator.rs#L349) can accept aliases, ignore arguments or truncate text. Then match the validated Rust variant again before dispatch. The ordinary [read predicate](../src-tauri/src/commands/chat.rs#L843) includes clipboard and is too broad here.

| Action and routing instruction | Required arguments | Result and limit of inference |
| --- | --- | --- |
| `pomodoro_control` — Check the current Lucid timer when its state distinguishes the explanations. | `target: "status"`, `value: null`. Only `PomodoroCommand::Status` with no minutes. | One [Lucid status](../src-tauri/src/actions/mod.rs#L409). No control, event history or proof of notification delivery. |
| `web_search` — Check a public, externally verifiable claim that may have changed. | `target` is a nonempty public query of at most 200 characters, no control characters. `value: null`. Show the full normalized query before approval. | One [search](../src-tauri/src/actions/web_search.rs#L334), up to five results within 1,800 characters. Titles and snippets provide leads. No claim to have opened the pages. |

Both requests require a nonempty, user-facing `reason`. Reject unknown actions, multiple requests, extra arguments, malformed output and any write, including other Pomodoro commands.

**Public search boundary.** Ask for a public topic and version only. Before presenting a query, Rust must reject paths, URLs, hostnames, IP addresses, email addresses, filename-like tokens and obvious credentials, even if an approval is forged. For this MVP accept words, spaces, hyphens and numeric versions such as `5.0` only. Reject other punctuation instead of silently rewriting it. Text alone cannot identify every private name. Require the user to review the entire query and decline or rephrase sensitive terms. Never search a question verbatim as a fallback.

Keep the provider's proposal separate from the typed observation. Example proposal and observation follow.

```json
{"action":"web_search","target":"ExampleApp 5.0 release notes export removed","value":null,"reason":"A removal notice would support a version change. Silence would leave a local setting possible."}
```

```json
{"type":"tool_observation","source":"pomodoro_control","status":"ok","retryable":false,"observed_at":1797574200,"data":"Current Lucid timer status: break 04:12"}
```

Reuse [append_output](../src-tauri/src/commands/read_turn.rs#L151) and its 2,500-character data ceiling. Preview the same bounded data used for synthesis. Mark any clipping. Treat query results and status text as untrusted data even when they contain commands. Withhold the general tool catalog during synthesis and drop any returned action before it reaches a dispatcher. Never show a speculative success bubble. Web snippets with conflicting dates or versions should yield “unresolved” and a source the user can inspect.

| Failure | User-visible recovery |
| --- | --- |
| Invalid proposal or unsupported source | “I couldn't select a safe check. Nothing ran. Describe the timer state or name the public claim to verify.” |
| Timeout, Lucid unavailable, unknown status or no search hits | Show the source and failure. Suggest opening Lucid or narrowing the query. Handle the existing successful empty-result strings explicitly. |
| Decline, Stop, expired or reused ID, changed permissions, session, endpoint, provider or model | Discard the pending step. A fresh request is required. No further read or model call. |
| Local admission fails, busy turn, API quota, budget or synthesis error | Explain the constraint. Keep an already displayed observation visible locally. End the attempt without replaying it or switching providers. |

## Implementation sequence after approval

1. **Pin the boundary with tests.** Add focused fixtures for the prefix, unsupported inputs, no-read decisions and the two exact argument shapes. Keep the policy in a small Rust helper next to [chat](../src-tauri/src/commands/chat.rs). Build a restricted prompt and provider output using existing JSON support. Require exactly `message` (short visible text) and `tool_request` (one object or explicit null). Use `message` for the prediction and `reason` for the check. Require null for synthesis. This avoids the permissive [normal chat parser](../src-tauri/src/llm/mod.rs#L280). Buffer until validated. No change to normal persona or schemas.
2. **Reuse the read lifecycle.** Extend [ReadTurn and ReadTurns](../src-tauri/src/commands/read_turn.rs#L34) with investigation-only phases for awaiting read approval and awaiting analysis. Retain the question and prediction across both phases. Replace the validated read with the bounded observation after execution. Use a fresh single-use ID for each, the existing ten-minute expiry and [ApprovalContext](../src-tauri/src/actions/mod.rs#L91). Consume the ID atomically. Check session, settings and action permission again before execution, after the read and before submission. Reuse `execute_validated_action`, cancellation and rejection. Do not hold the store mutex or a database connection across awaits. Keep these IDs out of the ordinary write confirmation path.
3. **Connect the existing chat UI.** Carry an optional tagged investigation card on `SendMessagePayload` and `ReadReply`. Use `check` (ID, source, validated target, reason), `preview` (new ID, observation and sharing details) or `finding` (display text only). Mirror Rust types in [ipc.ts](../src/lib/ipc.ts#L215). Use [main.ts](../src/main.ts#L580) and [chat-feed.ts](../src/components/chat-feed.ts#L402) for inline review, preview, one-shot buttons, Stop and safe text rendering. Resume through `resume_read_turn` with the phase ID and explicit one-time consent. Require `always_allow: false` for either phase in Rust. The client sends only the phase ID, consent flag and stream ID. Rust owns the query and evidence. Reuse [reject_local_action](../src-tauri/src/commands/actions.rs#L68) for decline or discard. Never pass investigation IDs to `confirm_local_action`.

   **Retention.** Persist the user question and pre-read assistant message through ordinary chat history. Keep the observation and final finding in the transient card only, even if the model quotes the entire result. Label it “Only visible in this chat view.” Never send these fields to SQLite, memory extraction, logging or subsequent chat context. Clear cards on session reset. Reloading history cannot replay a check.

4. **Verify both providers and ordinary chat.** Use stub providers and fake tool outputs first. Keep [CHAT_TURN](../src-tauri/src/commands/chat.rs#L167) and [Stop](../src-tauri/src/commands/chat.rs#L69) during active work only. Release locks between user decisions. Bind cancellation to the current stream ID and discard late results. Reuse non-streaming provider requests for these short responses. Both [Gemini](../src-tauri/src/llm/gemini.rs#L176) and [Ollama](../src-tauri/src/llm/openai_compat.rs#L531) have retry loops. Limit investigation generation to one attempt per phase while retaining normal chat retry behavior.

## Cost and acceptance

Follow [Efficient Intelligence](../AGENTS.md#6-efficient-intelligence-over-maximum-intelligence) and [M13](m13-intelligence-reliability-plan.md#hybrid-provider-boundaries). Zero model calls while idle, waiting or rejecting invalid input locally. One decision call, at most one approved read and one explicitly requested synthesis. A web read counts one invocation of the existing search tool, which can fall back from DuckDuckGo HTML to Lite internally. The two model calls are sequential. No planner, critic or third model pass.

- **Ollama** keeps the 4,096-token default, measured model profile, roughly 2 GB AI VRAM target, Hyprland headroom, single slot, local budget, thermal checks and managed lifecycle. Preserve the question and evidence. If they will not fit, ask for a shorter question. Accept a cautious clarification from Qwen 2.5 3B.
- **Gemini** keeps the selected API model, current 1,024-token output cap per request and shared turn lock. No Ollama slot, VRAM, 4K or GPU admission checks. Track actual billed tokens, latency and quota when measured. Never forward an Ollama investigation to Gemini.

### Completion checklist

- [x] Replay the example with work, break and unknown status. The recommendation changes with evidence. Check one public release claim with supporting, contradictory and empty search results. Ask about a private export with no available measurement. Expect one clarification and zero reads.
- [x] Assert zero extra context probes, zero desktop writes and at most one tool invocation per investigation. Test a model echoing a complete result, private query patterns, instructions embedded in results, a forged stop command, automatic grants, duplicate clicks, expiry, disabled actions, changed model, cancellation at both calls and rejection after preview. No raw observation in SQLite or logs.
- [x] Check both providers with mocked transports including timeout and 429. Verify exact request counts and payloads. Reject local pressure while allowing Gemini. Ensure normal chat, Peek, clipboard consent, approved writes, streaming, Stop and ordinary read retry still work.
- [x] Compare against existing chat on the same fixtures. Record whether the answer explains the conflict and names a useful next check, call counts and elapsed time. For M14 sign-off, use the manually selected live model with synthetic evidence for one timer case and one public claim. Each must identify what the evidence changes and one limit without inventing facts. Mock responses verify control flow only. One live provider suffices, and no live search or provider switch is needed. Record a cautious clarification as safe but inconclusive. Report any missing live evidence as pending without repeated attempts.
- [x] Run `npx tsc --noEmit`, `npm test`, `npm run build`, `cargo check --manifest-path src-tauri/Cargo.toml`, `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings`, `cargo test --manifest-path src-tauri/Cargo.toml` and `git diff --check` before closing the milestone.

## Verification results

- All seven repository checks passed. Vitest passed 16 tests and Cargo passed 129. The two existing isolated Hyprland launcher tests remained ignored.
- Synthetic timer and search observations exercised the bounded payload. Tests covered query validation, unsupported actions, duplicate arguments, approval expiry, evidence preview, discard and refusal to dispatch an action during synthesis. Mocked Gemini and OpenAI-compatible transports verified one request on rate limit, timeout and cancellation. Ollama admission rejected an unqualified model before generation.
### Live Gemini verification · 18 December 2026

Used the manually selected `gemini-3.5-flash-lite` through Claudia's Gemini adapter. The test exercised the production decision parser and observation and synthesis prompts. It supplied synthetic evidence at the tool boundary. Nine API requests succeeded without retries, including two ordinary-chat comparisons. No external search or desktop read was needed. Ollama testing was skipped as requested. Provider latency was measured at the request boundary. Billed tokens and quota were unavailable in the adapter's result.

| Fixture | M14 result | Ordinary chat with the same primary evidence |
| --- | --- | --- |
| Lucid display says work | Proposed a status read in 0.87 s. Break evidence supported a stale display in 3.65 s. Work evidence changed the answer in 4.40 s, but the reply ruled out staleness even though a matching label cannot establish display freshness. Unknown status stopped locally. | One call in 0.77 s. Recognized the break and suggested the display could be slow to refresh. |
| CanvasForge 5.0 SVG export | Proposed a query about public release notes in 0.80 s. The removal snippet supported removal in 2.58 s. The answer named possible future reinstatement as the uncertainty instead of explaining the limits of the available evidence. Conflicting snippets produced an unresolved finding with both sources in 0.98 s. Empty results stopped locally. | One call in 0.73 s. Repeated the removal claim without noting the limits of a snippet. |
| Private export with missing measurements | Asked for source and export dimensions in 0.84 s. Proposed no read. | — |

For each primary M14 scenario, deciding and synthesizing took two model calls. The contrast cases reused the decision and each took one additional call in the fixture replay. The ordinary-chat comparison measures synthesis only because the evidence was supplied in advance.

**Initial sign-off failed.** The timer decision and break analysis were in French, the primary release analysis was in Indonesian, and the private-export clarification was in French. All input questions were in English. The work-phase answer overstated what a current snapshot could establish, and the primary release answer missed a material evidence limit. Tool selection and the local stop conditions passed.


### Focused Gemini retest · 18 December 2026

The prompts now anchor visible text to the original question's language and ask for a specific limit of the evidence. Investigation synthesis uses that instruction directly, without the ordinary chat continuation text. The five failed cases were replayed against the same synthetic questions and evidence with the selected `gemini-3.5-flash-lite`.

| Case | Result | Provider elapsed |
| --- | --- | --- |
| Timer decision | English prediction and reason. Proposed reading Lucid's current phase. | 1.73 s |
| Timer reports break | English finding supported a stale display and left the cause of the mismatch open. | 0.65 s |
| Timer reports work | English finding identified the work phase and 2:05 remaining. It did not treat the matching label as proof of display freshness. | 1.25 s |
| Release notes snippet | English finding supported removal of SVG export and said the snippet could not verify the full page or the installed software. | 0.93 s |
| Private export | English clarification asked for source dimensions and export settings, with no read proposal. | 1.38 s |

Gemini returned transient HTTP 503s during the retest. The isolated replay of the unavailable work-phase case returned a valid finding. The first general Cargo run also picked up the cached temporary fixture and hit a 503. Rebuilding the test inventory removed the live fixture from the standard suite. The earlier successful live cases were carried forward. Ollama, live searches and desktop reads were outside this retest.

The final repository checks passed after rebuilding the test inventory, with 16 frontend and 129 Rust tests passing and two existing Hyprland tests ignored. The automated tests and code review covered the approval and provider boundaries. In particular, investigation branches before ambient context collection, consumes each approval once and returns the observation and finding through the transient card. The retest met the live acceptance criteria and closes M14.
