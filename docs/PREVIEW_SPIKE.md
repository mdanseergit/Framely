# Preview Compositor Spike (`docs/PREVIEW_SPIKE.md`)

**Date:** 2026-12-09  
**Branch:** `feature/timeline-editor`  
**Measurements artifact:** [docs/measurements/preview_spike.json](measurements/preview_spike.json)  
**Test harness:** `frontend/src/pages/SpikePreview.tsx` + `scripts/run-preview-spike.mjs` running in headless **Chromium (Chrome Desktop)** at `1440x900`.

---

## 1. Architecture Prototyped

Instead of a single `<video>` element or full JS-side frame decoding, the spike tested a **pooled hybrid compositor**:
- **Hidden `<video>` pool (`current` + `next` standby + `pip`):** Decodes H.264 540p short-GOP (`-g 15`) proxies natively using the browser's hardware decoder. `next` pre-seeks 1.8 s before a cut boundary and prerolls `play()` 90 ms early (at `GainNode = 0`).
- **Canvas 2D compositor (`540x960`):** Draws active main frame + transformed/bordered PiP overlay via `requestAnimationFrame` + `requestVideoFrameCallback` (`rVFC`) boundary tracking.
- **Web Audio mixing graph:** `AudioContext` + `MediaElementAudioSourceNode` + `GainNode` per audio/video track handling cut gain ramps, fades, and approximate background music ducking (`0.22` under speech).
- **JASSUB (`2.5.38`, libass WASM OffscreenCanvas):** Layered directly over the compositor canvas, driven by `manualRender({ mediaTime, expectedDisplayTime, width, height })` using the same `.ass` subtitle syntax used by FFmpeg.
- **Ground-truth parity button:** Visible **"Render exact preview frame"** button wired to backend single-frame FFmpeg render (`POST /tasks/{id}/clips/{clipId}/preview-frame`).

---

## 2. Synthetic Test Timeline

- **Duration:** `60.0 s` continuous playback (`30 fps` source proxies, `540x960` H.264 `-g 15 -keyint_min 15`, `pip.mp4` `270x480` `-g 15`).
- **Video tracks:** `6` alternating cuts across two source clips (`0-10s`, `10-20s`, `20-30s`, `30-40s`, `40-50s`, `50-60s`) + continuous `PiP` overlay (`2-58s`).
- **Audio tracks:** Two mixed audio tracks (clip dialogue tracks switched at cuts + continuous `music_bed.m4a` ducked via `GainNode`).
- **Captions:** Multi-event `.ass` script with `\k` karaoke timing via JASSUB WASM.
- **Scrubbing test:** `10` random timeline seeks across `2.5s..58.5s` right after playback.

---

## 3. Measured Results (Initial vs Clock/Preroll-Fixed Run)

| Metric | Initial Spike (wall clock, no preroll) | Revised Spike (`AudioContext` clock + `90 ms` preroll) | Target / Verdict |
|---|---|---|---|
| Cut-to-cut gap (`5` cuts) | `83.6–100.1 ms` (avg `96.4 ms`) | **`0.1–0.3 ms`** (avg **`0.2 ms`**) | Pass (imperceptible, <1 frame) |
| A/V drift across `60 s` | `-914.3` to `-917.0 ms` (startup offset) | **`0.0` to `6.7 ms`** (at `10/20/30/40/50s`) | Pass (well within ±16 ms) |
| Frames rendered / dropped | `3,593` rendered, `0` dropped | **`3,645`** rendered (~60 fps), `3` dropped (`0.08%`) | Pass (`0` dropped in Run 1; `3` during preroll seek in Run 2) |
| Canvas composite draw time | `0.70 ms` avg, `1.50 ms` p95 | **`0.76 ms`** avg, `1.50 ms` p95 | Pass (`0` frames > 16.7 ms) |
| Random scrub latency (`10` jumps) | `35.2 ms` avg, `59.2 ms` max | **`29.6 ms`** avg, `45.6 ms` max | Pass (< 50 ms on `-g 15` 540p) |
| JS heap memory (page / CDP final) | `15.4 MB` / `10.2 MB` | **`17.8 MB`** / `12.6 MB` (`28.1 MB` total) | Pass |
| CDP CPU script / task time (`60s` run) | `18.36 s` / `23.41 s` | `18.50 s` / `23.95 s` (~30–40% of 1 core including software decode + JASSUB) | Acceptable |
| JASSUB libass WASM mount | Ready (`true`) | Ready (`true`) | Pass |

### Real Defects Caught & Solved by Running the Spike
1. **Wall-clock startup offset (`-915 ms` A/V drift):** Sequential `await play()` calls shifted `performance.now()` nearly a full second behind audio. Starting initial media streams concurrently and anchoring the master timeline clock to `AudioContext.currentTime` reduced max measured drift across 50 seconds to **`6.7 ms`**.
2. **Asynchronous `.play()` cut delay (`~96 ms` cut gap):** Calling `.play()` on the standby `<video>` on the cut tick waited ~3 frames for the decoder pipeline. Pre-seeking 1.8 s early and triggering `.play()` at gain `0` **90 ms before the cut** reduced cut switch gaps to **`0.1–0.3 ms`**.
3. **React 19 StrictMode + `transferControlToOffscreen`:** Re-running `useEffect` in dev mode threw `InvalidStateError` when JASSUB transferred the same `<canvas>` twice. Creating and appending a fresh `<canvas>` inside `useEffect` (and removing it on cleanup) resolved the crash cleanly.
4. **Vite + JASSUB CommonJS dependency (`throughput`):** Setting `optimizeDeps.exclude: ["jassub"]` caused raw `throughput/index.js` CJS import failures until `optimizeDeps.include` explicitly pre-bundled `["throughput", "abslink", "abslink/w3c", "lfa-ponyfill", "rvfc-polyfill"]`.

---

## 4. WebCodecs Alternative Evaluation

- **Pros:** Deterministic frame-exact demuxing (`mp4box.js`) + `VideoDecoder` + `AudioData` eliminates HTMLMediaElement `seeked` variance and Chromium's `play()` preroll workaround, allowing arbitrary scrubbing smoothness even with long GOPs or backwards playback.
- **Cons / Verdict (**Not worth the complexity for MVP**):** Requires shipping a JS MP4/MKV/WebM demuxer (`mp4box` doesn't handle MKV/WebM/Opus/AC3 uniformly), managing GPU `VideoFrame` lifecycle leaks manually, building a custom Web Audio ring-buffer resampler with speed/pitch control, and handling fragmented Safari WebCodecs/codec support. Using **540p `-g 15` H.264 normalized proxies + pooled `<video>` + `AudioContext` + `JASSUB`** already achieves **`0.2 ms` cut gaps**, **`29.6 ms` scrubs**, and **`<= 6.7 ms` drift**, while reusing FFmpeg as our universal decoder for every exotic user upload format. Re-evaluate WebCodecs only if multi-stream 4-layer 60fps PiP playback chokes `<video>` hardware decoders in later phases.

---

## 5. Browser Support Policy & Honest Gaps

| Browser | Support Level | Known Gaps & Notes |
|---|---|---|
| **Chromium Desktop** (Chrome / Edge 120+) | **Primary (Verified)** | Full `requestVideoFrameCallback`, `OffscreenCanvas` WASM worker for JASSUB SIMD, `Web Audio` `MediaElementAudioSourceNode`, `29.6 ms` scrub latency verified. |
| **Firefox Desktop** | **Primary Target (Unverified in CI)** | `rVFC` polyfill (`rvfc-polyfill`) included in JASSUB; `OffscreenCanvas` WebGL2/2D worker supported in Firefox 105+, though multi-`<video>` simultaneous hardware decode concurrency needs live manual verification. |
| **Safari / WebKit Desktop & iOS** | **Best-Effort** | Tighter simultaneous `<video>` autoplay/media-pipeline limits, slower `currentTime` seek settle on non-intra frames, and `AudioContext` autoplay unlock requires user gesture before audio graph starts. Always falls back cleanly to **"Render exact preview frame"** backend verification. |
