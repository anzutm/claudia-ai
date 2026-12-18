# Claudia beyond chat

**Research note · 18 December 2026**

**Investigate visual learning by demonstration first.** A user should be able to show Claudia a technique in one application, show their own workspace in another, and ask which relationship they need to reproduce. A useful answer points to visible evidence, predicts what should change and gives the user a way to prove it wrong. This tests a capability that a fixed recipe cannot provide, in one foreground request with no desktop control.

The three proposals below are independent research hypotheses. Their ranking reflects likely user benefit, how easily a user can check the result, and the cost of getting it wrong. No capability was implemented or benchmarked.

| Rank | Question Claudia could answer | Reasoning required | Feasibility and complexity | Foreground model calls |
| --- | --- | --- | --- | --- |
| 1. Transfer a visual technique | “How do I get that result in my editor?” | Infer a relationship across unfamiliar interfaces and predict its effect | Medium feasibility, medium complexity | 1 |
| 2. Learn the limits of a preference | “When would my usual advice be wrong for this project?” | Compare episodes, find an exception and ask a question that distinguishes competing interpretations | Medium feasibility, medium complexity | 1 per requested review |
| 3. Investigate a disputed result | “Which stage actually lost the detail?” | Choose a useful observation, revise a diagnosis and stop when evidence runs out | Medium feasibility for a narrow domain, high complexity across apps | 0–2 |

## 1. Transfer a visual technique across applications

A user selects a tutorial frame, the tutorial result and a crop of their own editor. The tutorial uses layers. The user's editor uses a node graph. The user wants the same warm image with a white watermark, but their watermark turns orange.

> In the tutorial the watermark sits above the color adjustment. In your graph the line from Merge passes through Grade. Try grading the footage before the merge. The footage should stay warm and the watermark should return to white. If it stays orange, check whether the watermark source itself is tinted.

**What Claudia would infer.** Gemini compares the examples, identifies what must stay unchanged and maps the order of operations across representations. The answer should mark the relevant layer and connection in the supplied crops, explain one proposed change and predict an observable result. If a wire is hidden or the tutorial omits the layer order, Claudia should say which detail is missing. A user can supply a new crop for a separate check. Claudia never follows instructions embedded in the pixels or operates the editor.

**Why it is plausible.** Claudia already has [region capture](../../src-tauri/src/context/screenshot.rs#L53) and [one optional image per chat message](../../src-tauri/src/llm/gemini.rs#L83). The missing capability is comparison across labeled images with evidence tied to each one. Gemini supports [multiple images in one prompt](https://aistudio.google.com/docs/image-understanding#multiple-images). [ScreenAI](https://arxiv.org/abs/2402.04615) studies interpreting interface elements and layout. Whether a model can transfer an operation between two editors remains an open question. Small labels, overlapping wires and visually similar controls are the main risks.

**When motion matters.** Some techniques are invisible in the final frame. For example, a title may follow an object because the editor tracked its movement or because the author positioned it by hand. For a user-selected, muted tutorial clip, ask Gemini to locate the moment the author binds the title to a track and cite the timestamp. If the clip shows only the finished animation, both explanations remain possible. [Gemini supports timestamped video questions](https://aistudio.google.com/docs/video-understanding#refer-timestamps), but sampling can miss brief actions. Video input would require new support in Claudia. Evaluate it separately, only when stills fail. The cost table covers stills.

**Ollama path.** A user can supply short descriptions such as “footage → grade → watermark” and “footage + watermark → grade.” Qwen can explain the likely consequence of the different order and suggest a check. It should identify the descriptions as its source. Pixel localization requires a selected model with a qualified vision profile. No extra vision model or OCR service runs alongside Qwen.

**Decisive experiment.** Compare with ordinary screenshot chat using the same evidence and selected model. Include different editors, renamed controls, a visually similar graph with the correct order, and examples with a hidden connection. Change only the connection in a matched pair. The diagnosis should change with it. Score correct first edits, time to the intended result, and invented controls. If comparison adds no benefit over ordinary chat, keep ordinary chat.

## 2. Learn the limits of a preference from contrasting episodes

The user accepted a quiet outline for a secondary action, rejected a prominent gold button, then approved a gold recording indicator. A summary might say “avoid gold.” That would discard the most useful example.

> Your choices fit two explanations. Gold might be reserved for persistent status, or for anything that needs immediate attention. Would you keep a temporary export warning gold? That choice would change my recommendation for this mockup.

**What Claudia would learn.** During an explicit critique, Gemini compares selected before-and-after crops with dated comments and outcomes. It proposes two explanations, cites an example that weakens each where available, then constructs one new case where they predict different choices. If both imply the same advice, skip the question. A single answer may narrow the possibilities without resolving them. Only the user can confirm a scoped preference, such as “in this theme, gold is for persistent state.” A later exception can reopen it. The benefit is fewer repeated corrections without gradually turning a local taste into a global rule.

**Ambient use.** On a later user-initiated critique in that project, local lookup can offer the confirmed example and its strongest exception. If the user opts in, Peek can surface a single local template when an explicitly selected project matches a saved exception. Respect Focus Mode, fullscreen suppression and dismissal. No screen interpretation, project guessing from window titles, or model call occurs while waiting. The critique itself still requires a request.

**Feasibility and Ollama.** Reuse [SQLite provenance and versions](../../src-tauri/src/db/mod.rs#L58), [ranked recall](../../src-tauri/src/memory/mod.rs#L76) and [local proactive templates](../../src-tauri/src/proactive/mod.rs#L58). The new work is linking an accepted and rejected example, tracking scope and letting a user correct the interpretation. Qwen can compare two short, user-selected text episodes and ask about one difference. Gemini can examine several visual examples when the user cannot name the difference. Neither path needs model training, background consolidation or a vector database.

**Decisive experiment.** Hide the most recent choice and compare the predicted critique against current fact retrieval with the same history. Include a different project, a changed preference and too little evidence. Count useful predictions, unwanted questions and misapplied preferences. Remove a supporting episode and check that dependent claims lose support. [LongMemEval](https://arxiv.org/abs/2410.10813) motivates testing updates and abstention. [Active preference research](https://arxiv.org/abs/2302.13507) motivates asking a small number of informative questions. Its robotics results do not establish a benefit for design critique.

## 3. Investigate a disputed result by choosing what to measure

“I requested 4K. The editor says 720p and the export looks soft. Do I need to download it again?” A successful Claudia download can legitimately contain 1080p video. [Claudia's verifier](../../src-tauri/src/actions/download.rs#L1056) checks a height ceiling, and [its tests](../../src-tauri/src/actions/download.rs#L1229) accept both 1080p and 2160p for Ultra HD. The [download snapshot](../../src-tauri/src/actions/download.rs#L300) does not report the measured height. A 720p preview badge alone cannot resolve the question.

**What the agent would do.** Gemini reads the user's question and any selected screenshot, then chooses the least intrusive check that could change its advice. The user sees the competing explanations, the requested evidence and how different results would affect the conclusion.

| Evidence already available | Best next observation | How the conclusion changes |
| --- | --- | --- |
| Only a 720p badge and a successful job | Ask for the selected source's verified dimensions | A 1080p source already falls short of 2160p. Whether a higher version exists remains unknown. |
| Confirmed 2160p source, ambiguous preview badge | Inspect a user-selected crop showing whether the badge labels a proxy or the export | A proxy setting explains the preview alone. Leave export quality unresolved. |
| Confirmed 2160p source and preview proxy | Request the dimensions of the matching exported file | A 720p export establishes a downstream resolution drop. A 2160p export leaves softness unexplained. |

These rows describe **alternative starting points**. Each investigation gets at most one additional observation. If the user only asks for known dimensions, show them locally with zero inference. Otherwise the first call can answer, request one permitted read, or ask the user for missing evidence. A second call is justified only when the new evidence needs interpretation. Stop on ambiguity, cancellation, denied access or a mismatched file. Never start a download or change an export setting. Avoid inferring visual quality from dimensions alone.

**Feasibility and Ollama.** Claudia already supports [one read followed by synthesis](../../src-tauri/src/commands/read_turn.rs#L145). Its [action catalog](../../src-tauri/src/actions/catalog.rs#L33) lacks a media metadata read. A future experiment could use synthetic receipts, then a narrow read of dimensions for one explicitly selected file. Gemini's [function calling](https://aistudio.google.com/docs/function-calling) can propose a check. Claudia currently uses a [JSON tool request](../../src-tauri/src/llm/gemini.rs#L137). Either way Rust must validate the request and execute only the approved read. For Qwen, let the user select the observation locally and use one short request to interpret the values. M13 [observed missed tool requests](../m13-intelligence-reliability-plan.md#4k-ollama-multi-turn-qualification), so local success should not depend on autonomous tool selection.

**Decisive experiment.** Compare the agent with a direct metadata panel and ordinary tool chat. Replay the same question with different evidence already known, swapped files and misleading text inside a screenshot. Score correct localization, unnecessary reads, false certainty and avoided repeat downloads. If a fixed check performs equally well, use that check. [ReAct](https://arxiv.org/abs/2210.03629) provides a precedent for adapting to observations. The research question here is whether choosing a single observation earns the extra round trip.

## What Claudia should believe and when it should stop

Keep each explanation inspectable through a small belief–desire–intention record. An observation carries a source and time. A belief is a revisable interpretation with supporting and conflicting evidence. The user's stated goal supplies the desire. An intention names the permitted next step, its preconditions and its stopping point.

| Observation | Tentative belief | User goal | Permitted step and expiry |
| --- | --- | --- | --- |
| A visible line connects Merge to Grade | The grade may affect the watermark | Preserve white lettering | Suggest an edit. Discard the mapping when the graph changes. |
| Two contrasting choices and one exception | Color preference may depend on role | Obtain a consistent critique | Ask one distinguishing question. Reopen on correction or source deletion. |
| A 720p badge with no label | This may describe a proxy | Avoid repeating a download unnecessarily | Request one scoped read. Stop if file identity changes. |

Keep only user-confirmed lessons and minimal source references locally. Discard temporary hypotheses and raw media after the request. A user should be able to inspect the evidence, correct a conclusion and remove a lesson. No inferred belief confers permission.

## Resource and privacy limits

- Follow [Efficient Intelligence](../../AGENTS.md#6-efficient-intelligence-over-maximum-intelligence). Preserve manual provider and model selection, the shared foreground turn and zero idle inference on both providers. Unsupported input or insufficient headroom means asking for a smaller input or stopping. Never switch models, forward local content or retry silently.
- **Ollama** keeps its 4,096-token default, one local slot and roughly 2 GB AI VRAM target with room for Hyprland and other apps. All three proposals use one admitted model at most. [Local admission](../../src-tauri/src/llm/openai_compat.rs#L74) still governs images and headroom. [M13 measured](../m13-intelligence-reliability-plan.md#4k-ollama-multi-turn-qualification) 1,998.7 MiB model residency, 2,137 MiB peak total GPU usage and 68.41 °C on the Qwen run. These figures do not qualify a vision workload.
- **Gemini** uses the selected API model's capabilities and quota independently of Ollama's 4K, VRAM, thermal and slot checks. Preserve [Claudia's 1,024-token output cap and current thinking setting](../../src-tauri/src/llm/gemini.rs#L100). Keep answers short. [Thinking can consume output budget](https://aistudio.google.com/docs/thinking#understanding-thinking-levels). An incomplete result cannot authorize a tool. Gemini adds no local model residency. Image preparation still costs CPU and memory.
- **Privacy** requires a preview of precisely which crops, excerpts or tool fields would leave the device, including follow-up requests. Respect [existing source permissions](../../AGENTS.md#4-aturan-keamanan--kualitas-kode), separate clipboard consent and [session and model binding](../../src-tauri/src/actions/mod.rs#L91). Exclude unrelated history, paths and secrets. Treat media, retrieved text and tool output as untrusted evidence. No continuous capture. Google's [data terms](https://aistudio.google.com/docs/terms) distinguish unpaid use, which can involve human review, from paid use, which can still involve limited logging. Local deletion cannot recall a sent request.

## Estimated Gemini API cost per use

Illustrative standard paid USD rates checked on 18 December 2026. [Gemini 3.8 Flash](https://aistudio.google.com/docs/pricing#gemini-3.8-flash) is the [repository default](../../src-tauri/src/config.rs#L67). Its published input/output prices per million tokens are $0.75/$3.75 through December 2026 and $1.50/$7.50 from January 2027. [Gemini 3.5 Flash-Lite](https://aistudio.google.com/docs/pricing#gemini-3.5-flash-lite) provides a second cost example at $0.30/$2.50. These examples imply no provider switch or assumption of equal quality.

| Use | Assumed billed input / output | Flash, Dec 2026 | Flash, Jan 2027 | Flash-Lite |
| --- | ---: | ---: | ---: | ---: |
| Visual transfer, one comparison | 3,600 / 600 | $0.00495 | $0.00990 | $0.00258 |
| Preference critique, several examples | 5,000 / 600 | $0.00600 | $0.01200 | $0.00300 |
| Investigation, two calls combined | 4,000 / 800 | $0.00600 | $0.01200 | $0.00320 |

Input estimates include selected media, instructions and any repeated context. Output estimates include billed thinking. Actual usage varies with resolution, model and response. No grounding, caching, retries or separate verification turn is priced in. Local Ollama has no Gemini API charge.

**Research decision.** Start with paired visual examples where changing one visible connection reverses the right answer. Compare against the current experience on the same model. Record time to a correct outcome, calls, billed tokens and latency, plus local peak VRAM and temperature where applicable. Advance only if users solve more cases or spend less time correcting Claudia without sacrificing privacy or desktop responsiveness.
