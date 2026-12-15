# Claudia

A frosted-glass Linux desktop AI companion built with **Tauri v2 + Rust + Vanilla TypeScript + Vite**, featuring the neutral graphite Ambang interface, LINE-style multi-bubble chat, read-only Linux desktop context awareness, proactive check-ins, local long-term memory, expressive stickers, and multi-provider LLM support.

> **Status:** Active development. Milestones M0–M10 are implemented with the Ambang interface. See the [acceptance checklist](docs/testing-checklist.md) for live verification.

![Claudia Preview](docs/assets/claudia-preview.png)

---

## Key Features (M0–M10)

- **Overlay & System Tray (M0):** Transparent frameless window with System Tray integration (`Show / Hide Claudia`, `Toggle Focus Mode`, `Quit`) and close-to-tray behavior.
- **Chat Engine & Persona (M1):** Provider-agnostic chat engine (defaults to Gemini API Free Tier), persistent SQLite history (`~/.local/share/claudia/claudia.db`), LINE-style multi-bubble replies, quote-reply, and XSS-safe markdown/code rendering.
- **Read-Only Linux Context & Multimodal (M2):** Reads MPRIS media status (`playerctl`), Hyprland active window (`hyprctl` with sensitive keyword privacy filtering), RAM/thermal stats (`/proc/meminfo` & `sensors`), opt-in clipboard attachment (`wl-paste`), and region/screen screenshots (`slurp` + `grim`).
- **Proactive Watcher, Focus Mode & Local Actions (M3):** Quota-friendly local evaluation (high thermals/RAM, late-night care, gentle check-ins), Focus Mode with optional timer, and safe allowlisted local actions (*open URL*, *media control*, *clipboard*, *focus mode*, *timer*, *create note*, *launch installed app*) with confirmation and per-action permissions.
- **Memory, Stickers & Multi-Provider (M4):** SQLite long-term memory (`memories` table with periodic extraction & management modal), expressive chibi stickers, and a UI switcher between **Gemini** and local **OpenAI-Compatible / Ollama** endpoints.

- **Performance (M4.5):** Shared HTTP connections, cached desktop context, batched SQLite writes, and idle scheduling for local Ollama memory jobs.
- **Desktop Tools (M5):** Lucid timer and Pomodoro, consent-based clipboard reads, web search, and Retry Answer Only for failed tool responses.
- **Memory Management (M6):** Memory Inspector, rolling conversation summaries, and full-text chat search.
- **App Launcher (M6.5):** Discover installed apps and PWAs from XDG desktop entries.
- **Resource Guard (M7):** Pause background work during heavy workloads and apply optional ambient tint by mood and time.
- **Floating Peek (M8):** Open Quick Ask and see Claudia’s responses from the desktop companion.
- **Live Controls (M9):** Control media and Lucid timers from chat cards and Peek chips.
- **Smart Memory (M10):** Rank relevant facts through SQLite FTS5, consolidate explicit corrections, and keep memory context compact for `qwen2.5:3b`.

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
