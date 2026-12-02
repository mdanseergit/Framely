# Ingest Platform Verification Matrix (`docs/INGEST_MATRIX.md`)

**Verified on:** 2026-12-01  
**yt-dlp version:** `2026.11.23`  
**JS runtime:** `deno:%USERPROFILE%\AppData\Local\Microsoft\WinGet\Links\deno.exe`  
**Test method:** Real metadata probe + download of first 20 seconds via `tests/ingest/run_ingest_matrix.mjs` (unauthenticated unless `YTDLP_COOKIES_FILE` is set).

| Platform | Sample URL | Result | Date | yt-dlp Version | Notes |
|---|---|---|---|---|---|
| YouTube (short video) | `https://www.youtube.com/watch?v=jNQXAC9IVRw` | **PASS** | 2026-12-01 | `2026.11.23` | Downloaded 465 KB |
| YouTube (60+ min video) | `https://www.youtube.com/watch?v=FLadXppbuE0` | **PASS** | 2026-12-01 | `2026.11.23` | Downloaded 586 KB |
| YouTube Shorts | `https://www.youtube.com/shorts/k5Z7sFwFF7Q` | **PASS** | 2026-12-01 | `2026.11.23` | Downloaded 1457 KB |
| YouTube Playlist | `https://www.youtube.com/playlist?list=PLPwp-pBJMQ8M` | **PASS** | 2026-12-01 | `2026.11.23` | Downloaded 579 KB |
| TikTok | `https://www.tiktok.com/@tiktok/video/7106594312292453678` | **FAIL** | 2026-12-01 | `2026.11.23` | ERROR: [TikTok] 7106594312292453678: Unexpected response from webpage request; please report this issue on  https://github.com/yt-dlp/yt-dlp |
| Instagram | `https://www.instagram.com/nasa/reels/` | **FAIL** | 2026-12-01 | `2026.11.23` | ERROR: Unsupported URL: https://www.instagram.com/nasa/reels/ |
| Facebook | `https://www.facebook.com/watch/?v=10153231379946729` | **PASS** | 2026-12-01 | `2026.11.23` | Downloaded 1387 KB |
| X / Twitter | `https://x.com/NASA/status/1845880513667428559` | **FAIL** | 2026-12-01 | `2026.11.23` | ERROR: [twitter] 1845880513667428559: No video could be found in this tweet |
| Twitch VOD | `https://www.twitch.tv/videos/2920156347` | **PASS** | 2026-12-01 | `2026.11.23` | Downloaded 5239 KB |
| Kick | `https://kick.com/kick` | **FAIL** | 2026-12-01 | `2026.11.23` | ERROR: [kick:live] kick: The channel is not currently live |
| Rumble | `https://rumble.com/v3l0vj1-how-does-an-electric-motor-work-dc-motor.html` | **FAIL** | 2026-12-01 | `2026.11.23` | ERROR: [Rumble] v3l0vj1-how-does-an-electric-motor-work-dc-motor.html: Unable to download webpage: HTTP Error 404: Not Found (caused by <HTT |
| Vimeo | `https://vimeo.com/76979871` | **NEEDS-COOKIES** | 2026-12-01 | `2026.11.23` | ERROR: [vimeo] 76979871: The web client only works when logged-in. Use --cookies, --cookies-from-browser, --username and --password, --netrc |
| Dailymotion | `https://www.dailymotion.com/video/x93n0ra` | **FAIL** | 2026-12-01 | `2026.11.23` | ERROR: [dailymotion] x93n0ra: Not found. |
| LinkedIn | `https://www.linkedin.com/company/linkedin/` | **FAIL** | 2026-12-01 | `2026.11.23` | ERROR: Unsupported URL: https://www.linkedin.com/company/linkedin/ |
| Reddit | `https://www.reddit.com/r/videos/` | **FAIL** | 2026-12-01 | `2026.11.23` | ERROR: Unsupported URL: https://www.reddit.com/r/videos/ |
| Pinterest | `https://www.pinterest.com/pin/99360735500167749/` | **FAIL** | 2026-12-01 | `2026.11.23` | ERROR: [Pinterest] 99360735500167749: No video formats found!; please report this issue on  https://github.com/yt-dlp/yt-dlp/issues?q= , fil |
| Snapchat Spotlight | `https://www.snapchat.com/spotlight` | **FAIL** | 2026-12-01 | `2026.11.23` | Probe OK; ERROR: The extracted extension ('IRZXSOY') is unusual and will be skipped for safety reasons. If you believe this is an error, ple |
| Threads | `https://www.threads.net/@nasa` | **FAIL** | 2026-12-01 | `2026.11.23` | ERROR: Unsupported URL: https://www.threads.com/@nasa |
| Bilibili | `https://www.bilibili.com/video/BV1GJ411x7h7` | **FAIL** | 2026-12-01 | `2026.11.23` | ERROR: [BiliBili] 1GJ411x7h7: This video may be deleted or geo-restricted. You might want to try a VPN or a proxy server (with --proxy) |
| Odysee | `https://odysee.com/@3DAnimation:5/how-to-make-animal-fountain-crossing-animation-in-blender-part-2:9` | **FAIL** | 2026-12-01 | `2026.11.23` | ERROR: Unsupported URL: https://odysee.com/@3DAnimation:5/how-to-make-animal-fountain-crossing-animation-in-blender-part-2:9 |
| Loom | `https://www.loom.com/` | **PASS** | 2026-12-01 | `2026.11.23` | Downloaded 359 KB |
| Streamable | `https://streamable.com/moo` | **PASS** | 2026-12-01 | `2026.11.23` | Downloaded 2974 KB |
| Medal | `https://medal.tv/` | **FAIL** | 2026-12-01 | `2026.11.23` | ERROR: Unsupported URL: https://medal.tv/ |
| Google Drive | `https://drive.google.com/` | **PASS** | 2026-12-01 | `2026.11.23` | Downloaded 612 KB |
| Dropbox | `https://www.dropbox.com/` | **FAIL** | 2026-12-01 | `2026.11.23` | ERROR: Unsupported URL: https://www.dropbox.com/ |
| OneDrive | `https://onedrive.live.com/` | **PASS** | 2026-12-01 | `2026.11.23` | Downloaded 6225 KB |
| Direct MP4 | `https://www.w3schools.com/html/mov_bbb.mp4` | **PASS** | 2026-12-01 | `2026.11.23` | Downloaded 573 KB |
| Direct M3U8 (HLS) | `https://test-streams.mux.dev/x36xhzz/x36xhzz.m3u8` | **PASS** | 2026-12-01 | `2026.11.23` | Downloaded 5875 KB |
| Podcast / Audio URL | `https://tracking.swap.fm/track/XvDEoI11TR00olTUO8US/prfx.byspotify.com/e/play.podtrac.com/npr-510289/npr.simplecastaudio.com/43b5acee-463e-4612-95ad-d2596d9dd337/episodes/0e664c82-59be-42a0-a5df-6a001ae5216e/audio/128/default.mp3?awCollectionId=43b5acee-463e-4612-95ad-d2596d9dd337&amp;awEpisodeId=0e664c82-59be-42a0-a5df-6a001ae5216e&amp;feed=hvWWWzRv&amp;t=podcast&amp;e=nx-s1-6053171&amp;p=510289&amp;d=1451&amp;size=23220602` | **PASS** | 2026-12-01 | `2026.11.23` | Downloaded 313 KB |

> **DRM-protected services** (Spotify, Netflix, Disney+, Prime Video, Hulu, Max, Apple TV+) are intentionally rejected upfront with a clear `drm` error message.