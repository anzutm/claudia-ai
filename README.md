# Claudia

A frosted-glass Linux desktop AI companion built with **Tauri v2 + Rust + Vanilla TypeScript + Vite**, featuring the neutral graphite Ambang interface, LINE-style multi-bubble chat, read-only Linux desktop context awareness, proactive check-ins, local long-term memory, expressive stickers, and multi-provider LLM support.

> **Status:** Active development. Milestones M0–M11 are implemented with the Ambang interface. See the [acceptance checklist](docs/testing-checklist.md) and [stabilization notes](docs/polishing-and-stabilization-plan.md) for verified behavior and open checks.

![Claudia Preview](docs/assets/claudia-preview.png)

---

## Key Features (M0–M11)

- **Overlay & System Tray (M0):** Transparent frameless window with System Tray integration (`Show / Hide Claudia`, `Toggle Focus Mode`, `Quit`) and close-to-tray behavior.
- **Chat Engine & Persona (M1):** Provider-agnostic chat engine (defaults to Gemini API Free Tier), persistent SQLite history (`~/.local/share/claudia/claudia.db`), LINE-style multi-bubble replies, quote-reply, and XSS-safe markdown/code rendering.
- **Read-Only Linux Context & Multimodal (M2):** Reads MPRIS media status (`playerctl`), Hyprland active window (`hyprctl` with sensitive keyword privacy filtering), RAM/thermal stats (`/proc/meminfo` & `sensors`), opt-in clipboard attachment (`wl-paste`), and region/screen screenshots (`slurp` + `grim`).
- **Proactive Watcher, Focus Mode & Local Actions (M3):** Quota-friendly local evaluation (high thermals/RAM, late-night care, gentle check-ins), Focus Mode with optional timer, and safe allowlisted local actions (*open URL*, *media control*, *clipboard*, *focus mode*, *timer*, *create note*, *launch installed app*) with confirmation and per-action permissions.
- **Memory, Stickers & Multi-Provider (M4):** SQLite long-term memory (`memories` table with periodic extraction & management modal), expressive chibi stickers, and a UI switcher between **Gemini** and local **OpenAI-Compatible / Ollama** endpoints.

- **Performance (M4.5):** Shared HTTP connections, cached desktop context, batched SQLite writes, and idle scheduling for local Ollama memory jobs.
- **Desktop Tools (M5):** Lucid timer and Pomodoro, consent-based clipboard reads, web search, and Retry Answer Only for failed tool responses.
- **Memory Management (M6):** Memory Inspector, rolling conversation summaries, and full-text chat search.
- **App Launcher (M6.5):** Launch installed apps and PWAs from XDG desktop entries through GIO. Claudia can request a normal close for a single verified native Hyprland window it launched. Closing always requires confirmation. For existing browser sessions, handoffs, ambiguous targets, and X11/XWayland, close the window manually.
- **Resource Guard (M7):** Pause background work during heavy workloads and apply optional ambient tint by mood and time. Early model unload applies to an idle Ollama server started by Claudia.
- **Floating Peek (M8):** Open Quick Ask and see Claudia’s responses from the desktop companion.
- **Live Controls (M9):** Control media and Lucid timers from chat cards and Peek chips.
- **Smart Memory (M10):** Use SQLite FTS5 and whole-word overlap to select the strongest matches, consolidate explicit corrections, and keep memory context compact for `qwen2.5:3b`.

- **YouTube downloads (M11).** Send `unduh https://youtu.be/VIDEO_ID` in chat, review the destination, and choose **Allow once**. The **Downloads** panel shows progress, cancellation, and **Show in folder**. Claudia downloads one public video as MP4 at up to 720p.

## YouTube download setup

Install a current `yt-dlp` build with EJS, Deno, and FFmpeg with `ffprobe`. Make them available on Claudia’s `PATH`. See the [yt-dlp EJS setup guide](https://github.com/yt-dlp/yt-dlp/wiki/EJS) for installation-specific details.

Claudia saves to the system Downloads folder under `Claudia`. To change it, set `download_dir` to an absolute local directory under `[actions]` in `~/.config/claudia/config.toml`. The destination must support hard links for publishing without overwriting existing files. Each video is limited to 512 MiB. Use the feature for content you have permission to save. Playlist, live stream, and videos requiring sign-in are outside M11.

[Implementation and verification notes](docs/m11-youtube-download-plan.md)

---

## Running Live (Development)

Make sure Tauri v2 system dependencies and Linux Wayland utilities (`playerctl`, `hyprctl`, `wl-clipboard`, `grim`, `slurp`, `libnotify`, `lm_sensors`) are installed.

```bash
npm install
npm run dev:linux
```

Claudia uses WebKitGTK’s default renderer on Wayland and applies a DMA-BUF workaround on X11. Set `WEBKIT_DISABLE_DMABUF_RENDERER` to override this behavior. Configure Gemini credentials or select Ollama under **Settings**. Lucid controls use Quickshell’s `qs` IPC.

---

## Local Configuration (Outside Repository)

- **Config:** `~/.config/claudia/config.toml` (auto-created on startup)
- **Persona Profile:** `~/.config/claudia/profile.toml` (nickname, bio, speaking style)
- **API Keys / Secrets:** `~/.config/claudia/secrets.toml` (`0600` permissions, or via `CLAUDIA_GEMINI_API_KEY` / `CLAUDIA_OPENAI_API_KEY` env vars)
- **Database & Notes:** `~/.local/share/claudia/claudia.db` and `~/.local/share/claudia/notes/`

---

## Code Verification

```bash
npx tsc --noEmit
npm run build
cargo check --manifest-path src-tauri/Cargo.toml
cargo test --manifest-path src-tauri/Cargo.toml
git diff --check
```
