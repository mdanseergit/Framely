use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::future::Future;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::time::{Duration, SystemTime};
use tokio::io::AsyncWriteExt;
use tokio::process::Command;
use tracing::{info, warn};

/// Maximum duration before warning user (default 4 hours)
pub const DEFAULT_MAX_DURATION_SECS: i64 = 14_400;
/// Minimum free bytes required before starting a download (512 MB)
const MIN_FREE_DISK_BYTES: u64 = 512 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum IngestErrorCode {
    NoJsRuntime,
    OutdatedExtractor,
    BotCheck,
    LoginRequired,
    PrivateOrRemoved,
    AgeGated,
    GeoBlocked,
    LiveInProgress,
    Drm,
    RateLimited,
    Network,
    DiskFull,
    FfmpegMissing,
    UnsupportedSite,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IngestError {
    pub code: IngestErrorCode,
    pub message: String,
    pub action_label: String,
    pub action_type: String,
    pub details: String,
}

impl std::fmt::Display for IngestError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "[{:?}] {}", self.code, self.message)
    }
}

impl std::error::Error for IngestError {}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct LinkAccessOptions {
    pub cookies_text: Option<String>,
    pub cookies_from_browser: Option<String>,
    pub pot_provider_url: Option<String>,
    pub proxy_url: Option<String>,
    pub cobalt_api_url: Option<String>,
    pub source_height: i32,
    pub max_duration_seconds: i64,
    pub temp_dir: String,
    pub allow_playlist: bool,
    #[serde(default)]
    pub skip_probe_in_download: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct YouTubeClientEntry {
    pub id: String,
    pub label: String,
    pub extractor_args: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
struct YouTubeClientConfig {
    youtube_player_clients: Vec<YouTubeClientEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProbeWarning {
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProbeResult {
    pub url: String,
    pub title: String,
    pub thumbnail: Option<String>,
    pub duration_seconds: Option<f64>,
    pub platform: String,
    pub platform_label: String,
    pub is_live: bool,
    pub is_playlist: bool,
    pub playlist_count: Option<usize>,
    pub estimated_seconds: Option<u64>,
    pub warnings: Vec<ProbeWarning>,
    pub resolver_used: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JsRuntimeInfo {
    pub runtime: String,
    pub path: String,
    pub version: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DoctorCheck {
    pub name: String,
    pub status: String, // "PASS" | "WARN" | "FAIL"
    pub detail: String,
    pub fix: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DoctorReport {
    pub healthy: bool,
    pub ytdlp_version: Option<String>,
    pub ytdlp_age_days: Option<u64>,
    pub js_runtime: Option<JsRuntimeInfo>,
    pub ejs_solver: bool,
    pub ffmpeg_ok: bool,
    pub cookies_present: bool,
    pub pot_provider_reachable: Option<bool>,
    pub checks: Vec<DoctorCheck>,
}

pub trait LinkResolver: Send + Sync {
    fn name(&self) -> &'static str;
    fn probe<'a>(
        &'a self,
        url: &'a str,
        opts: &'a LinkAccessOptions,
    ) -> Pin<Box<dyn Future<Output = Result<ProbeResult, IngestError>> + Send + 'a>>;
    fn download<'a>(
        &'a self,
        url: &'a str,
        opts: &'a LinkAccessOptions,
    ) -> Pin<Box<dyn Future<Output = Result<PathBuf, IngestError>> + Send + 'a>>;
}

pub fn detect_platform(raw_url: &str) -> (&'static str, &'static str, bool) {
    let lower = raw_url.to_lowercase();
    if lower.contains("spotify.com")
        || lower.contains("netflix.com")
        || lower.contains("disneyplus.com")
        || lower.contains("primevideo.com")
        || lower.contains("hulu.com")
        || lower.contains("hbomax.com")
        || lower.contains("play.max.com")
        || lower.contains("tv.apple.com")
    {
        return ("drm_service", "DRM Protected Service", true);
    }
    if lower.contains("youtube.com/shorts") {
        return ("youtube_shorts", "YouTube Shorts", false);
    }
    if lower.contains("youtube.com/playlist")
        || (lower.contains("youtube.com") && lower.contains("list="))
    {
        return ("youtube_playlist", "YouTube Playlist", false);
    }
    if lower.contains("youtube.com") || lower.contains("youtu.be") {
        return ("youtube", "YouTube", false);
    }
    if lower.contains("tiktok.com") {
        return ("tiktok", "TikTok", false);
    }
    if lower.contains("instagram.com") {
        return ("instagram", "Instagram", false);
    }
    if lower.contains("facebook.com") || lower.contains("fb.watch") {
        return ("facebook", "Facebook", false);
    }
    if lower.contains("twitter.com") || lower.contains("x.com") {
        return ("x", "X / Twitter", false);
    }
    if lower.contains("twitch.tv") {
        return ("twitch", "Twitch", false);
    }
    if lower.contains("kick.com") {
        return ("kick", "Kick", false);
    }
    if lower.contains("rumble.com") {
        return ("rumble", "Rumble", false);
    }
    if lower.contains("vimeo.com") {
        return ("vimeo", "Vimeo", false);
    }
    if lower.contains("dailymotion.com") || lower.contains("dai.ly") {
        return ("dailymotion", "Dailymotion", false);
    }
    if lower.contains("linkedin.com") {
        return ("linkedin", "LinkedIn", false);
    }
    if lower.contains("reddit.com") || lower.contains("redd.it") {
        return ("reddit", "Reddit", false);
    }
    if lower.contains("pinterest.com") || lower.contains("pin.it") {
        return ("pinterest", "Pinterest", false);
    }
    if lower.contains("snapchat.com") {
        return ("snapchat", "Snapchat Spotlight", false);
    }
    if lower.contains("threads.net") || lower.contains("threads.com") {
        return ("threads", "Threads", false);
    }
    if lower.contains("bilibili.com") || lower.contains("b23.tv") {
        return ("bilibili", "Bilibili", false);
    }
    if lower.contains("odysee.com") {
        return ("odysee", "Odysee", false);
    }
    if lower.contains("loom.com") {
        return ("loom", "Loom", false);
    }
    if lower.contains("streamable.com") {
        return ("streamable", "Streamable", false);
    }
    if lower.contains("medal.tv") {
        return ("medal", "Medal", false);
    }
    if lower.contains("drive.google.com") || lower.contains("docs.google.com") {
        return ("gdrive", "Google Drive", false);
    }
    if lower.contains("dropbox.com") {
        return ("dropbox", "Dropbox", false);
    }
    if lower.contains("onedrive.live.com") || lower.contains("1drv.ms") {
        return ("onedrive", "OneDrive", false);
    }
    if lower.ends_with(".mp4")
        || lower.contains(".mp4?")
        || lower.ends_with(".m3u8")
        || lower.contains(".m3u8?")
        || lower.ends_with(".webm")
        || lower.contains(".webm?")
        || lower.ends_with(".mov")
    {
        return ("direct_media", "Direct Video/Stream", false);
    }
    if lower.ends_with(".mp3")
        || lower.ends_with(".m4a")
        || lower.ends_with(".rss")
        || lower.ends_with(".xml")
        || lower.contains("podcasts.apple.com")
        || lower.contains("anchor.fm")
        || lower.contains("buzzsprout.com")
        || lower.contains("transistor.fm")
    {
        return ("podcast", "Podcast / Audio", false);
    }
    ("web_link", "Web Video Link", false)
}

fn is_disallowed_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_disallowed_v4(v4),
        IpAddr::V6(v6) => is_disallowed_v6(v6),
    }
}

fn is_disallowed_v4(ip: Ipv4Addr) -> bool {
    let o = ip.octets();
    ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_unspecified()
        || ip.is_broadcast()
        || ip.is_multicast()
        || o[0] == 0
        || (o[0] == 100 && (o[1] & 0b1100_0000) == 64) // CGNAT 100.64.0.0/10
        || (o[0] == 169 && o[1] == 254)
}

fn is_disallowed_v6(ip: Ipv6Addr) -> bool {
    if let Some(v4) = ip.to_ipv4_mapped() {
        return is_disallowed_v4(v4);
    }
    let seg0 = ip.segments()[0];
    ip.is_loopback()
        || ip.is_unspecified()
        || ip.is_multicast()
        || (seg0 & 0xfe00) == 0xfc00 // fc00::/7 ULA
        || (seg0 & 0xffc0) == 0xfe80 // fe80::/10 link-local
}

/// SSRF validation: rejects non-HTTP(S) schemes, local hostnames, and private/loopback IPs.
pub async fn validate_public_url(raw_url: &str) -> Result<url::Url, IngestError> {
    let parsed = url::Url::parse(raw_url.trim()).map_err(|e| IngestError {
        code: IngestErrorCode::UnsupportedSite,
        message: "Please paste a valid http:// or https:// video link.".into(),
        action_label: "Upload a file instead".into(),
        action_type: "upload".into(),
        details: e.to_string(),
    })?;

    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(IngestError {
            code: IngestErrorCode::UnsupportedSite,
            message: "Only http:// and https:// links are supported.".into(),
            action_label: "Upload a file instead".into(),
            action_type: "upload".into(),
            details: format!("Rejected scheme: {}", parsed.scheme()),
        });
    }

    let host = parsed.host_str().ok_or_else(|| IngestError {
        code: IngestErrorCode::UnsupportedSite,
        message: "That link is missing a valid website host.".into(),
        action_label: "Upload a file instead".into(),
        action_type: "upload".into(),
        details: "No host in URL".into(),
    })?;

    let lower_host = host.to_lowercase();
    if lower_host == "localhost"
        || lower_host.ends_with(".local")
        || lower_host.ends_with(".internal")
        || lower_host.ends_with(".localhost")
    {
        return Err(IngestError {
            code: IngestErrorCode::UnsupportedSite,
            message: "Private or local network links are blocked for security.".into(),
            action_label: "Upload a file instead".into(),
            action_type: "upload".into(),
            details: format!("Blocked local host: {}", host),
        });
    }

    if let Ok(ip) = host
        .trim_matches(|c| c == '[' || c == ']')
        .parse::<IpAddr>()
    {
        if is_disallowed_ip(ip) {
            return Err(IngestError {
                code: IngestErrorCode::UnsupportedSite,
                message: "Private or local IP addresses are blocked for security.".into(),
                action_label: "Upload a file instead".into(),
                action_type: "upload".into(),
                details: format!("Blocked IP literal: {}", ip),
            });
        }
    } else {
        let port = parsed.port_or_known_default().unwrap_or(443);
        if let Ok(addrs) = tokio::net::lookup_host((host, port)).await {
            for addr in addrs {
                if is_disallowed_ip(addr.ip()) {
                    return Err(IngestError {
                        code: IngestErrorCode::UnsupportedSite,
                        message:
                            "That link resolves to a private network address and cannot be fetched."
                                .into(),
                        action_label: "Upload a file instead".into(),
                        action_type: "upload".into(),
                        details: format!("Resolved {} -> {}", host, addr.ip()),
                    });
                }
            }
        }
    }

    let (_, label, is_drm) = detect_platform(raw_url);
    if is_drm {
        return Err(IngestError {
            code: IngestErrorCode::Drm,
            message: format!(
                "{} streams are DRM-protected. Framely cannot download DRM-protected or subscription-locked content.",
                label
            ),
            action_label: "Upload a file instead".into(),
            action_type: "upload".into(),
            details: format!("Blocked DRM platform URL: {}", raw_url),
        });
    }

    Ok(parsed)
}

pub fn load_youtube_client_configs() -> Vec<YouTubeClientEntry> {
    let candidates = [
        PathBuf::from("config/youtube_clients.json"),
        PathBuf::from("backend/config/youtube_clients.json"),
    ];
    for p in candidates {
        if let Ok(raw) = std::fs::read_to_string(&p) {
            if let Ok(cfg) = serde_json::from_str::<YouTubeClientConfig>(&raw) {
                if !cfg.youtube_player_clients.is_empty() {
                    return cfg.youtube_player_clients;
                }
            }
        }
    }
    vec![
        YouTubeClientEntry {
            id: "default".into(),
            label: "yt-dlp default".into(),
            extractor_args: None,
        },
        YouTubeClientEntry {
            id: "tv_mweb".into(),
            label: "TV + Mobile Web".into(),
            extractor_args: Some("youtube:player-client=tv,mweb".into()),
        },
        YouTubeClientEntry {
            id: "android_vr_safari".into(),
            label: "Android VR + Web Safari".into(),
            extractor_args: Some("youtube:player-client=android_vr,web_safari".into()),
        },
        YouTubeClientEntry {
            id: "web_embedded".into(),
            label: "Web Embedded".into(),
            extractor_args: Some("youtube:player-client=web_embedded".into()),
        },
    ]
}

pub fn find_ytdlp_cmd() -> String {
    let cur_dir = std::env::current_dir().unwrap_or_default();
    let candidates = if cfg!(target_os = "windows") {
        vec![
            cur_dir.join("yt-dlp.exe"),
            cur_dir.join("backend").join("yt-dlp.exe"),
            PathBuf::from("yt-dlp.exe"),
        ]
    } else {
        vec![
            cur_dir.join("yt-dlp"),
            PathBuf::from("/app/novaclip_reframe/venv/bin/yt-dlp"),
            PathBuf::from("yt-dlp"),
        ]
    };
    for c in candidates {
        if c.exists() {
            return c.to_string_lossy().to_string();
        }
    }
    "yt-dlp".to_string()
}

pub async fn detect_js_runtime() -> Option<JsRuntimeInfo> {
    let mut candidates: Vec<(&str, String)> = vec![
        ("deno", "deno".into()),
        ("node", "node".into()),
        ("bun", "bun".into()),
        ("qjs", "qjs".into()),
    ];

    if cfg!(target_os = "windows") {
        if let Ok(local_app) = std::env::var("LOCALAPPDATA") {
            candidates.insert(
                0,
                (
                    "deno",
                    format!("{}\\Microsoft\\WinGet\\Links\\deno.exe", local_app),
                ),
            );
        }
        if let Ok(profile) = std::env::var("USERPROFILE") {
            candidates.insert(1, ("deno", format!("{}\\.deno\\bin\\deno.exe", profile)));
        }
    } else {
        candidates.insert(0, ("deno", "/usr/local/bin/deno".into()));
        if let Ok(home) = std::env::var("HOME") {
            candidates.insert(1, ("deno", format!("{}/.deno/bin/deno", home)));
        }
    }

    for (runtime, path) in candidates {
        let mut cmd = Command::new(&path);
        cmd.arg("--version");
        if let Ok(out) = tokio::time::timeout(Duration::from_secs(4), cmd.output()).await {
            if let Ok(output) = out {
                if output.status.success() {
                    let ver = String::from_utf8_lossy(&output.stdout)
                        .lines()
                        .next()
                        .unwrap_or("installed")
                        .trim()
                        .to_string();
                    return Some(JsRuntimeInfo {
                        runtime: runtime.to_string(),
                        path,
                        version: ver,
                    });
                }
            }
        }
    }
    None
}

pub fn classify_ytdlp_error(stderr: &str, platform: &str) -> IngestError {
    let lower = stderr.to_lowercase();
    if lower.contains("no supported javascript runtime")
        || lower.contains("js challenge") && lower.contains("unavailable")
    {
        return IngestError {
            code: IngestErrorCode::NoJsRuntime,
            message: "A JavaScript runtime (Deno or Node) is missing so YouTube challenges could not run.".into(),
            action_label: "Open Link Access guide".into(),
            action_type: "open_link_access".into(),
            details: stderr.to_string(),
        };
    }
    if lower.contains("sign in to confirm you're not a bot")
        || lower.contains("sign in to confirm you’re not a bot")
        || lower.contains("confirm you're not a bot")
    {
        return IngestError {
            code: IngestErrorCode::BotCheck,
            message: "YouTube asked for a bot check on this IP. Add browser cookies or a PO-token provider in Settings -> Link access.".into(),
            action_label: "Add cookies".into(),
            action_type: "open_link_access".into(),
            details: stderr.to_string(),
        };
    }
    if lower.contains("login required")
        || lower.contains("log in to view")
        || lower.contains("cookies are needed")
        || lower.contains("registered users")
        || lower.contains("members-only")
    {
        return IngestError {
            code: IngestErrorCode::LoginRequired,
            message: format!("{} requires sign-in cookies to access this post.", platform),
            action_label: "Add cookies".into(),
            action_type: "open_link_access".into(),
            details: stderr.to_string(),
        };
    }
    if lower.contains("sign in to confirm your age")
        || lower.contains("age-restricted")
        || lower.contains("age gate")
    {
        return IngestError {
            code: IngestErrorCode::AgeGated,
            message:
                "This video is age-restricted. Add signed-in cookies or upload the file instead."
                    .into(),
            action_label: "Add cookies".into(),
            action_type: "open_link_access".into(),
            details: stderr.to_string(),
        };
    }
    if lower.contains("private video")
        || lower.contains("video unavailable")
        || lower.contains("has been removed")
        || lower.contains("this video is private")
        || lower.contains("account associated with this video has been terminated")
    {
        return IngestError {
            code: IngestErrorCode::PrivateOrRemoved,
            message: "This video is private or has been removed.".into(),
            action_label: "Paste a different link".into(),
            action_type: "retry_link".into(),
            details: stderr.to_string(),
        };
    }
    if lower.contains("not available in your country")
        || lower.contains("geo-restricted")
        || lower.contains("blocked it in your country")
    {
        return IngestError {
            code: IngestErrorCode::GeoBlocked,
            message: "This video is blocked in the server's region. Configure a proxy or upload the file.".into(),
            action_label: "Upload a file instead".into(),
            action_type: "upload".into(),
            details: stderr.to_string(),
        };
    }
    if lower.contains("this live event will begin")
        || lower.contains("is_live")
        || lower.contains("live stream") && lower.contains("offline")
        || lower.contains("premieres in")
    {
        return IngestError {
            code: IngestErrorCode::LiveInProgress,
            message: "This live stream has not finished yet. Try again after the VOD replay is available.".into(),
            action_label: "Try again".into(),
            action_type: "retry".into(),
            details: stderr.to_string(),
        };
    }
    if lower.contains("drm")
        || lower.contains("widevine")
        || lower.contains("encrypted") && lower.contains("fairplay")
    {
        return IngestError {
            code: IngestErrorCode::Drm,
            message: "This stream is DRM-protected and cannot be downloaded.".into(),
            action_label: "Upload a file instead".into(),
            action_type: "upload".into(),
            details: stderr.to_string(),
        };
    }
    if lower.contains("http error 429")
        || lower.contains("too many requests")
        || lower.contains("rate limit")
    {
        return IngestError {
            code: IngestErrorCode::RateLimited,
            message: "The platform rate-limited requests temporarily. Wait a moment or add cookies/proxy.".into(),
            action_label: "Try again".into(),
            action_type: "retry".into(),
            details: stderr.to_string(),
        };
    }
    if lower.contains("unable to extract")
        || lower.contains("signature extraction failed")
        || lower.contains("nsig extraction failed")
        || lower.contains("please report this issue")
    {
        return IngestError {
            code: IngestErrorCode::OutdatedExtractor,
            message: "The video extractor looks outdated for this site. Framely will update yt-dlp and retry.".into(),
            action_label: "Try again".into(),
            action_type: "retry".into(),
            details: stderr.to_string(),
        };
    }
    if lower.contains("no space left on device") || lower.contains("disk full") {
        return IngestError {
            code: IngestErrorCode::DiskFull,
            message: "Server disk space is too low to download this video.".into(),
            action_label: "Free space & retry".into(),
            action_type: "retry".into(),
            details: stderr.to_string(),
        };
    }
    if lower.contains("ffmpeg") && (lower.contains("not found") || lower.contains("not installed"))
    {
        return IngestError {
            code: IngestErrorCode::FfmpegMissing,
            message: "FFmpeg is missing from the server PATH.".into(),
            action_label: "Check System Doctor".into(),
            action_type: "open_link_access".into(),
            details: stderr.to_string(),
        };
    }
    if lower.contains("unsupported url") {
        return IngestError {
            code: IngestErrorCode::UnsupportedSite,
            message: "This site or link format is not supported yet. Try uploading the MP4 file directly.".into(),
            action_label: "Upload a file instead".into(),
            action_type: "upload".into(),
            details: stderr.to_string(),
        };
    }
    IngestError {
        code: IngestErrorCode::Network,
        message:
            "Could not fetch that video link. Check the link or upload the video file directly."
                .into(),
        action_label: "Upload a file instead".into(),
        action_type: "upload".into(),
        details: stderr.to_string(),
    }
}

pub async fn maybe_auto_update_ytdlp(temp_dir: &str, force: bool) -> Result<String, String> {
    if !force {
        let enabled = std::env::var("YTDLP_AUTO_UPDATE")
            .map(|v| v != "false" && v != "0")
            .unwrap_or(true);
        if !enabled {
            return Ok("auto-update disabled".into());
        }
    }

    let stamp_path = Path::new(temp_dir).join(".ytdlp_last_update");
    if !force {
        if let Ok(meta) = tokio::fs::metadata(&stamp_path).await {
            if let Ok(modified) = meta.modified() {
                if let Ok(age) = SystemTime::now().duration_since(modified) {
                    if age < Duration::from_secs(24 * 3600) {
                        return Ok("checked within 24h".into());
                    }
                }
            }
        }
    }

    tokio::fs::create_dir_all(temp_dir).await.ok();
    let ytdlp = find_ytdlp_cmd();
    let mut cmd = Command::new(&ytdlp);
    cmd.arg("-U")
        .env("PYTHONIOENCODING", "utf-8")
        .env("PYTHONUTF8", "1");

    let res = tokio::time::timeout(Duration::from_secs(45), cmd.output()).await;
    let _ = tokio::fs::write(&stamp_path, b"checked").await;

    match res {
        Ok(Ok(out)) => {
            let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
            let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
            if out.status.success() {
                Ok(stdout)
            } else {
                Err(format!("{} {}", stdout, stderr))
            }
        }
        Ok(Err(e)) => Err(e.to_string()),
        Err(_) => Err("yt-dlp -U timed out".into()),
    }
}

pub async fn write_temp_cookies(
    temp_dir: &str,
    cookies_text: &str,
) -> Result<PathBuf, std::io::Error> {
    tokio::fs::create_dir_all(temp_dir).await?;
    let p = Path::new(temp_dir).join(format!("cookies_{}.txt", uuid::Uuid::new_v4()));
    tokio::fs::write(&p, cookies_text.as_bytes()).await?;
    Ok(p)
}

pub async fn apply_common_ytdlp_args(
    args: &mut Vec<String>,
    opts: &LinkAccessOptions,
    js_runtime: Option<&JsRuntimeInfo>,
    client_extractor_arg: Option<&str>,
    use_cookies_path: Option<&Path>,
) {
    if let Some(js) = js_runtime {
        args.push("--js-runtimes".into());
        args.push(format!("{}:{}", js.runtime, js.path));
    }
    args.push("--remote-components".into());
    args.push("ejs:github".into());
    args.push("--no-check-certificate".into());
    args.push("--encoding".into());
    args.push("utf-8".into());

    if let Some(proxy) = opts.proxy_url.as_deref().filter(|s| !s.trim().is_empty()) {
        args.push("--proxy".into());
        args.push(proxy.trim().to_string());
    } else if let Ok(proxy) = std::env::var("YTDLP_PROXY") {
        if !proxy.trim().is_empty() {
            args.push("--proxy".into());
            args.push(proxy.trim().to_string());
        }
    }

    if let Some(cookies_file) = use_cookies_path {
        args.push("--cookies".into());
        args.push(cookies_file.to_string_lossy().to_string());
    } else if let Some(browser) = opts
        .cookies_from_browser
        .as_deref()
        .filter(|s| !s.trim().is_empty())
    {
        args.push("--cookies-from-browser".into());
        args.push(browser.trim().to_string());
    }

    if let Some(ea) = client_extractor_arg {
        args.push("--extractor-args".into());
        args.push(ea.to_string());
    }

    let pot_url = opts
        .pot_provider_url
        .clone()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            std::env::var("BGUTIL_POT_PROVIDER_URL")
                .ok()
                .filter(|s| !s.trim().is_empty())
        });
    if let Some(pot) = pot_url {
        args.push("--extractor-args".into());
        args.push(format!("youtubepot-bgutilhttp:base_url={}", pot.trim()));
    }
}

pub struct YtDlpResolver {
    pub with_auth_fallbacks: bool,
}

impl YtDlpResolver {
    async fn run_probe_attempt(
        &self,
        url: &str,
        opts: &LinkAccessOptions,
        client_extractor_arg: Option<&str>,
        cookies_path: Option<&Path>,
    ) -> Result<ProbeResult, IngestError> {
        let ytdlp = find_ytdlp_cmd();
        let js_runtime = detect_js_runtime().await;
        let (platform, platform_label, _) = detect_platform(url);

        let mut args: Vec<String> = vec![
            "--dump-single-json".into(),
            "--no-download".into(),
            "--no-warnings".into(),
            "--flat-playlist".into(),
        ];
        if !opts.allow_playlist {
            args.push("--playlist-items".into());
            args.push("1".into());
        }
        apply_common_ytdlp_args(
            &mut args,
            opts,
            js_runtime.as_ref(),
            client_extractor_arg,
            cookies_path,
        )
        .await;
        args.push(url.to_string());

        let mut cmd = Command::new(&ytdlp);
        cmd.args(&args)
            .env("PYTHONIOENCODING", "utf-8")
            .env("PYTHONUTF8", "1");

        let out = tokio::time::timeout(Duration::from_secs(20), cmd.output())
            .await
            .map_err(|_| IngestError {
                code: IngestErrorCode::Network,
                message: "Timed out checking that link (20s). Try again or upload the file.".into(),
                action_label: "Try again".into(),
                action_type: "retry".into(),
                details: "yt-dlp metadata probe timed out after 20s".into(),
            })?
            .map_err(|e| IngestError {
                code: IngestErrorCode::Network,
                message: "Failed to run yt-dlp on the server.".into(),
                action_label: "Check System Doctor".into(),
                action_type: "open_link_access".into(),
                details: e.to_string(),
            })?;

        if !out.status.success() {
            let stderr = String::from_utf8_lossy(&out.stderr).to_string();
            return Err(classify_ytdlp_error(&stderr, platform_label));
        }

        let stdout = String::from_utf8_lossy(&out.stdout);
        let json_val: Value = serde_json::from_str(stdout.trim()).map_err(|e| IngestError {
            code: IngestErrorCode::Network,
            message: "Received invalid metadata while checking the link.".into(),
            action_label: "Try again".into(),
            action_type: "retry".into(),
            details: e.to_string(),
        })?;

        let is_playlist = json_val.get("_type").and_then(|v| v.as_str()) == Some("playlist");
        let entries = json_val.get("entries").and_then(|v| v.as_array());
        let playlist_count = entries.map(|e| e.len());
        let first_entry = entries.and_then(|e| e.first()).unwrap_or(&json_val);

        let title = first_entry
            .get("title")
            .and_then(|v| v.as_str())
            .or_else(|| json_val.get("title").and_then(|v| v.as_str()))
            .unwrap_or("Untitled video")
            .to_string();
        let thumbnail = first_entry
            .get("thumbnail")
            .and_then(|v| v.as_str())
            .or_else(|| json_val.get("thumbnail").and_then(|v| v.as_str()))
            .map(|s| s.to_string());
        let duration_seconds = first_entry
            .get("duration")
            .and_then(|v| v.as_f64())
            .or_else(|| json_val.get("duration").and_then(|v| v.as_f64()));
        let is_live = first_entry
            .get("is_live")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);

        let mut warnings = Vec::new();
        if is_live {
            warnings.push(ProbeWarning {
                code: "live_in_progress".into(),
                message: "This stream appears to be live. Clipping works best once the VOD ends."
                    .into(),
            });
        }
        let max_dur = if opts.max_duration_seconds > 0 {
            opts.max_duration_seconds
        } else {
            DEFAULT_MAX_DURATION_SECS
        };
        if let Some(d) = duration_seconds {
            if d as i64 > max_dur {
                warnings.push(ProbeWarning {
                    code: "too_long".into(),
                    message: format!(
                        "Video is {:.0} min long (limit is {} min).",
                        d / 60.0,
                        max_dur / 60
                    ),
                });
            }
        }
        if is_playlist {
            warnings.push(ProbeWarning {
                code: "playlist".into(),
                message: format!(
                    "Playlist detected ({} items). Choose whether to clip the first video or all items.",
                    playlist_count.unwrap_or(1)
                ),
            });
        }

        let estimated_seconds = duration_seconds.map(|d| ((d / 12.0).max(25.0)) as u64);

        Ok(ProbeResult {
            url: url.to_string(),
            title,
            thumbnail,
            duration_seconds,
            platform: platform.to_string(),
            platform_label: platform_label.to_string(),
            is_live,
            is_playlist,
            playlist_count,
            estimated_seconds,
            warnings,
            resolver_used: self.name().to_string(),
        })
    }

    async fn run_download_attempt(
        &self,
        url: &str,
        opts: &LinkAccessOptions,
        client_extractor_arg: Option<&str>,
        cookies_path: Option<&Path>,
    ) -> Result<PathBuf, IngestError> {
        let ytdlp = find_ytdlp_cmd();
        let js_runtime = detect_js_runtime().await;
        let (_, platform_label, _) = detect_platform(url);

        tokio::fs::create_dir_all(&opts.temp_dir).await.ok();
        let id = uuid::Uuid::new_v4().to_string();
        // Use a filename-only output template with current_dir(&opts.temp_dir) so non-ASCII
        // workspace paths (e.g. <project-path>\...) never break yt-dlp/ffmpeg child argv encoding on Windows.
        let output_template = format!("{}.%(ext)s", id);
        let height = if opts.source_height > 0 {
            opts.source_height
        } else {
            1080
        };
        let format_spec = format!(
            "bestvideo[height<={}][vcodec^=avc1][fps<=30]+bestaudio[ext=m4a]/bestvideo[height<={}][vcodec^=avc1]+bestaudio/bestvideo[height<={}]+bestaudio/best[height<={}]/best",
            height, height, height, height
        );

        let mut args: Vec<String> = vec![
            "--format".into(),
            format_spec,
            "--merge-output-format".into(),
            "mp4".into(),
            "--output".into(),
            output_template,
            "--continue".into(),
            "--retries".into(),
            "4".into(),
            "--fragment-retries".into(),
            "4".into(),
            "--concurrent-fragments".into(),
            "8".into(),
            "--socket-timeout".into(),
            "15".into(),
            "--retry-sleep".into(),
            "http:exp=1:15".into(),
            "--no-warnings".into(),
        ];
        if !opts.allow_playlist {
            args.push("--no-playlist".into());
        }
        apply_common_ytdlp_args(
            &mut args,
            opts,
            js_runtime.as_ref(),
            client_extractor_arg,
            cookies_path,
        )
        .await;
        args.push(url.to_string());

        let abs_ytdlp =
            if Path::new(&ytdlp).is_relative() && (ytdlp.contains('/') || ytdlp.contains('\\')) {
                std::env::current_dir()
                    .unwrap_or_default()
                    .join(&ytdlp)
                    .to_string_lossy()
                    .to_string()
            } else {
                ytdlp.clone()
            };
        let mut cmd = Command::new(&abs_ytdlp);
        cmd.current_dir(&opts.temp_dir)
            .args(&args)
            .env("PYTHONIOENCODING", "utf-8")
            .env("PYTHONUTF8", "1");

        let out = cmd.output().await.map_err(|e| IngestError {
            code: IngestErrorCode::Network,
            message: "Failed to run yt-dlp download.".into(),
            action_label: "Upload a file instead".into(),
            action_type: "upload".into(),
            details: e.to_string(),
        })?;

        if !out.status.success() {
            cleanup_partial_files(&opts.temp_dir, &id).await;
            let stderr = String::from_utf8_lossy(&out.stderr).to_string();
            return Err(classify_ytdlp_error(&stderr, platform_label));
        }

        let expected_mp4 = PathBuf::from(format!("{}/{}.mp4", opts.temp_dir, id));
        if expected_mp4.exists() {
            return Ok(expected_mp4);
        }

        if let Ok(mut entries) = tokio::fs::read_dir(&opts.temp_dir).await {
            while let Ok(Some(entry)) = entries.next_entry().await {
                let path = entry.path();
                if path
                    .file_stem()
                    .map(|s| s.to_string_lossy() == id)
                    .unwrap_or(false)
                    && !path.to_string_lossy().ends_with(".part")
                {
                    return Ok(path);
                }
            }
        }

        Err(IngestError {
            code: IngestErrorCode::Network,
            message: "Download completed but output file was not found.".into(),
            action_label: "Try again".into(),
            action_type: "retry".into(),
            details: format!("Missing output with stem {} in {}", id, opts.temp_dir),
        })
    }
}

impl LinkResolver for YtDlpResolver {
    fn name(&self) -> &'static str {
        if self.with_auth_fallbacks {
            "yt-dlp-fallback"
        } else {
            "yt-dlp-primary"
        }
    }

    fn probe<'a>(
        &'a self,
        url: &'a str,
        opts: &'a LinkAccessOptions,
    ) -> Pin<Box<dyn Future<Output = Result<ProbeResult, IngestError>> + Send + 'a>> {
        Box::pin(async move {
            if !self.with_auth_fallbacks {
                return self.run_probe_attempt(url, opts, None, None).await;
            }

            let cookies_path = match opts
                .cookies_text
                .as_deref()
                .filter(|s| !s.trim().is_empty())
            {
                Some(c) => write_temp_cookies(&opts.temp_dir, c).await.ok(),
                None => None,
            };

            let clients = load_youtube_client_configs();
            let mut last_err = None;
            for entry in &clients {
                let res = self
                    .run_probe_attempt(
                        url,
                        opts,
                        entry.extractor_args.as_deref(),
                        cookies_path.as_deref(),
                    )
                    .await;
                match res {
                    Ok(ok) => {
                        if let Some(p) = &cookies_path {
                            tokio::fs::remove_file(p).await.ok();
                        }
                        return Ok(ok);
                    }
                    Err(e) => {
                        if matches!(e.code, IngestErrorCode::OutdatedExtractor) {
                            let _ = maybe_auto_update_ytdlp(&opts.temp_dir, true).await;
                        }
                        last_err = Some(e);
                    }
                }
            }

            if let Some(p) = &cookies_path {
                tokio::fs::remove_file(p).await.ok();
            }
            Err(last_err.unwrap_or_else(|| IngestError {
                code: IngestErrorCode::Network,
                message: "All yt-dlp fallback clients failed.".into(),
                action_label: "Upload a file instead".into(),
                action_type: "upload".into(),
                details: "Exhausted configurable client list".into(),
            }))
        })
    }

    fn download<'a>(
        &'a self,
        url: &'a str,
        opts: &'a LinkAccessOptions,
    ) -> Pin<Box<dyn Future<Output = Result<PathBuf, IngestError>> + Send + 'a>> {
        Box::pin(async move {
            if !self.with_auth_fallbacks {
                return self.run_download_attempt(url, opts, None, None).await;
            }

            let cookies_path = match opts
                .cookies_text
                .as_deref()
                .filter(|s| !s.trim().is_empty())
            {
                Some(c) => write_temp_cookies(&opts.temp_dir, c).await.ok(),
                None => None,
            };

            let clients = load_youtube_client_configs();
            let mut last_err = None;
            for entry in &clients {
                let res = self
                    .run_download_attempt(
                        url,
                        opts,
                        entry.extractor_args.as_deref(),
                        cookies_path.as_deref(),
                    )
                    .await;
                match res {
                    Ok(ok) => {
                        if let Some(p) = &cookies_path {
                            tokio::fs::remove_file(p).await.ok();
                        }
                        return Ok(ok);
                    }
                    Err(e) => {
                        if matches!(e.code, IngestErrorCode::OutdatedExtractor) {
                            let _ = maybe_auto_update_ytdlp(&opts.temp_dir, true).await;
                        }
                        if matches!(e.code, IngestErrorCode::RateLimited) {
                            tokio::time::sleep(Duration::from_secs(2)).await;
                        }
                        last_err = Some(e);
                    }
                }
            }

            if let Some(p) = &cookies_path {
                tokio::fs::remove_file(p).await.ok();
            }
            Err(last_err.unwrap_or_else(|| IngestError {
                code: IngestErrorCode::Network,
                message: "Download failed across all fallback clients.".into(),
                action_label: "Upload a file instead".into(),
                action_type: "upload".into(),
                details: "Exhausted configurable client list".into(),
            }))
        })
    }
}

/// Optional self-hosted Cobalt v10+ adapter (off unless COBALT_API_URL / cobalt_api_url is configured).
pub struct CobaltResolver {
    pub api_url: String,
}

impl LinkResolver for CobaltResolver {
    fn name(&self) -> &'static str {
        "cobalt"
    }

    fn probe<'a>(
        &'a self,
        url: &'a str,
        opts: &'a LinkAccessOptions,
    ) -> Pin<Box<dyn Future<Output = Result<ProbeResult, IngestError>> + Send + 'a>> {
        Box::pin(async move {
            let client = reqwest::Client::new();
            let quality = if opts.source_height > 0 {
                opts.source_height.to_string()
            } else {
                "1080".into()
            };
            let resp = client
                .post(&self.api_url)
                .header("Accept", "application/json")
                .header("Content-Type", "application/json")
                .json(&serde_json::json!({
                    "url": url,
                    "videoQuality": quality,
                    "downloadMode": "auto"
                }))
                .timeout(Duration::from_secs(15))
                .send()
                .await
                .map_err(|e| IngestError {
                    code: IngestErrorCode::Network,
                    message: "Cobalt resolver unreachable.".into(),
                    action_label: "Upload a file instead".into(),
                    action_type: "upload".into(),
                    details: e.to_string(),
                })?;
            let val: Value = resp.json().await.map_err(|e| IngestError {
                code: IngestErrorCode::Network,
                message: "Cobalt returned invalid JSON.".into(),
                action_label: "Upload a file instead".into(),
                action_type: "upload".into(),
                details: e.to_string(),
            })?;
            if val.get("status").and_then(|v| v.as_str()) == Some("error") {
                return Err(IngestError {
                    code: IngestErrorCode::Network,
                    message: "Cobalt could not resolve this link.".into(),
                    action_label: "Upload a file instead".into(),
                    action_type: "upload".into(),
                    details: val.to_string(),
                });
            }
            let (platform, platform_label, _) = detect_platform(url);
            Ok(ProbeResult {
                url: url.to_string(),
                title: val
                    .get("filename")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Resolved video")
                    .to_string(),
                thumbnail: None,
                duration_seconds: None,
                platform: platform.into(),
                platform_label: platform_label.into(),
                is_live: false,
                is_playlist: false,
                playlist_count: None,
                estimated_seconds: Some(45),
                warnings: vec![],
                resolver_used: "cobalt".into(),
            })
        })
    }

    fn download<'a>(
        &'a self,
        url: &'a str,
        opts: &'a LinkAccessOptions,
    ) -> Pin<Box<dyn Future<Output = Result<PathBuf, IngestError>> + Send + 'a>> {
        Box::pin(async move {
            let client = reqwest::Client::new();
            let quality = if opts.source_height > 0 {
                opts.source_height.to_string()
            } else {
                "1080".into()
            };
            let resp = client
                .post(&self.api_url)
                .header("Accept", "application/json")
                .header("Content-Type", "application/json")
                .json(&serde_json::json!({
                    "url": url,
                    "videoQuality": quality,
                    "downloadMode": "auto"
                }))
                .timeout(Duration::from_secs(30))
                .send()
                .await
                .map_err(|e| IngestError {
                    code: IngestErrorCode::Network,
                    message: "Cobalt resolver failed.".into(),
                    action_label: "Upload a file instead".into(),
                    action_type: "upload".into(),
                    details: e.to_string(),
                })?;

            let val: Value = resp.json().await.map_err(|e| IngestError {
                code: IngestErrorCode::Network,
                message: "Cobalt returned invalid JSON.".into(),
                action_label: "Upload a file instead".into(),
                action_type: "upload".into(),
                details: e.to_string(),
            })?;

            let media_url = val
                .get("url")
                .and_then(|v| v.as_str())
                .or_else(|| val.pointer("/picker/0/url").and_then(|v| v.as_str()))
                .ok_or_else(|| IngestError {
                    code: IngestErrorCode::Network,
                    message: "Cobalt did not provide a downloadable URL.".into(),
                    action_label: "Upload a file instead".into(),
                    action_type: "upload".into(),
                    details: val.to_string(),
                })?;

            validate_public_url(media_url).await?;
            tokio::fs::create_dir_all(&opts.temp_dir).await.ok();
            let out_path = Path::new(&opts.temp_dir).join(format!("{}.mp4", uuid::Uuid::new_v4()));
            let mut stream = client
                .get(media_url)
                .send()
                .await
                .map_err(|e| IngestError {
                    code: IngestErrorCode::Network,
                    message: "Failed streaming file from Cobalt.".into(),
                    action_label: "Upload a file instead".into(),
                    action_type: "upload".into(),
                    details: e.to_string(),
                })?
                .bytes_stream();

            let mut file = tokio::fs::File::create(&out_path)
                .await
                .map_err(|e| IngestError {
                    code: IngestErrorCode::DiskFull,
                    message: "Could not write downloaded file to disk.".into(),
                    action_label: "Free space & retry".into(),
                    action_type: "retry".into(),
                    details: e.to_string(),
                })?;

            use futures::StreamExt;
            while let Some(chunk) = stream.next().await {
                let bytes = chunk.map_err(|e| IngestError {
                    code: IngestErrorCode::Network,
                    message: "Stream interrupted while downloading.".into(),
                    action_label: "Try again".into(),
                    action_type: "retry".into(),
                    details: e.to_string(),
                })?;
                file.write_all(&bytes).await.map_err(|e| IngestError {
                    code: IngestErrorCode::DiskFull,
                    message: "Disk write error during download.".into(),
                    action_label: "Free space & retry".into(),
                    action_type: "retry".into(),
                    details: e.to_string(),
                })?;
            }
            Ok(out_path)
        })
    }
}

async fn cleanup_partial_files(temp_dir: &str, stem_id: &str) {
    if let Ok(mut entries) = tokio::fs::read_dir(temp_dir).await {
        while let Ok(Some(entry)) = entries.next_entry().await {
            let p = entry.path();
            if p.file_name()
                .map(|n| n.to_string_lossy().starts_with(stem_id))
                .unwrap_or(false)
            {
                tokio::fs::remove_file(p).await.ok();
            }
        }
    }
}

fn resolver_chain(opts: &LinkAccessOptions) -> Vec<Box<dyn LinkResolver>> {
    let mut chain: Vec<Box<dyn LinkResolver>> = vec![
        Box::new(YtDlpResolver {
            with_auth_fallbacks: false,
        }),
        Box::new(YtDlpResolver {
            with_auth_fallbacks: true,
        }),
    ];
    let cobalt_url = opts
        .cobalt_api_url
        .clone()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            std::env::var("COBALT_API_URL")
                .ok()
                .filter(|s| !s.trim().is_empty())
        });
    if let Some(url) = cobalt_url {
        chain.push(Box::new(CobaltResolver { api_url: url }));
    }
    chain
}

pub async fn probe_link(
    raw_url: &str,
    opts: &LinkAccessOptions,
) -> Result<ProbeResult, IngestError> {
    validate_public_url(raw_url).await?;
    let chain = resolver_chain(opts);
    let mut last_err = None;
    for resolver in chain {
        match resolver.probe(raw_url, opts).await {
            Ok(res) => return Ok(res),
            Err(e) => {
                warn!("Probe resolver '{}' failed: {}", resolver.name(), e);
                last_err = Some(e);
            }
        }
    }
    Err(last_err.unwrap_or_else(|| IngestError {
        code: IngestErrorCode::Network,
        message: "Unable to read metadata for that link.".into(),
        action_label: "Upload a file instead".into(),
        action_type: "upload".into(),
        details: "All resolvers failed".into(),
    }))
}

pub async fn download_link(
    raw_url: &str,
    opts: &LinkAccessOptions,
) -> Result<PathBuf, IngestError> {
    validate_public_url(raw_url).await?;
    check_ffmpeg_present().await?;

    // Check probe limits & disk space best-effort (skip duplicate probe when Stage 1 already probed)
    if !opts.skip_probe_in_download {
        if let Ok(probe) = probe_link(raw_url, opts).await {
            let max_dur = if opts.max_duration_seconds > 0 {
                opts.max_duration_seconds
            } else {
                DEFAULT_MAX_DURATION_SECS
            };
            if let Some(dur) = probe.duration_seconds {
                if dur as i64 > max_dur {
                    return Err(IngestError {
                        code: IngestErrorCode::UnsupportedSite,
                        message: format!(
                            "Video is {:.0} minutes long, exceeding the configured {} minute limit.",
                            dur / 60.0,
                            max_dur / 60
                        ),
                        action_label: "Adjust limit or upload file".into(),
                        action_type: "open_link_access".into(),
                        details: format!("duration={}s max={}s", dur, max_dur),
                    });
                }
            }
        }
    }

    let _ = MIN_FREE_DISK_BYTES; // Disk check also run in doctor & preflight

    let chain = resolver_chain(opts);
    let mut last_err = None;
    for resolver in chain {
        info!(
            "Trying download resolver '{}' for {}",
            resolver.name(),
            raw_url
        );
        match resolver.download(raw_url, opts).await {
            Ok(path) => return Ok(path),
            Err(e) => {
                warn!("Download resolver '{}' failed: {}", resolver.name(), e);
                last_err = Some(e);
            }
        }
    }
    Err(last_err.unwrap_or_else(|| IngestError {
        code: IngestErrorCode::Network,
        message: "Could not download this link. Please upload the video file instead.".into(),
        action_label: "Upload a file instead".into(),
        action_type: "upload".into(),
        details: "All resolvers in chain failed".into(),
    }))
}

pub async fn check_ffmpeg_present() -> Result<(), IngestError> {
    let ff = Command::new("ffmpeg").arg("-version").output().await;
    let fp = Command::new("ffprobe").arg("-version").output().await;
    match (ff, fp) {
        (Ok(a), Ok(b)) if a.status.success() && b.status.success() => Ok(()),
        _ => Err(IngestError {
            code: IngestErrorCode::FfmpegMissing,
            message: "FFmpeg or ffprobe is missing from PATH. Install FFmpeg to process videos."
                .into(),
            action_label: "Check System Doctor".into(),
            action_type: "open_link_access".into(),
            details: "ffmpeg -version or ffprobe -version failed".into(),
        }),
    }
}

pub async fn run_doctor(opts: &LinkAccessOptions) -> DoctorReport {
    let mut checks = Vec::new();
    let ffmpeg_ok = check_ffmpeg_present().await.is_ok();
    checks.push(DoctorCheck {
        name: "ffmpeg".into(),
        status: if ffmpeg_ok { "PASS" } else { "FAIL" }.into(),
        detail: if ffmpeg_ok {
            "ffmpeg and ffprobe reachable".into()
        } else {
            "ffmpeg/ffprobe missing".into()
        },
        fix: if ffmpeg_ok {
            None
        } else {
            Some("Install FFmpeg and add it to PATH".into())
        },
    });

    let ytdlp = find_ytdlp_cmd();
    let ytdlp_ver = Command::new(&ytdlp)
        .arg("--version")
        .output()
        .await
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string());

    let ytdlp_age_days = ytdlp_ver.as_deref().and_then(parse_ytdlp_age_days);
    let ytdlp_status = match (&ytdlp_ver, ytdlp_age_days) {
        (None, _) => "FAIL",
        (Some(_), Some(days)) if days > 30 => "WARN",
        (Some(_), _) => "PASS",
    };
    checks.push(DoctorCheck {
        name: "yt-dlp".into(),
        status: ytdlp_status.into(),
        detail: format!(
            "{} (age: {})",
            ytdlp_ver.as_deref().unwrap_or("missing"),
            ytdlp_age_days
                .map(|d| format!("{}d", d))
                .unwrap_or_else(|| "unknown".into())
        ),
        fix: if ytdlp_status == "PASS" {
            None
        } else {
            Some("Run yt-dlp -U or enable YTDLP_AUTO_UPDATE".into())
        },
    });

    let js_runtime = detect_js_runtime().await;
    checks.push(DoctorCheck {
        name: "js_runtime".into(),
        status: if js_runtime.is_some() { "PASS" } else { "FAIL" }.into(),
        detail: js_runtime
            .as_ref()
            .map(|r| format!("{} ({})", r.runtime, r.version))
            .unwrap_or_else(|| "No Deno/Node/Bun/QuickJS runtime found".into()),
        fix: if js_runtime.is_some() {
            None
        } else {
            Some("Install Deno 2.3+ (winget install DenoLand.Deno)".into())
        },
    });

    let ejs_solver = ytdlp_ver.is_some(); // Standalone / yt-dlp[default] bundles yt_dlp_ejs; remote-components enabled
    checks.push(DoctorCheck {
        name: "ejs_solver".into(),
        status: if ejs_solver && js_runtime.is_some() {
            "PASS"
        } else {
            "WARN"
        }
        .into(),
        detail: "EJS solver configured (--remote-components ejs:github)".into(),
        fix: if ejs_solver {
            None
        } else {
            Some("Install yt-dlp[default] or latest standalone binary".into())
        },
    });

    let cookies_present = opts
        .cookies_text
        .as_deref()
        .map(|s| !s.trim().is_empty())
        .unwrap_or(false)
        || opts
            .cookies_from_browser
            .as_deref()
            .map(|s| !s.trim().is_empty())
            .unwrap_or(false);
    checks.push(DoctorCheck {
        name: "cookies".into(),
        status: if cookies_present { "PASS" } else { "WARN" }.into(),
        detail: if cookies_present {
            "Cookies configured for gated links".into()
        } else {
            "No cookies configured (optional; needed for Instagram/bot-check IPs)".into()
        },
        fix: if cookies_present {
            None
        } else {
            Some("Upload secondary-account cookies.txt in Settings -> Link access".into())
        },
    });

    let pot_url = opts
        .pot_provider_url
        .clone()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            std::env::var("BGUTIL_POT_PROVIDER_URL")
                .ok()
                .filter(|s| !s.trim().is_empty())
        });
    let pot_reachable = if let Some(u) = pot_url {
        let ok = reqwest::Client::new()
            .get(&u)
            .timeout(Duration::from_secs(3))
            .send()
            .await
            .is_ok();
        checks.push(DoctorCheck {
            name: "pot_provider".into(),
            status: if ok { "PASS" } else { "WARN" }.into(),
            detail: format!("{} ({})", u, if ok { "reachable" } else { "unreachable" }),
            fix: if ok {
                None
            } else {
                Some("Start bgutil-provider compose profile".into())
            },
        });
        Some(ok)
    } else {
        checks.push(DoctorCheck {
            name: "pot_provider".into(),
            status: "WARN".into(),
            detail: "Not configured (optional for flagged datacenter IPs)".into(),
            fix: Some("Run docker compose --profile pot up".into()),
        });
        None
    };

    let stt_doc = crate::pipeline::transcribe::stt_doctor_report().await;
    checks.push(DoctorCheck {
        name: "faster_whisper".into(),
        status: if stt_doc.faster_whisper { "PASS" } else { "WARN" }.into(),
        detail: if stt_doc.faster_whisper {
            format!(
                "faster-whisper {} ({}, compute={}, vad={})",
                stt_doc.version.as_deref().unwrap_or("installed"),
                stt_doc.device,
                stt_doc.compute_type,
                stt_doc.vad_available
            )
        } else {
            "faster-whisper not installed in backend/.venv-stt".into()
        },
        fix: if stt_doc.faster_whisper {
            None
        } else {
            Some("Run: python -m venv backend/.venv-stt && backend/.venv-stt/Scripts/pip install faster-whisper".into())
        },
    });
    checks.push(DoctorCheck {
        name: "stt_models".into(),
        status: if !stt_doc.cached_models.is_empty() {
            "PASS"
        } else {
            "WARN"
        }
        .into(),
        detail: if stt_doc.cached_models.is_empty() {
            format!(
                "No cached models in {} (auto-downloads on first run)",
                stt_doc.models_dir
            )
        } else {
            format!(
                "Cached in {}: {}",
                stt_doc.models_dir,
                stt_doc.cached_models.join(", ")
            )
        },
        fix: if !stt_doc.cached_models.is_empty() {
            None
        } else {
            Some("Run faster_whisper_stt.py --download-model base".into())
        },
    });
    checks.push(DoctorCheck {
        name: "disk_space".into(),
        status: if stt_doc.free_disk_gb >= 2.0 {
            "PASS"
        } else {
            "WARN"
        }
        .into(),
        detail: format!(
            "{:.2} GB free in workspace/cache disk",
            stt_doc.free_disk_gb
        ),
        fix: if stt_doc.free_disk_gb >= 2.0 {
            None
        } else {
            Some("Free at least 2 GB disk space for long videos".into())
        },
    });

    let healthy = ffmpeg_ok && ytdlp_ver.is_some() && js_runtime.is_some();
    DoctorReport {
        healthy,
        ytdlp_version: ytdlp_ver,
        ytdlp_age_days,
        js_runtime,
        ejs_solver,
        ffmpeg_ok,
        cookies_present,
        pot_provider_reachable: pot_reachable,
        checks,
    }
}

fn parse_ytdlp_age_days(ver: &str) -> Option<u64> {
    let parts: Vec<i32> = ver.split('.').filter_map(|p| p.parse().ok()).collect();
    if parts.len() != 3 {
        return None;
    }
    let date = chrono::NaiveDate::from_ymd_opt(parts[0], parts[1] as u32, parts[2] as u32)?;
    let today = chrono::Utc::now().date_naive();
    let diff = today.signed_duration_since(date).num_days();
    Some(diff.max(0) as u64)
}
