# Ingest Debug & Diagnosis (`docs/INGEST_DEBUG.md`)

**Date:** 2026-12-01  
**Target:** `https://www.youtube.com/watch?v=jNQXAC9IVRw`  
**Environment:** Native Windows (`<project-path>`) + static audit of `backend/Dockerfile`

---

## 1. Exact Command & Output (`yt-dlp -vU --simulate`)

```text
> .\backend\yt-dlp.exe -vU --simulate "https://www.youtube.com/watch?v=jNQXAC9IVRw"
[debug] Command-line config: ['-vU', '--simulate', 'https://www.youtube.com/watch?v=jNQXAC9IVRw']
[debug] Encodings: locale cp1252, fs utf-8, pref cp1252, out cp1252 (dumb,No ANSI), error cp1252 (dumb,No ANSI), screen cp1252 (dumb,No ANSI)
[debug] yt-dlp version stable@2026.07.04 from yt-dlp/yt-dlp [997fa1408] (win_exe)
[debug] Python 3.10.11 (CPython AMD64 64bit) - Windows-10-10.0.26200-SP0 (OpenSSL 1.1.1t  7 Feb 2023)
[debug] exe versions: ffmpeg 8.1.2-full_build-www.gyan.dev (setts), ffprobe 8.1.2-full_build-www.gyan.dev
[debug] Optional libraries: Cryptodome-3.23.0, brotli-1.2.0, certifi-2026.06.17, curl_cffi-0.15.0, mutagen-1.48.1, requests-2.34.2, sqlite3-3.40.1, urllib3-2.7.0, websockets-16.0, yt_dlp_ejs-0.8.0
[debug] JS runtimes: deno-2.9.8
[debug] Proxy map: {}
[debug] Request Handlers: urllib, requests, websockets, curl_cffi
[debug] Plugin directories: none
[debug] Loaded 1744 extractors
Current version: stable@2026.07.04 from yt-dlp/yt-dlp
Latest version: stable@2026.11.23 from yt-dlp/yt-dlp
Updating to stable@2026.11.23 from yt-dlp/yt-dlp ...
Updated yt-dlp to stable@2026.11.23 from yt-dlp/yt-dlp
[debug] Restarting: "C:\\Framely\backend\yt-dlp.exe" -vU --simulate "https://www.youtube.com/watch?v=jNQXAC9IVRw"
[debug] yt-dlp version stable@2026.11.23 from yt-dlp/yt-dlp [696c0673e] (win_exe)
[debug] JS runtimes: deno-2.9.8
[youtube] Extracting URL: https://www.youtube.com/watch?v=jNQXAC9IVRw
[youtube] jNQXAC9IVRw: Downloading webpage
[debug] [youtube] [pot] PO Token Providers: none
[debug] [youtube] [jsc] JS Challenge Providers: bun (unavailable), deno, node (unavailable), quickjs (unavailable)
[youtube] jNQXAC9IVRw: Downloading tv samsung player API JSON
[youtube] jNQXAC9IVRw: Downloading visionos player API JSON
[youtube] jNQXAC9IVRw: Downloading player b485e332-tv
[youtube] [jsc:deno] Solving JS challenges using deno
[debug] [youtube] [jsc:deno] Using challenge solver lib script v0.8.0 (source: python package, variant: minified)
[debug] [youtube] [jsc:deno] Running deno: '%USERPROFILE%\AppData\Local\Microsoft\WinGet\Links\deno.EXE' run --ext=js --no-code-cache --no-prompt --no-remote --no-lock --node-modules-dir=none --no-config --no-npm --cached-only -
[youtube] jNQXAC9IVRw: Downloading m3u8 information
[debug] Default format spec: bestvideo*+bestaudio/best
[info] jNQXAC9IVRw: Downloading 1 format(s): 395+251
```

---

## 2. Root Causes Identified

1. **Missing JS Runtime by Default (`No supported JavaScript runtime`):**
   - Look at `[debug] [jsc] JS Challenge Providers: bun (unavailable), deno, node (unavailable), quickjs (unavailable)`.
   - Even when Node.js v24 is installed on the host, `yt-dlp` disables `node` by default unless `--js-runtimes node` is explicitly passed! Before `deno 2.9.8` was installed in Step 0, `yt-dlp` had zero JS challenge providers available, causing YouTube format extraction (`n`-challenge / `sig`) to fail or degrade.
2. **Docker Image Missing `yt-dlp[default]` (EJS) and Deno (`UNVERIFIED` live in Docker, confirmed in `backend/Dockerfile`):**
   - Upstream `backend/Dockerfile` runs `pip install yt-dlp` (not `yt-dlp[default]`), which omits `yt-dlp-ejs` and `curl_cffi`, and does not install `deno` or configure `--remote-components ejs:github`.
3. **Outdated `yt-dlp` Binary:**
   - Upstream checked in `backend/yt-dlp.exe` at `stable@2026.07.04` (~5 months behind `stable@2026.11.23`), and `download.rs` never runs self-update or retries on outdated-extractor signatures.
4. **Windows Non-ASCII Path & `cp1252` Console Encoding:**
   - Look at `[debug] Encodings: locale cp1252, fs utf-8, pref cp1252, out cp1252` and `[debug] Restarting: "C:\\Framely\backend\yt-dlp.exe"`. `<non-ascii-dir>` was stripped/corrupted in `cp1252` stdout when `yt-dlp` logged paths. Backend subprocesses on Windows must set `PYTHONIOENCODING=utf-8` and `PYTHONUTF8=1`.
5. **No Bot-Check / Cookies / PO-Token / Alternate Client Fallback:**
   - `[debug] [youtube] [pot] PO Token Providers: none`. Upstream `download.rs` runs a single `yt-dlp` invocation with no `--cookies`, no `--cookies-from-browser`, no PO-token sidecar support, no proxy support, no configurable `player_client` fallback list, no error classification, and no Cobalt/upload fallback.
6. **No SSRF Guard or Fast Metadata Probe:**
   - Upstream has no `probe` endpoint and passes arbitrary user URLs straight to `yt-dlp` without blocking private/loopback IPs or detecting playlists/live/DRM/age-gated/geo-blocked videos.
