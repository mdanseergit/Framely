# Transcription Verification Results (`docs/TRANSCRIBE_RESULTS.md`)

**Date:** 2026-12-03  
**Mode:** Zero paid API keys (`GEMINI_API_KEY=""`, `DEEPGRAM_API_KEY=""`, `OPENAI_API_KEY=""`, `GROQ_API_KEY=""`). Captions-first (`yt-dlp --write-subs/--write-auto-subs` JSON3/VTT validator) -> local `faster-whisper 1.2.1` (`base`, CPU `int8`, Silero VAD, `~/.framely/models`).  
**Measured Success Rate:** **20/20 (100.0%)**

## 20-Video Real Public Test Set Results

| # | Key | Lang | Duration | Source Used | Words | Elapsed (ms) | Status | Preview / Error |
|---|---|---|---|---|---:|---:|---|---|
| 1 | 01_en_classic | en | 19s | platform_captions | 38 | 19530 | **PASS** | All right, so here we are, in front of the elephants. The cool thing a |
| 2 | 02_en_short | en | 64s | platform_captions | 116 | 20237 | **PASS** | The universe is calling. Will you answer? Training pushes you beyond y |
| 3 | 03_en_python | en | 17m | platform_captions | 2818 | 20575 | **PASS** | Video was brought to you by IND IO learning python Made Simple it goin |
| 4 | 04_en_yc | en | 32m | platform_captions | 5227 | 25159 | **PASS** | Right hello everyone got a lot of content to get through I'm gonna mov |
| 5 | 05_en_60m | en | 73m | platform_captions | 8804 | 36935 | **PASS** | so let's start. So in this lecture, we're going to about a different t |
| 6 | 06_en_multi | en | 69m | platform_captions | 11709 | 34361 | **PASS** | I'm sitting down with Sam Altman, co-founder of OpenAI. A long time yo |
| 7 | 07_en_dario | en | 70m | platform_captions | 13786 | 21459 | **PASS** | How much are you sleeping? You know, I've never been someone who slept |
| 8 | 08_en_2h_gpt | en | 1h56m | platform_captions | 15657 | 23360 | **PASS** | everyone. By now, you've heard of It has taken the world and the commu |
| 9 | 09_en_3h_llm | en | 3h31m | platform_captions | 35401 | 24272 | **PASS** | Everyone so I've wanted to make this for a while it is a comprehensive |
| 10 | 10_es_tedx | es | 17m | platform_captions | 2130 | 20527 | **PASS** | Transcriptor: Karla López Revisor: Michael Nystrom La inteligencia art |
| 11 | 11_es_short | es | 3m | platform_captions | 533 | 11625 | **PASS** | este video te daré la guía completa cómo hacer YouTube shorts en 2025  |
| 12 | 12_fr_talk | fr | 59m | platform_captions | 8288 | 16065 | **PASS** | bienvenue au webinaire du national de l'Ordre des sur l'apport de arti |
| 13 | 13_fr_howto | fr | 10m | platform_captions | 1904 | 11750 | **PASS** | Vidéos font toutes des millions de sur les réseaux sociaux quel que le |
| 14 | 14_de_conf | de | 21m | platform_captions | 3038 | 12197 | **PASS** | Er beleuchtet mit uns heute die dunkle Seite der Macht der KI. Begrüßt |
| 15 | 15_de_learn | de | 11m | platform_captions | 1595 | 14724 | **PASS** | Hast ja jetzt endlich vorgenommen zu lernen möchtest das so effektiv w |
| 16 | 16_pt_tedx | pt | 17m | platform_captions | 2572 | 13986 | **PASS** | Em foi publicada uma uma pesquisa numa científica americana que tentou |
| 17 | 17_ja_2h_ai | ja | 2h26m | platform_captions | 26383 | 14076 | **PASS** | はい、では始めていきます。よろしくお願いします。 すごくあの人数が多くてめちゃくちゃ緊張してるんですけど、 え、よろしくお願いします。 はい |
| 18 | 18_ko_8h_ai | ko | 8h09m | platform_captions | 20088 | 15304 | **PASS** | Ja. 오 안녕하십니까? 있는테크 테크버스에 참석해 주셔서 대단히 감사합니다. 출범함지 이제 3년이 됩니다. 저희는 AI 시대 |
| 19 | 19_en_claude | en | 15m | platform_captions | 2269 | 45621 | **PASS** | a look at this video. now check out this video of me what an API is. n |
| 20 | 20_local_fw | en | 19s (forced faster-whisper) | faster_whisper | 36 | 31593 | **PASS** | Alright, so here we are one of the elephants. The cool thing about the |

## Failure Taxonomy & Safeguard Checks
- Edge-case taxonomy verification (`no_audio_stream`, `empty_transcript`, `hallucination_detected`): **PASS**
- Docker Compose run: **`UNVERIFIED`** (Docker Desktop not installed on host).

## `framely doctor` Output
```
Framely Doctor: HEALTHY
  [PASS] ffmpeg: ffmpeg and ffprobe reachable
  [PASS] yt-dlp: 2026.11.23 (age: 10d)
  [PASS] js_runtime: deno (deno 2.9.8 (stable, release, x86_64-pc-windows-msvc))
  [PASS] ejs_solver: EJS solver configured (--remote-components ejs:github)
  [WARN] cookies: No cookies configured (optional; needed for Instagram/bot-check IPs)
         fix: Upload secondary-account cookies.txt in Settings -> Link access
  [WARN] pot_provider: Not configured (optional for flagged datacenter IPs)
         fix: Run docker compose --profile pot up
  [PASS] faster_whisper: faster-whisper 1.2.1 (cpu, compute=int8, vad=true)
  [PASS] stt_models: Cached in %USERPROFILE%\.framely\models: models--Systran--faster-whisper-base
  [PASS] disk_space: 80.01 GB free in workspace/cache disk
```
