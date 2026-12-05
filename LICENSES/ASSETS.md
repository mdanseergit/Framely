# Bundled Assets & Third-Party Licenses (`LICENSES/ASSETS.md`)

All fonts, templates, and sample media tracked in this repository are either original Framely creations (`MIT`) or openly licensed (`SIL OFL 1.1` / `Apache-2.0` / `CC0` / `CC-BY 4.0`). Large runtime binaries and ML weights (Vosk, Whisper, yt-dlp, FFmpeg, Deno, YOLO11n-seg) are **not bundled** in git; `scripts/fetch-tools.ps1` / `scripts/fetch-tools.sh` and Docker builds verify checksums at setup time.

## 1. Tracked Fonts, Templates & Original Sample Assets

| Asset / Family | Category | License | Source / Attribution |
|---|---|---|---|
| **Inter** | Caption / UI Font | SIL Open Font License 1.1 | Rasmus Andersson — https://github.com/rsms/inter |
| **Space Grotesk** | Display / Caption Font | SIL Open Font License 1.1 | Florian Karsten — https://github.com/floriankarsten/space-grotesk |
| **Montserrat** | Caption Font | SIL Open Font License 1.1 | Julieta Ulanovsky — https://github.com/JulietaUlanovsky/Montserrat |
| **Poppins** | Caption Font | SIL Open Font License 1.1 | Indian Type Foundry — https://github.com/itfoundry/Poppins |
| **Anton** | Impact Display Font | SIL Open Font License 1.1 | Vernon Adams — https://fonts.google.com/specimen/Anton |
| **Bebas Neue** | Condensed Display Font | SIL Open Font License 1.1 | Ryoichi Tsunekawa — https://fonts.google.com/specimen/Bebas+Neue |
| **Noto Sans / Noto Color Emoji** | International Script & Emoji | SIL OFL 1.1 / Apache-2.0 | Google Noto Fonts — https://github.com/notofonts |
| **Twemoji** | Optional Emoji Glyphs | CC-BY 4.0 / MIT | Twitter — https://github.com/twitter/twemoji |
| **30 Short Templates (`templates.rs`)** | Template Definitions | MIT | Original Framely designs & color palettes |
| **Brutalist Hook Cards / Progress Bars / Grades** | Procedural Overlays | MIT | Rendered procedurally by FFmpeg filters |
| **`examples/framely-sample-talk.mp4`** | Test Sample Video | MIT / CC0 | Procedurally generated via `scripts/make-sample.py` |
| **Template Previews (`docs/examples/template-*.{mp4,jpg}`)** | Synthetic Preview Clips | MIT | Generated via `shorts_render::render_template_sample_clip` (`lavfi`) |
| **User Custom Assets (`user_assets/`)** | Music / B-Roll / Logos | User-supplied | Loaded locally from user workspace/config; not bundled |

## 2. External Runtime Tools & ML Weights (Fetched at Setup / Runtime, Not Bundled)

| Component | Category | License | Source URL & Important Notes |
|---|---|---|---|
| **FFmpeg / ffprobe** | Media decode, encode & filters | **LGPL-2.1+ or GPL-2.0+/GPL-3.0** (depends on host build flags; e.g. static Gyan.dev full builds with `libx264` are GPL-3.0) | https://ffmpeg.org / https://github.com/BtbN/FFmpeg-Builds |
| **yt-dlp** | Public link ingest & captions | **Unlicense** | https://github.com/yt-dlp/yt-dlp |
| **Deno** | JavaScript runtime for `yt-dlp` EJS challenges | **MIT** | https://deno.com / https://github.com/denoland/deno |
| **faster-whisper / CTranslate2** | Local Whisper STT sidecar (`base` model) | **MIT** | https://github.com/SYSTRAN/faster-whisper / https://github.com/OpenNMT/CTranslate2 |
| **Vosk API & `vosk-model-small-en-us-0.15`** | Optional native offline STT | **Apache-2.0** *(note: upstream `vosk-win64-0.3.45.zip` redistributes MinGW `libstdc++-6.dll` under GPL-3.0 + GCC Runtime Library Exception)* | https://github.com/alphacep/vosk-api / https://alphacephei.com/vosk/models |
| **MediaPipe (`face_detection`, `pose`)** | Face & pose detection for vertical reframe | **Apache-2.0** | https://github.com/google-ai-edge/mediapipe |
| **Ultralytics YOLO11n-seg (`yolo11n-seg.pt`)** | Optional object segmentation weights (`--with-yolo`) | **AGPL-3.0** *(NOT bundled in git; downloaded only on opt-in runtime fetch with visible license notice)* | https://github.com/ultralytics/ultralytics — Review Ultralytics AGPL-3.0 terms before commercial/SaaS redistribution. Talking-head framing works permissively via MediaPipe (`Apache-2.0`) if YOLO presets (`sports`/`pets`/`cars`) are unused. |
