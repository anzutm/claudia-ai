# Claudia

A frosted-glass Linux desktop AI companion built with **Tauri v2 + Rust + Vanilla TypeScript + Vite**, featuring LINE-style multi-bubble chat, read-only Linux desktop context awareness, proactive check-ins, local long-term memory, expressive stickers, and multi-provider LLM support.

> **Status:** Active development (Milestones M0–M4 completed; M5 up next).

![Claudia Preview](docs/assets/claudia-preview.png)

---

## Key Features (M0–M4)

- **Overlay & System Tray (M0):** Transparent frameless window with System Tray integration (`Show / Hide Claudia`, `Toggle Focus Mode`, `Quit`) and close-to-tray behavior.
- **Chat Engine & Persona (M1):** Provider-agnostic chat engine (defaults to Gemini API Free Tier), persistent SQLite history (`~/.local/share/claudia/claudia.db`), LINE-style multi-bubble replies, quote-reply, and XSS-safe markdown/code rendering.
- **Read-Only Linux Context & Multimodal (M2):** Reads MPRIS media status (`playerctl`), Hyprland active window (`hyprctl` with sensitive keyword privacy filtering), RAM/thermal stats (`/proc/meminfo` & `sensors`), opt-in clipboard attachment (`wl-paste`), and region/screen screenshots (`slurp` + `grim`).
- **Proactive Watcher, Focus Mode & Local Actions (M3):** Quota-friendly local evaluation (high thermals/RAM, late-night care, gentle check-ins), Focus Mode with optional timer, and safe allowlisted local actions (*open URL*, *media control*, *clipboard*, *focus mode*, *timer*, *create note*, *launch allowlisted app*) with explicit user confirmation (**Allow** / **Always Allow** / **Reject**).
- **Memory, Stickers & Multi-Provider (M4):** SQLite long-term memory (`memories` table with periodic extraction & management modal), expressive chibi stickers, and a UI switcher between **Gemini** and local **OpenAI-Compatible / Ollama** endpoints.

---

## Running Live (Development)

Make sure Tauri v2 system dependencies and Linux Wayland utilities (`playerctl`, `hyprctl`, `wl-clipboard`, `grim`, `slurp`, `libnotify`, `lm_sensors`) are installed.

```bash
npm install
npm run tauri dev
```

If your Wayland/GPU environment encounters WebKitGTK DMA-BUF issues:

```bash
npm run dev:linux
```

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
```
