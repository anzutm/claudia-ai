# M13 — Intelligence and inference reliability

**Status:** Complete with known limitations. The [architecture audit](intelligence/AUDIT.md) defines the P0 and P1 scope. Existing local M12 edits were part of the baseline.

## Hybrid provider boundaries

Claudia supports on-device Ollama inference and remote inference through the Google Gemini API. The user selects both the provider and model in Settings. A missing or unqualified local model is reported to the user. There is no automatic model substitution, provider fallback, or cloud escalation.

| Scope | M13 policy |
| --- | --- |
| **Local Ollama** | Default to 4,096-token context, aim for about 2 GB of model VRAM, and preserve desktop headroom on the 4 GB GPU. Use one local inference slot and apply the measured profile, context budget, VRAM and temperature admission checks, and managed-daemon lifecycle rules. |
| **Google Gemini API** | Use the selected API model's context, capabilities, and service limits. Keep prompts and calls proportionate to the task, with attention to latency, cost, and quota. The local 4K budget, VRAM qualification, GPU telemetry, and Ollama's inference slot do not govern Gemini requests. |
| **Both providers** | Keep the existing foreground turn lock for chat and manual memory commands. Inference is user initiated. Idle work starts no LLM calls, and proactive notifications use templates. Preserve cancellation and applicable approval checks. |

Chat history, memory, and summaries are stored in local SQLite. Gemini receives the request context needed for the user-initiated task under the existing privacy settings and consent boundaries. Clipboard consent and explicit attachments retain their separate controls. Selecting Gemini does not authorize unrelated desktop data or background requests. Local Ollama conversations are not automatically forwarded to Gemini.

## Original implementation order

1. **P0 — Local inference and model choice.** Keep a missing configured model visible and require a deliberate selection to replace it. Add a small local admission policy shared by foreground and background callers. Use one foreground-priority slot, defer or cancel maintenance under contention and thermal pressure, and use deterministic high-temperature and high-RAM notices. Retry deferred unload for the Claudia-managed server after active work drains. For shared Ollama, report headroom and ownership limits. Qualify the exact model digest, quantization, backend version and context budget against total device usage on the 4 GB machine. Report an unqualified profile or an oversized request before admission. Take no automatic action to replace the model or change providers.
2. **P0 — Context budgets.** Apply the selected local profile's budget to Ollama requests, including read approval, synthesis, retry, and manual maintenance. For Gemini, pack relevant context within the selected API model's capabilities. Reserve output and framing space, preserve the request and explicit evidence first, keep whole recent turns, and then pack relevant facts and optional desktop data. Request narrower evidence when it cannot fit. Keep persona stable and expose compact action definitions when needed. Measure context and reply usage before changing caps or claiming cache savings.
3. **P0 — Summary coverage.** Read the oldest uncovered rows in a bounded contiguous batch. Advance the cursor only for the sent range after a successful write, guarded by session and prior-cursor checks. Use the effective packed history boundary and pull one bounded original excerpt when an evicted decision is relevant and summary maintenance has not caught up.
4. **P1 — SQLite memory.** Add scoped project and entity aliases and admit useful secondary matches within the prompt budget. Record fact provenance and supersession, support deletion across versions and indexes, and persist extraction progress. Resolve clear matches deterministically and batch ambiguity into at most one optional classification request after measuring precision. Reuse bounded history search. Consider CPU semantic reranking only if fixtures demonstrate a residual gap and the thermal budget allows it.
5. **P1 — Tool reliability.** Derive action descriptions, argument schemas, validation, and permission metadata from one Rust registry. Use actionable typed outcomes and send bounded typed observations to synthesis, with action dispatch disabled there. Bind approvals to validated arguments, provider, endpoint, model, session, and applicable consent. Keep clipboard consent independent. Carry cancellation through read execution and synthesis where supported. Evaluate deterministic handling of unambiguous low-cost operations with existing validators and approvals.

## Verification

- Before each fix, add a focused regression test and reproduce the failing behavior against the baseline. Use stub providers for scheduling, cancellation, and action safety. Include a long initial turn, quoted follow-up after eviction, 40-row summary backlog, corrections and deletion, loss of model selection, model change while approval is pending, revoked consent, interrupted synthesis, and thermal pressure during chat.
- Replay representative cold and warm requests with the same manually selected and qualified local model. Capture total and resident model VRAM, context use, time to first bubble, stop-to-idle latency, inference calls, CPU offload, temperature, and per-scenario quality. Include vision only if the selected profile supports it. Missing hardware measurements must be reported as such.
- After each P0/P1 increment, run the relevant focused tests. Before calling the milestone complete, run TypeScript checking, npm tests and build, Cargo check, Clippy with warnings denied, Cargo tests, and `git diff --check`. Preserve existing worktree changes.

## Baseline and Ollama profile

The baseline was the local M12 worktree based on `0b81084`. Before implementation, the frontend had 13 passing tests and Rust had 106 passing and two Hyprland integration tests ignored. TypeScript, the frontend build, and `git diff --check` passed. The idle GTX 1650 reported 4,096 MiB total, 44 MiB in use, and 50.59 °C. Ollama was not listening and Gemini was the selected provider. These are idle observations.

Local Ollama admission requires an explicit measured configuration in `~/.config/claudia/config.toml`. Choose the model normally in Settings before adding its profile. Claudia invalidates the profile when the model or endpoint changes. Reload Claudia after editing the profile.

| Field under `[openai_compat.local_profile]` | Value |
| --- | --- |
| `model_digest` | Exact digest of the manually selected model in Ollama's installed-model inventory |
| `quantization` | Exact quantization label from the same inventory |
| `ollama_version` | Version reported by the local server |
| `context_tokens` | Measured local context length. The default is 4,096 tokens, and the implemented profile accepts 2,048–4,096. |
| `peak_model_vram_mib` | Ceiling in MiB measured with a representative request, including the model's context and scratch allocations |
| `vision` | Enable only when the same model and profile were measured on representative image input |

The admission check compares inventory and running-model data and uses one NVIDIA GPU's live device memory and temperature. It admits model profiles up to 2,176 MiB, reserves 512 MiB for desktop headroom, and rejects a projected total above 4,096 MiB or the device capacity, whichever is smaller. Local admission also defers at 85 °C GPU temperature, and memory maintenance uses the configured CPU/RAM pressure thresholds. An externally managed Ollama daemon can have different context, retention, and concurrency settings. Configure that daemon to match the measured local profile. Claudia verifies the allocated context of a resident model and only unloads on a daemon it owns. Preflight is an estimate and other desktop processes can allocate memory after the snapshot. Use Ollama's installed and running model data to cross-check the measurement. [Installed models](https://docs.ollama.com/api/tags) · [Running models](https://docs.ollama.com/api/ps) · [Context allocation](https://docs.ollama.com/context-length)

Optional entries under `[memory.aliases]` map an exact project or entity alias to its canonical name for chat recall. Source IDs and superseded text are stored locally alongside the current fact. Deleting the fact removes its versions and provenance, while ordinary chat history remains subject to its own retention controls.

## Historical 2K Ollama verification

The installed `qwen2.5:3b` Q4_K_M was tested on the GTX 1650 with Ollama 0.40.22, a 2,048-token context, Q8 KV cache, and one processing slot. The temporary local server and test profile left the active provider and saved settings unchanged.

| Path | First response, cold / warm | Total time, cold / warm | Peak device VRAM | Peak GPU temperature |
| --- | --- | --- | --- | --- |
| Ollama native streaming | 3.283 s / 0.160 s to first token | 3.471 s / 0.262 s | 2,081 MiB | 54.69 °C |
| Claudia Rust provider with model admission and structured streaming | 7.836 s / 0.449 s to first bubble | 8.175 s / 0.773 s | 2,087 MiB | 60.38 °C |

Ollama reported 1,958.4 MiB resident at 2,048 context, fully on the GPU. Both runs completed without hitting the thermal or VRAM guard. The provider produced valid bubbles and correct answers for two basic arithmetic prompts. The native smoke test gave an incorrect answer on one color-mixing prompt, so the timing samples are not evidence of broad answer quality.

Both previously ignored tests passed using an empty nested Hyprland 0.57.2 session with a private D-Bus session. The Chromium handoff left the existing test window unclaimed and the Zenity test closed only the confirmed window. The ordinary regression suites passed earlier with 14 frontend tests and 118 Rust tests.

These are short live runs. Sustained thermals, peak device use under normal desktop load, full-context and tool-heavy turns, image workloads, and provider cache hit rates remain unmeasured. Local admission uses NVIDIA telemetry and an estimated prompt budget.

## 4K Ollama multi-turn qualification

The benchmark exercised Claudia's Rust provider, history packing, tool registry and validation, and read synthesis with synthetic conversation data. It used the running Ollama 0.40.22 daemon, the configured `qwen2.5:3b` Q4_K_M, a 4,096-token context, and the production limit of 12 local history messages before token packing. A temporary measured profile was supplied to the test. The saved configuration selected OpenAI-compatible Ollama with no local profile, and the test did not modify those settings.

Across the eight sequential turns, GPU usage peaked at **2,137 of 4,096 MiB** and **68.41 °C**. Model residency was **1,998.7 MiB**, reported entirely on the GPU. The monitor sampled 458 times and recorded no threshold trips. The harness unloaded its test model after the run. Times below are measured at the Rust provider boundary.

| Turn | First bubble | End to end | Quality |
| --- | ---: | ---: | --- |
| Recall latest correction after 41 history entries | 18.87 s | 19.25 s | Correct project name and 17-row batch limit |
| Recall constraint from an explicit quote | 1.32 s | 1.69 s | Named SQLite but omitted the no-cloud constraint |
| Three-step import plan | 8.30 s | 11.22 s | Kept 17 rows and addressed retry and duplicate handling |
| Arithmetic without a tool | 5.30 s | 5.67 s | Correct, with no tool proposed |
| Clipboard | 4.24 s | 9.61 s | No tool proposed. Correct code and version after fixture injection |
| Pomodoro status | 5.67 s | 11.20 s | No tool proposed. Correct time after fixture injection |
| Release year via web search | 5.85 s | 22.44 s | Valid search proposal. Live search timed out after 9.58 s including fallback attempt. Synthesis of a fixture gave the correct year. [SQLite release history](https://www.sqlite.org/chronology.html) |
| Follow-up without a tool | 3.70 s | 4.06 s | Recalled the correct year from the preceding answer |

The fixture rubric passed 5 of 8 turns. That count includes the web case on its valid tool proposal and fixture-based answer. No tool-assisted turn in the long sequence completed with live evidence. A separate stress pass without the normal 12-message limit produced four provider budget rejections. Those rejections demonstrate the guard in a wider test harness, outside the production configuration.

A controlled four-turn rerun used a short history and named the requested tools explicitly. The model proposed none of the three tools. After replayed evidence, it returned the right clipboard identifiers, time and release year, but it also repeated clipboard data in the Pomodoro answer. The follow-up correctly recalled the year. This rerun peaked at 2,127 MiB and 68.41 °C. A private Wayland session held the synthetic clipboard, but the model did not request it, so clipboard acquisition was not exercised through Claudia.

**Completion decision:** The implementation, regression checks, and live 4 GB validation are complete. The missed quoted constraint, inconsistent tool selection, and live search timeout are follow-up issues. At the time of that benchmark, the regular configuration lacked the measured profile. The runtime follow-up below records the subsequent local profile setup. The run covered Rust orchestration with replayed clipboard and Pomodoro observations and did not exercise the full overlay approval path or establish sustained-load thermal performance.

## Efficient Intelligence runtime follow-up

Claudia no longer starts LLM inference on idle or after a chat turn. Proactive notifications use local templates. The Memory Inspector exposes **Extract Now** and **Summarize Now** for one batch on demand. These commands and chat share the foreground turn lock. The local Ollama provider retains its single inference slot and managed Ollama still uses one parallel request and one loaded model.

The saved, manually selected `qwen2.5:3b` Q4_K_M profile uses the measured 4,096-token run on Ollama 0.40.22, with a budget of 2,127 MiB and no vision qualification. OpenAI-compatible Ollama remained selected during this follow-up. Gemini remains available as a manual choice. The modeled ceiling reserves room for the desktop and uses preflight telemetry. It cannot reserve VRAM against other applications that allocate memory after the check.

The managed Ollama smoke test loaded the saved profile at 4,096 tokens and reported one resident `qwen2.5:3b` model at 1,998.7 MiB. The live streaming request with Claudia's persona answered the arithmetic fixture correctly. Frontend validation passed with 14 tests, and Rust validation passed with 116 tests and two Hyprland tests ignored in the standard suite.
