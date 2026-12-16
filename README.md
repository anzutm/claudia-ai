# Claudia

Claudia is a Linux desktop companion for chat and local desktop actions. It runs in a compact window, stays available in the system tray, and offers **Quick Ask** through a floating avatar called Peek.

![Claudia’s desktop chat window](docs/assets/claudia-preview.png)

## What it does

- **Chat.** Use Gemini, Ollama, or an OpenAI-compatible endpoint. Claudia keeps chat history and searchable memory in a local SQLite database. You can review and edit saved facts in Memory Inspector.
- **Desktop context.** With context enabled, Claudia can read media status, system load, and active-window information on Hyprland. Clipboard and screenshots can be attached separately.
- **Desktop actions.** Launch installed apps and PWAs, control media, set Lucid timers, or start Focus Mode. Closing an app requires confirmation and works for a single verified native Hyprland window Claudia launched.
- **YouTube downloads.** Save one public video at a time as MP4 up to 720p. Approve the download in chat, then use the **Downloads** panel to track progress, cancel, or open the destination folder.

## Run locally

Install Node.js, Rust, and the Linux system dependencies for Tauri v2, including WebKitGTK. From the repository root:

```bash
npm ci
npm run dev:linux
```

Open **Settings → Provider & model** to select an endpoint. Set your Gemini key under **Settings → Gemini API key** if you use Gemini. For local inference, install Ollama and make the model you want available on your machine.

Claudia targets Wayland and can also run on X11. Hyprland provides active-window context and anchored Peek positioning. Optional tools include `playerctl` for media, `wl-clipboard` for clipboard access, `grim` and `slurp` for screenshots, and Quickshell’s `qs` for Lucid.

## Download a YouTube video

Install `yt-dlp` with EJS support, Deno, and FFmpeg with `ffprobe`. Make them available on Claudia’s `PATH`. [yt-dlp EJS setup](https://github.com/yt-dlp/yt-dlp/wiki/EJS)

1. Send `unduh https://youtu.be/VIDEO_ID` in chat.
2. Check the destination and select **Allow once**.
3. Follow the job in **Downloads**. Files go to the system Downloads folder under `Claudia` by default.

Use videos you have permission to save. The current limit is 512 MiB per video. Playlists, live streams, and videos that require sign-in are outside the current scope. To change the destination, set `download_dir` under `[actions]` in `config.toml`. Choose an absolute path on a filesystem that supports hard links.

## Local files

| File | Default location |
| --- | --- |
| App settings | `~/.config/claudia/config.toml` |
| Persona profile | `~/.config/claudia/profile.toml` |
| API keys | `~/.config/claudia/secrets.toml` (mode `0600`) |
| Chat and memory database | `~/.local/share/claudia/claudia.db` |
| Notes | `~/.local/share/claudia/notes/` |

You can also set credentials through `CLAUDIA_GEMINI_API_KEY` and `CLAUDIA_OPENAI_API_KEY`.

## Development

The app uses Tauri v2, Rust, Vanilla TypeScript, Vite, and SQLite.

```bash
npx tsc --noEmit
npm run build
cargo check --manifest-path src-tauri/Cargo.toml
cargo test --manifest-path src-tauri/Cargo.toml
git diff --check
```

[Manual test checklist](docs/testing-checklist.md) · [Stabilization notes](docs/polishing-and-stabilization-plan.md) · [YouTube implementation notes](docs/m11-youtube-download-plan.md)
