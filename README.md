<div align="center">

<img src="public/avatar/claudiapp.png" alt="Claudia" width="100" height="100">

# Claudia

### Linux desktop assistant

Chat from the system tray or floating avatar.<br>
Open apps, control playback, set timers and download YouTube videos from chat.

![Runs from source · Linux · Tauri v2](docs/assets/claudia-badges.svg)

**[Preview](#preview) · [Features](#features) · [Get started](#get-started) · [YouTube downloads](#youtube-downloads) · [Develop](#develop)**

<sub>Wayland and X11 · Local chat history and memory</sub>

</div>

---

## Preview

[![Claudia showing the current track, system load and a timer request in chat](docs/assets/claudia-preview.png)](docs/assets/claudia-preview.png)

## Features

| Chat and memory | Desktop controls |
| :--- | :--- |
| Chat with local Ollama, Gemini or an OpenAI-compatible endpoint. | Launch apps, control playback and start a focus timer from chat. |
| Use Quick Ask from the floating Peek avatar. | Attach clipboard text or a screenshot when you choose. |
| Search past conversations and edit saved facts in Memory Inspector. | Download public YouTube videos as MP4. |

## Get started

Install Node.js, Rust and the [Tauri v2 Linux dependencies](https://v2.tauri.app/start/prerequisites/#linux). Run Claudia from source in development mode.

```bash
git clone https://github.com/anzutm/claudia-ai.git
cd claudia-ai
npm ci
npm run dev:linux
```

Open **Settings → Provider & model** and choose a provider.

- **Ollama** — Start Ollama and select a model installed on your machine.
- **Gemini** — Add your key in **Settings → Gemini API key**.
- **OpenAI-compatible** — Set the endpoint and model. Use `CLAUDIA_OPENAI_API_KEY` if the server requires a key.

## Desktop tools

Claudia targets Wayland and also runs on X11. Install only the tools you need.

| Feature | Requires |
| :--- | :--- |
| Active window context and anchored Peek | Hyprland |
| Media status and playback controls | `playerctl` |
| Clipboard access with consent | `wl-clipboard` |
| Screenshot selection | `grim` and `slurp` |
| Lucid timers and Pomodoro | Quickshell (`qs`) |

> Claudia asks before closing an app. It can only close a single verified native Hyprland window that it launched.

## YouTube downloads

Install [yt-dlp with EJS](https://github.com/yt-dlp/yt-dlp/wiki/EJS), Deno and FFmpeg with `ffprobe`. Make sure all four commands are on your `PATH`.

Send this in chat with the video ID replaced.

```text
unduh https://youtu.be/VIDEO_ID
```

Check the video title and destination, choose the quality, then select **Allow once**. Claudia names the MP4 after the video title when available. Open **Downloads** to track progress, cancel the job or show the saved file in its folder.

| MP4 quality | File size limit |
| :--- | :--- |
| Up to 720p (default) | 512 MiB |
| Best available up to 4K (2160p) | 2 GiB |

The 4K option picks the highest compatible resolution up to 2160p. It needs 6.25 GiB of free space for downloading and merging. Files go to `Downloads/Claudia` by default.

<details>
<summary>Supported videos and custom folders</summary>

Download one public video at a time. Playlists, live streams and videos requiring sign-in are unsupported. Only save videos you have permission to download.

To change the destination, set `download_dir` under `[actions]` in `config.toml`. Use an absolute path on a filesystem that supports hard links.

</details>

## Develop

**Tauri v2** · **Rust** · **Vanilla TypeScript** · **Vite** · **SQLite**

<details>
<summary>Local files and credentials</summary>

| File | Default location |
| --- | --- |
| App settings | `~/.config/claudia/config.toml` |
| Persona profile | `~/.config/claudia/profile.toml` |
| API keys | `~/.config/claudia/secrets.toml` (mode `0600`) |
| Chat and memory database | `~/.local/share/claudia/claudia.db` |
| Notes | `~/.local/share/claudia/notes/` |

You can also set credentials through `CLAUDIA_GEMINI_API_KEY` and `CLAUDIA_OPENAI_API_KEY`.

</details>

<details>
<summary>Build and test commands</summary>

```bash
npx tsc --noEmit
npm run build
cargo check --manifest-path src-tauri/Cargo.toml
cargo test --manifest-path src-tauri/Cargo.toml
git diff --check
```

</details>

[Manual test checklist](docs/testing-checklist.md) · [Stabilization notes](docs/polishing-and-stabilization-plan.md) · [YouTube implementation notes](docs/m11-youtube-download-plan.md)
