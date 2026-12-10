use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use tokio::io::AsyncReadExt;
use tracing::{info, warn};

pub const MAX_IMAGE_BYTES: u64 = 50 * 1024 * 1024;
pub const MAX_FONT_BYTES: u64 = 20 * 1024 * 1024;
pub const MAX_SUBTITLE_BYTES: u64 = 10 * 1024 * 1024;
pub const MAX_IMAGE_PIXELS: u64 = 40_000_000;
pub const MAX_IMAGE_DIM: u32 = 12_000;
pub const MAX_ANIM_FRAMES: usize = 600;
pub const MAX_VIDEO_PIXELS: u64 = 33_177_600; // 7680x4320 (8K)
pub const MAX_VIDEO_DIM: u32 = 7680;
pub const MAX_DURATION_SECS: f64 = 14_400.0; // 4 hours
pub const DEFAULT_CACHE_BUDGET_BYTES: u64 = 10 * 1024 * 1024 * 1024; // 10 GB
pub const DEFAULT_QUARANTINE_TTL_SECS: u64 = 24 * 3600;
pub const MAX_QUARANTINE_BYTES: u64 = 512 * 1024 * 1024; // 512 MB

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuarantineEntry {
    pub id: String,
    pub reason: String,
    pub bytes: u64,
    pub created_at_epoch: u64,
}

const ALLOWED_FFPROBE_FORMATS: &[&str] = &[
    "mov",
    "mp4",
    "m4a",
    "3gp",
    "3g2",
    "mj2",
    "matroska",
    "webm",
    "avi",
    "mp3",
    "wav",
    "flac",
    "ogg",
    "aac",
    "image2",
    "png_pipe",
    "mjpeg",
    "webp_pipe",
    "gif",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SniffedAsset {
    pub kind: String, // video | audio | image | font | subtitle
    pub ext: String,
    pub mime: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub duration_ms: Option<u64>,
    pub fps: Option<f64>,
    pub pix_fmt: Option<String>,
    pub is_vfr: bool,
    pub is_hdr: bool,
    pub rotation: i32,
    #[serde(default)]
    pub has_display_matrix: bool,
    pub font_family: Option<String>,
    pub font_license: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NormalizedOutputs {
    pub proxy_path: Option<PathBuf>,
    pub filmstrip_path: Option<PathBuf>,
    pub filmstrip_cols: Option<i64>,
    pub filmstrip_rows: Option<i64>,
    pub waveform_path: Option<PathBuf>,
    pub audio_wav_path: Option<PathBuf>,
    pub loudness_lufs: Option<f64>,
    pub sanitized_asset_path: Option<PathBuf>,
}

/// Sanitize a user-supplied filename for display metadata ONLY.
/// Rejects path traversal (`..`), absolute paths, null bytes, and BiDi/control characters.
/// Never pass this return value to shell commands or use it for storage paths.
pub fn sanitize_display_filename(raw: &str) -> Result<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        bail!("Empty filename");
    }
    if trimmed.starts_with('/')
        || trimmed.starts_with('\\')
        || (trimmed.len() >= 2 && trimmed.as_bytes()[1] == b':')
    {
        bail!("Absolute paths are not permitted in filenames");
    }
    if trimmed.contains('\0') {
        bail!("Null byte rejected in filename");
    }
    if trimmed
        .chars()
        .any(|c| c.is_control() || matches!(c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}'))
    {
        bail!("Control or bidirectional override characters are not permitted in filenames");
    }
    for seg in trimmed.split(['/', '\\']) {
        if seg == ".." || seg == "." {
            bail!("Path traversal segment rejected in filename");
        }
    }
    if trimmed.contains('/') || trimmed.contains('\\') {
        bail!("Directory separators are not permitted in filenames");
    }
    let clean: String = trimmed
        .chars()
        .filter(|c| !c.is_control() && *c != '<' && *c != '>' && *c != '"' && *c != '|')
        .take(160)
        .collect();
    if clean.is_empty() {
        bail!("Invalid filename");
    }
    Ok(clean)
}

/// Stream a file in 256 KB chunks to compute SHA-256 hex digest with O(1) memory.
pub async fn stream_sha256_hex(path: &Path) -> Result<String> {
    let mut file = tokio::fs::File::open(path).await?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        let n = file.read(&mut buf).await?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|b| format!("{:02x}", b))
        .collect())
}

fn contains_ascii_ci(haystack: &[u8], needle: &[u8]) -> bool {
    if needle.is_empty() || haystack.len() < needle.len() {
        return false;
    }
    haystack
        .windows(needle.len())
        .any(|w| w.eq_ignore_ascii_case(needle))
}

fn reject_disallowed_headers(head: &[u8]) -> Result<()> {
    if head.len() < 4 {
        bail!("File is empty or truncated");
    }
    if head.starts_with(b"MZ") || head.starts_with(b"\x7fELF") {
        bail!("Executable binary files are rejected");
    }
    if head.starts_with(b"\xfe\xed\xfa\xce")
        || head.starts_with(b"\xfe\xed\xfa\xcf")
        || head.starts_with(b"\xcf\xfa\xed\xfe")
    {
        bail!("Executable Mach-O binaries are rejected");
    }
    if head.starts_with(b"PK\x03\x04") {
        bail!("ZIP/archive containers are not supported media");
    }
    if contains_ascii_ci(head, b"<svg")
        || contains_ascii_ci(head, b"<!doctype svg")
        || contains_ascii_ci(head, b"<?xml")
    {
        bail!("SVG and XML documents are blocked for security; upload PNG, JPG, WebP, or GIF");
    }
    if contains_ascii_ci(head, b"#EXTM3U")
        || contains_ascii_ci(head, b"ffconcat")
        || contains_ascii_ci(head, b"file '")
        || contains_ascii_ci(head, b"file \"")
        || contains_ascii_ci(head, b"[playlist]")
        || (head.starts_with(b"v=0") && contains_ascii_ci(head, b"\no="))
    {
        bail!("Playlist and concat text containers (m3u8/ffconcat/sdp) are rejected");
    }
    Ok(())
}

fn parse_png_dims(buf: &[u8]) -> Result<(u32, u32)> {
    if buf.len() < 24 || &buf[..8] != b"\x89PNG\r\n\x1a\n" || &buf[12..16] != b"IHDR" {
        bail!("Corrupt or truncated PNG header");
    }
    let w = u32::from_be_bytes([buf[16], buf[17], buf[18], buf[19]]);
    let h = u32::from_be_bytes([buf[20], buf[21], buf[22], buf[23]]);
    Ok((w, h))
}

fn parse_gif_dims_and_frames(data: &[u8]) -> Result<(u32, u32, usize)> {
    if data.len() < 13 || (!data.starts_with(b"GIF87a") && !data.starts_with(b"GIF89a")) {
        bail!("Corrupt GIF header");
    }
    let w = u16::from_le_bytes([data[6], data[7]]) as u32;
    let h = u16::from_le_bytes([data[8], data[9]]) as u32;
    // Fast bounded frame count walk over GIF blocks
    let mut pos = 13usize;
    let packed = data[10];
    if (packed & 0x80) != 0 {
        let gct_size = 3 * (1usize << ((packed & 0x07) + 1));
        pos = pos.saturating_add(gct_size);
    }
    let mut frames = 0usize;
    let mut gce_count = 0usize;
    while pos < data.len() {
        match data[pos] {
            0x2C => {
                frames += 1;
                if frames.max(gce_count) > MAX_ANIM_FRAMES {
                    bail!(
                        "Animated GIF exceeds maximum frame limit ({} frames)",
                        MAX_ANIM_FRAMES
                    );
                }
                if pos + 10 >= data.len() {
                    break;
                }
                let lpacked = data[pos + 9];
                pos += 10;
                if (lpacked & 0x80) != 0 {
                    pos = pos.saturating_add(3 * (1usize << ((lpacked & 0x07) + 1)));
                }
                if pos >= data.len() {
                    break;
                }
                pos += 1; // LZW min code size
                while pos < data.len() {
                    let sub_len = data[pos] as usize;
                    pos += 1;
                    if sub_len == 0 {
                        break;
                    }
                    pos = pos.saturating_add(sub_len);
                }
            }
            0x21 => {
                if pos + 1 < data.len() && data[pos + 1] == 0xF9 {
                    gce_count += 1;
                    if frames.max(gce_count) > MAX_ANIM_FRAMES {
                        bail!(
                            "Animated GIF exceeds maximum frame limit ({} frames)",
                            MAX_ANIM_FRAMES
                        );
                    }
                }
                pos += 2;
                while pos < data.len() {
                    let sub_len = data[pos] as usize;
                    pos += 1;
                    if sub_len == 0 {
                        break;
                    }
                    pos = pos.saturating_add(sub_len);
                }
            }
            0x3B => break,
            _ => break,
        }
    }
    Ok((w, h, frames.max(gce_count).max(1)))
}

fn parse_jpeg_dims(data: &[u8]) -> Result<(u32, u32)> {
    if data.len() < 4 || data[0] != 0xFF || data[1] != 0xD8 {
        bail!("Corrupt JPEG header");
    }
    let mut i = 2usize;
    while i + 4 < data.len() {
        if data[i] != 0xFF {
            i += 1;
            continue;
        }
        let marker = data[i + 1];
        i += 2;
        if marker == 0xD8 || marker == 0xD9 || marker == 0x00 {
            continue;
        }
        if matches!(
            marker,
            0xC0 | 0xC1
                | 0xC2
                | 0xC3
                | 0xC5
                | 0xC6
                | 0xC7
                | 0xC9
                | 0xCA
                | 0xCB
                | 0xCD
                | 0xCE
                | 0xCF
        ) {
            if i + 7 > data.len() {
                bail!("Truncated JPEG SOF marker");
            }
            let h = u16::from_be_bytes([data[i + 3], data[i + 4]]) as u32;
            let w = u16::from_be_bytes([data[i + 5], data[i + 6]]) as u32;
            return Ok((w, h));
        }
        if i + 2 > data.len() {
            break;
        }
        let seg_len = u16::from_be_bytes([data[i], data[i + 1]]) as usize;
        if seg_len < 2 {
            break;
        }
        i = i.saturating_add(seg_len);
    }
    bail!("Missing JPEG frame dimensions")
}

fn parse_webp_dims(buf: &[u8]) -> Result<(u32, u32)> {
    if buf.len() < 30 || &buf[..4] != b"RIFF" || &buf[8..12] != b"WEBP" {
        bail!("Corrupt WebP header");
    }
    match &buf[12..16] {
        b"VP8 " if buf.len() >= 30 => {
            let w = (u16::from_le_bytes([buf[26], buf[27]]) & 0x3FFF) as u32;
            let h = (u16::from_le_bytes([buf[28], buf[29]]) & 0x3FFF) as u32;
            Ok((w, h))
        }
        b"VP8L" if buf.len() >= 25 => {
            let b0 = buf[21] as u32;
            let b1 = buf[22] as u32;
            let b2 = buf[23] as u32;
            let b3 = buf[24] as u32;
            let w = 1 + (b0 | ((b1 & 0x3F) << 8));
            let h = 1 + (((b1 & 0xC0) >> 6) | (b2 << 2) | ((b3 & 0x0F) << 10));
            Ok((w, h))
        }
        b"VP8X" if buf.len() >= 30 => {
            let w = 1 + (buf[24] as u32 | ((buf[25] as u32) << 8) | ((buf[26] as u32) << 16));
            let h = 1 + (buf[27] as u32 | ((buf[28] as u32) << 8) | ((buf[29] as u32) << 16));
            Ok((w, h))
        }
        _ => bail!("Unsupported or corrupt WebP chunk"),
    }
}

fn parse_sfnt_or_woff2_font(data: &[u8]) -> Result<(String, Option<String>, Option<String>)> {
    if data.len() < 12 {
        bail!("Font file truncated");
    }
    let tag = &data[..4];
    if tag == b"wOF2" {
        if data.len() < 48 {
            bail!("Truncated WOFF2 header");
        }
        let num_tables = u16::from_be_bytes([data[12], data[13]]);
        if num_tables == 0 || num_tables > 128 {
            bail!("Invalid WOFF2 table directory");
        }
        return Ok(("woff2".into(), None, None));
    }

    let ext = match tag {
        [0x00, 0x01, 0x00, 0x00] | b"true" => "ttf",
        b"OTTO" => "otf",
        _ => bail!("Not a valid TTF/OTF/WOFF2 font binary"),
    };

    let num_tables = u16::from_be_bytes([data[4], data[5]]) as usize;
    if num_tables == 0 || num_tables > 128 || data.len() < 12 + num_tables * 16 {
        bail!("Corrupt OpenType table directory");
    }

    let mut has_head = false;
    let mut name_range: Option<(usize, usize)> = None;
    for idx in 0..num_tables {
        let base = 12 + idx * 16;
        let t_tag = &data[base..base + 4];
        let offset = u32::from_be_bytes([
            data[base + 8],
            data[base + 9],
            data[base + 10],
            data[base + 11],
        ]) as usize;
        let len = u32::from_be_bytes([
            data[base + 12],
            data[base + 13],
            data[base + 14],
            data[base + 15],
        ]) as usize;
        if offset.saturating_add(len) > data.len() {
            bail!("Corrupt font table offsets out of bounds");
        }
        if t_tag == b"head" {
            has_head = true;
        } else if t_tag == b"name" {
            name_range = Some((offset, len));
        }
    }
    if !has_head {
        bail!("Missing required OpenType 'head' table");
    }

    let mut family = None;
    let mut license = None;
    if let Some((noff, nlen)) = name_range {
        if nlen >= 6 {
            let ntab = &data[noff..noff + nlen];
            let count = u16::from_be_bytes([ntab[2], ntab[3]]) as usize;
            let str_off = u16::from_be_bytes([ntab[4], ntab[5]]) as usize;
            for i in 0..count.min(256) {
                let rec = 6 + i * 12;
                if rec + 12 > ntab.len() {
                    break;
                }
                let platform_id = u16::from_be_bytes([ntab[rec], ntab[rec + 1]]);
                let name_id = u16::from_be_bytes([ntab[rec + 6], ntab[rec + 7]]);
                let len = u16::from_be_bytes([ntab[rec + 8], ntab[rec + 9]]) as usize;
                let off = u16::from_be_bytes([ntab[rec + 10], ntab[rec + 11]]) as usize;
                let abs = str_off.saturating_add(off);
                if abs.saturating_add(len) > ntab.len() {
                    continue;
                }
                let raw = &ntab[abs..abs + len];
                let decoded = if platform_id == 3 || platform_id == 0 {
                    let units: Vec<u16> = raw
                        .chunks_exact(2)
                        .map(|c| u16::from_be_bytes([c[0], c[1]]))
                        .collect();
                    String::from_utf16_lossy(&units)
                } else {
                    String::from_utf8_lossy(raw).to_string()
                };
                let clean = decoded.trim().to_string();
                if clean.is_empty() {
                    continue;
                }
                if name_id == 1 && family.is_none() {
                    family = Some(clean.chars().take(80).collect());
                } else if (name_id == 13 || name_id == 14) && license.is_none() {
                    license = Some(clean.chars().take(240).collect());
                }
            }
        }
    }

    Ok((ext.into(), family, license))
}

fn check_image_bounds(w: u32, h: u32) -> Result<()> {
    if w == 0 || h == 0 || w > MAX_IMAGE_DIM || h > MAX_IMAGE_DIM {
        bail!(
            "Image dimensions {}x{} exceed safety limits (1..{}px)",
            w,
            h,
            MAX_IMAGE_DIM
        );
    }
    if (w as u64) * (h as u64) > MAX_IMAGE_PIXELS {
        bail!(
            "Image pixel count ({}x{}) exceeds {}M pixel guard",
            w,
            h,
            MAX_IMAGE_PIXELS / 1_000_000
        );
    }
    Ok(())
}

/// Sniff real file magic bytes and run restricted `ffprobe -protocol_whitelist file,pipe -nostdin`.
pub async fn sniff_and_validate_upload(path: &Path, display_name: &str) -> Result<SniffedAsset> {
    let meta = tokio::fs::metadata(path).await?;
    let size = meta.len();
    if size == 0 {
        bail!("Uploaded file is empty");
    }

    let mut f = tokio::fs::File::open(path).await?;
    let mut head = vec![0u8; 16 * 1024];
    let n = f.read(&mut head).await?;
    head.truncate(n);
    reject_disallowed_headers(&head)?;

    // 1. Fonts (TTF / OTF / WOFF2)
    if head.starts_with(b"wOF2")
        || head.starts_with(b"OTTO")
        || head.starts_with(b"true")
        || head.starts_with(&[0x00, 0x01, 0x00, 0x00])
    {
        if size > MAX_FONT_BYTES {
            bail!("Font exceeds 20 MB cap");
        }
        let all = tokio::fs::read(path).await?;
        let (ext, family, license) = parse_sfnt_or_woff2_font(&all)?;
        let mime = match ext.as_str() {
            "woff2" => "font/woff2",
            "otf" => "font/otf",
            _ => "font/ttf",
        };
        return Ok(SniffedAsset {
            kind: "font".into(),
            ext,
            mime: mime.into(),
            width: None,
            height: None,
            duration_ms: None,
            fps: None,
            pix_fmt: None,
            is_vfr: false,
            is_hdr: false,
            rotation: 0,
            has_display_matrix: false,
            font_family: family.or_else(|| {
                Path::new(display_name)
                    .file_stem()
                    .map(|s| s.to_string_lossy().to_string())
            }),
            font_license: license,
        });
    }

    // 2. Images (PNG, JPG, WebP, GIF only; zero SVG)
    if head.starts_with(b"\x89PNG\r\n\x1a\n")
        || head.starts_with(b"\xFF\xD8\xFF")
        || (head.len() >= 12 && &head[..4] == b"RIFF" && &head[8..12] == b"WEBP")
        || head.starts_with(b"GIF87a")
        || head.starts_with(b"GIF89a")
    {
        if size > MAX_IMAGE_BYTES {
            bail!("Image exceeds 50 MB limit");
        }
        let all = tokio::fs::read(path).await?;
        let (ext, mime, w, h) = if all.starts_with(b"\x89PNG\r\n\x1a\n") {
            let (w, h) = parse_png_dims(&all)?;
            ("png", "image/png", w, h)
        } else if all.starts_with(b"\xFF\xD8\xFF") {
            let (w, h) = parse_jpeg_dims(&all)?;
            ("jpg", "image/jpeg", w, h)
        } else if all.len() >= 12 && &all[..4] == b"RIFF" && &all[8..12] == b"WEBP" {
            let (w, h) = parse_webp_dims(&all)?;
            ("webp", "image/webp", w, h)
        } else {
            let (w, h, _frames) = parse_gif_dims_and_frames(&all)?;
            ("gif", "image/gif", w, h)
        };
        check_image_bounds(w, h)?;
        return Ok(SniffedAsset {
            kind: "image".into(),
            ext: ext.into(),
            mime: mime.into(),
            width: Some(w),
            height: Some(h),
            duration_ms: None,
            fps: None,
            pix_fmt: None,
            is_vfr: false,
            is_hdr: false,
            rotation: 0,
            has_display_matrix: false,
            font_family: None,
            font_license: None,
        });
    }

    // 3. Subtitles (.srt, .vtt, .ass)
    let lower_name = display_name.to_ascii_lowercase();
    if (lower_name.ends_with(".srt")
        || lower_name.ends_with(".vtt")
        || lower_name.ends_with(".ass"))
        && size <= MAX_SUBTITLE_BYTES
        && std::str::from_utf8(&head).is_ok()
    {
        let text = tokio::fs::read_to_string(path)
            .await
            .context("Subtitle file must be valid UTF-8")?;
        if contains_ascii_ci(text.as_bytes(), b"#EXTM3U")
            || contains_ascii_ci(text.as_bytes(), b"ffconcat")
            || contains_ascii_ci(text.as_bytes(), b"file '")
        {
            bail!("Playlist/concat file disguised as subtitle rejected");
        }
        let ext = if text.contains("[Script Info]") || text.contains("Dialogue:") {
            "ass"
        } else if text.trim_start().starts_with("WEBVTT") {
            "vtt"
        } else if text.contains("-->") {
            "srt"
        } else {
            bail!("Unrecognized subtitle file contents");
        };
        return Ok(SniffedAsset {
            kind: "subtitle".into(),
            ext: ext.into(),
            mime: "text/plain".into(),
            width: None,
            height: None,
            duration_ms: None,
            fps: None,
            pix_fmt: None,
            is_vfr: false,
            is_hdr: false,
            rotation: 0,
            has_display_matrix: false,
            font_family: None,
            font_license: None,
        });
    }

    // 4. Video / Audio container magic-byte pre-check BEFORE calling ffprobe
    let looks_av = (head.len() >= 12 && &head[4..8] == b"ftyp")
        || head.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]) // EBML mkv/webm
        || (head.len() >= 12
            && &head[..4] == b"RIFF"
            && (&head[8..12] == b"AVI " || &head[8..12] == b"WAVE"))
        || head.starts_with(b"fLaC")
        || head.starts_with(b"OggS")
        || head.starts_with(b"ID3")
        || (head.len() >= 2 && head[0] == 0xFF && (head[1] & 0xE0) == 0xE0);

    if !looks_av {
        bail!("Unsupported or unrecognized file binary header (not an allowed video, audio, image, font, or subtitle format)");
    }

    let probe_out = tokio::time::timeout(
        std::time::Duration::from_secs(15),
        tokio::process::Command::new("ffprobe")
            .stdin(std::process::Stdio::null())
            .args([
                "-protocol_whitelist",
                "file,pipe",
                "-v",
                "error",
                "-show_format",
                "-show_streams",
                "-of",
                "json",
                path.to_str().unwrap_or_default(),
            ])
            .output(),
    )
    .await
    .context("ffprobe timed out validating uploaded file")??;

    if !probe_out.status.success() {
        bail!("File failed media container validation (corrupt or truncated)");
    }

    let v: serde_json::Value = serde_json::from_slice(&probe_out.stdout)
        .context("Invalid ffprobe JSON output on upload")?;

    let fmt_name = v["format"]["format_name"]
        .as_str()
        .unwrap_or("")
        .to_ascii_lowercase();
    let format_parts: Vec<&str> = fmt_name.split(',').map(str::trim).collect();
    if !format_parts
        .iter()
        .any(|p| ALLOWED_FFPROBE_FORMATS.contains(p))
    {
        bail!("Disallowed container format '{}'", fmt_name);
    }

    let dur_s = v["format"]["duration"]
        .as_str()
        .and_then(|s| s.parse::<f64>().ok())
        .unwrap_or(0.0);
    if dur_s <= 0.0 || dur_s > MAX_DURATION_SECS {
        bail!(
            "Media duration ({:.1}s) is outside allowed range (0..{}s)",
            dur_s,
            MAX_DURATION_SECS as u64
        );
    }

    let streams = v["streams"].as_array().cloned().unwrap_or_default();
    let v_stream = streams.iter().find(|s| s["codec_type"] == "video");
    let a_stream = streams.iter().find(|s| s["codec_type"] == "audio");

    if let Some(vs) = v_stream {
        let w = vs["width"].as_u64().unwrap_or(0) as u32;
        let h = vs["height"].as_u64().unwrap_or(0) as u32;
        if w == 0 || h == 0 || w > MAX_VIDEO_DIM || h > MAX_VIDEO_DIM {
            bail!("Video dimensions {}x{} exceed safety limits", w, h);
        }
        if (w as u64) * (h as u64) > MAX_VIDEO_PIXELS {
            bail!("Video resolution {}x{} exceeds 8K pixel cap", w, h);
        }
        let parse_frac = |s: Option<&str>| -> Option<f64> {
            let mut p = s?.split('/');
            let num: f64 = p.next()?.parse().ok()?;
            let den: f64 = p.next().unwrap_or("1").parse().ok()?;
            if den > 0.0 {
                Some(num / den)
            } else {
                None
            }
        };
        let r_fps = parse_frac(vs["r_frame_rate"].as_str()).unwrap_or(30.0);
        let avg_fps = parse_frac(vs["avg_frame_rate"].as_str()).unwrap_or(r_fps);
        let is_vfr = (r_fps - avg_fps).abs() > 1.5;

        let pix_fmt = vs["pix_fmt"].as_str().map(str::to_string);
        let color_tr = vs["color_transfer"].as_str().unwrap_or("");
        let is_hdr = matches!(color_tr, "smpte2084" | "arib-std-b67")
            || pix_fmt
                .as_deref()
                .map(|p| p.contains("10"))
                .unwrap_or(false);

        let tag_rot = vs["tags"].as_object().and_then(|map| {
            map.iter()
                .find(|(k, _)| k.eq_ignore_ascii_case("rotate"))
                .and_then(|(_, v)| {
                    v.as_str()
                        .and_then(|s| s.trim().parse::<f64>().ok())
                        .or_else(|| v.as_f64())
                })
        });
        let sd_rot = vs["side_data_list"].as_array().and_then(|arr| {
            arr.iter().find_map(|sd| {
                sd["rotation"]
                    .as_f64()
                    .or_else(|| sd["rotation"].as_i64().map(|n| n as f64))
            })
        });
        // Note: ffprobe display-matrix reports counter-clockwise rotation (e.g. -90 for 90 deg CW phone recording)
        let raw_deg = sd_rot.or(tag_rot).unwrap_or(0.0).round() as i32;
        let rotation = if raw_deg == 0 {
            0
        } else {
            ((raw_deg % 360) + 360) % 360
        };

        let (ext, mime) = if fmt_name.contains("matroska") {
            ("mkv", "video/x-matroska")
        } else if fmt_name.contains("webm") {
            ("webm", "video/webm")
        } else if fmt_name.contains("avi") {
            ("avi", "video/x-msvideo")
        } else if lower_name.ends_with(".mov") {
            ("mov", "video/quicktime")
        } else {
            ("mp4", "video/mp4")
        };

        let (disp_w, disp_h) = if rotation == 90 || rotation == 270 {
            (h, w)
        } else {
            (w, h)
        };

        return Ok(SniffedAsset {
            kind: "video".into(),
            ext: ext.into(),
            mime: mime.into(),
            width: Some(disp_w),
            height: Some(disp_h),
            duration_ms: Some((dur_s * 1000.0).round() as u64),
            fps: Some(avg_fps),
            pix_fmt,
            is_vfr,
            is_hdr,
            rotation,
            has_display_matrix: sd_rot.is_some(),
            font_family: None,
            font_license: None,
        });
    }

    if a_stream.is_some() {
        let (ext, mime) = if fmt_name.contains("mp3") {
            ("mp3", "audio/mpeg")
        } else if fmt_name.contains("wav") {
            ("wav", "audio/wav")
        } else if fmt_name.contains("flac") {
            ("flac", "audio/flac")
        } else if fmt_name.contains("ogg") {
            ("ogg", "audio/ogg")
        } else {
            ("m4a", "audio/mp4")
        };
        return Ok(SniffedAsset {
            kind: "audio".into(),
            ext: ext.into(),
            mime: mime.into(),
            width: None,
            height: None,
            duration_ms: Some((dur_s * 1000.0).round() as u64),
            fps: None,
            pix_fmt: None,
            is_vfr: false,
            is_hdr: false,
            rotation: 0,
            has_display_matrix: false,
            font_family: None,
            font_license: None,
        });
    }

    bail!("Uploaded media contains neither a valid video nor audio stream")
}

/// Generate multi-resolution waveform peaks JSON (`peaks_10hz`, `peaks_100hz`) using piped s16le PCM.
pub async fn generate_waveform_json(src_path: &Path, out_json: &Path) -> Result<()> {
    let out = tokio::time::timeout(
        std::time::Duration::from_secs(60),
        tokio::process::Command::new("ffmpeg")
            .args([
                "-protocol_whitelist",
                "file,pipe",
                "-nostdin",
                "-v",
                "error",
                "-i",
                src_path.to_str().unwrap_or_default(),
                "-vn",
                "-ac",
                "1",
                "-ar",
                "8000",
                "-f",
                "s16le",
                "pipe:1",
            ])
            .output(),
    )
    .await
    .context("Waveform extraction timed out")??;

    let samples: Vec<f32> = out
        .stdout
        .chunks_exact(2)
        .map(|c| (i16::from_le_bytes([c[0], c[1]]) as f32).abs() / 32768.0)
        .collect();

    let downsample = |win: usize| -> Vec<f32> {
        if samples.is_empty() {
            return Vec::new();
        }
        samples
            .chunks(win.max(1))
            .map(|ch| {
                let peak = ch.iter().copied().fold(0.0f32, f32::max);
                (peak * 1000.0).round() / 1000.0
            })
            .collect()
    };

    let payload = serde_json::json!({
        "sample_rate": 8000,
        "duration_s": samples.len() as f64 / 8000.0,
        "peaks_10hz": downsample(800),
        "peaks_100hz": downsample(80),
    });
    if let Some(p) = out_json.parent() {
        tokio::fs::create_dir_all(p).await.ok();
    }
    tokio::fs::write(out_json, serde_json::to_vec(&payload)?).await?;
    Ok(())
}

/// Normalize an asset in background (540p -g 15 proxy, filmstrip sprite, multi-res waveform, 16k WAV, or clean image).
pub async fn normalize_media_asset(
    stored_path: &Path,
    cache_dir: &Path,
    sha256: &str,
    info: &SniffedAsset,
) -> Result<NormalizedOutputs> {
    tokio::fs::create_dir_all(cache_dir).await.ok();
    let mut out = NormalizedOutputs {
        proxy_path: None,
        filmstrip_path: None,
        filmstrip_cols: None,
        filmstrip_rows: None,
        waveform_path: None,
        audio_wav_path: None,
        loudness_lufs: None,
        sanitized_asset_path: None,
    };

    if info.kind == "image" {
        let out_ext = if info.ext == "gif" { "gif" } else { "png" };
        let clean_path = cache_dir.join(format!("{}_clean.{}", sha256, out_ext));
        if !clean_path.exists() {
            let st = tokio::time::timeout(
                std::time::Duration::from_secs(30),
                tokio::process::Command::new("ffmpeg")
                    .args([
                        "-protocol_whitelist",
                        "file,pipe",
                        "-nostdin",
                        "-y",
                        "-i",
                        stored_path.to_str().unwrap_or_default(),
                        "-map_metadata",
                        "-1",
                        "-vf",
                        "scale='min(2160,iw)':'min(2160,ih)':force_original_aspect_ratio=decrease",
                        clean_path.to_str().unwrap_or_default(),
                    ])
                    .output(),
            )
            .await
            .context("Image sanitization timed out")??;
            if !st.status.success() || !clean_path.exists() {
                bail!("Failed to sanitize uploaded image");
            }
        }
        out.sanitized_asset_path = Some(clean_path);
        return Ok(out);
    }

    if info.kind == "audio" {
        let clean_m4a = cache_dir.join(format!("{}_audio.m4a", sha256));
        if !clean_m4a.exists() {
            let st = tokio::time::timeout(
                std::time::Duration::from_secs(90),
                tokio::process::Command::new("ffmpeg")
                    .args([
                        "-protocol_whitelist",
                        "file,pipe",
                        "-nostdin",
                        "-y",
                        "-i",
                        stored_path.to_str().unwrap_or_default(),
                        "-vn",
                        "-map_metadata",
                        "-1",
                        "-c:a",
                        "aac",
                        "-b:a",
                        "192k",
                        "-ar",
                        "48000",
                        clean_m4a.to_str().unwrap_or_default(),
                    ])
                    .output(),
            )
            .await??;
            if !st.status.success() {
                bail!("Audio normalization failed");
            }
        }
        let wf = cache_dir.join(format!("{}_waveform.json", sha256));
        if !wf.exists() {
            generate_waveform_json(stored_path, &wf).await.ok();
        }
        let wav16 = cache_dir.join(format!("{}_16k.wav", sha256));
        if !wav16.exists() {
            let _ = tokio::process::Command::new("ffmpeg")
                .args([
                    "-protocol_whitelist",
                    "file,pipe",
                    "-nostdin",
                    "-y",
                    "-i",
                    stored_path.to_str().unwrap_or_default(),
                    "-vn",
                    "-ac",
                    "1",
                    "-ar",
                    "16000",
                    "-c:a",
                    "pcm_s16le",
                    wav16.to_str().unwrap_or_default(),
                ])
                .output()
                .await;
        }
        out.proxy_path = Some(clean_m4a);
        out.waveform_path = wf.exists().then_some(wf);
        out.audio_wav_path = wav16.exists().then_some(wav16);
        return Ok(out);
    }

    if info.kind != "video" {
        return Ok(out);
    }

    // 1. 540p short-side H.264 CFR 30fps short-GOP (-g 15) SDR proxy (upright via autorotate + stripped metadata)
    let proxy = cache_dir.join(format!("{}_proxy540.mp4", sha256));
    if !proxy.exists() {
        // Legacy stream tags (e.g. MKV ROTATE=90 without side_data Display Matrix) are ignored by FFmpeg autorotate
        let legacy_rot_prefix = if !info.has_display_matrix {
            match info.rotation {
                90 => "transpose=1,",
                180 => "hflip,vflip,",
                270 => "transpose=2,",
                _ => "",
            }
        } else {
            ""
        };
        let vf = if info.is_hdr {
            format!("{}fps=30,scale='if(gte(iw,ih),-2,540)':'if(gte(iw,ih),540,-2)':flags=bilinear,eq=contrast=1.04:saturation=1.08,format=yuv420p", legacy_rot_prefix)
        } else {
            format!("{}fps=30,scale='if(gte(iw,ih),-2,540)':'if(gte(iw,ih),540,-2)':flags=bilinear,format=yuv420p", legacy_rot_prefix)
        };
        let st = tokio::time::timeout(
            std::time::Duration::from_secs(600),
            tokio::process::Command::new("ffmpeg")
                .args([
                    "-protocol_whitelist",
                    "file,pipe",
                    "-nostdin",
                    "-y",
                    "-i",
                    stored_path.to_str().unwrap_or_default(),
                    "-map_metadata",
                    "-1",
                    "-vf",
                    &vf,
                    "-c:v",
                    "libx264",
                    "-preset",
                    "ultrafast",
                    "-crf",
                    "24",
                    "-g",
                    "15",
                    "-keyint_min",
                    "15",
                    "-colorspace",
                    "bt709",
                    "-color_primaries",
                    "bt709",
                    "-color_trc",
                    "bt709",
                    "-c:a",
                    "aac",
                    "-b:a",
                    "128k",
                    "-ar",
                    "48000",
                    "-threads",
                    "4",
                    "-movflags",
                    "+faststart",
                    proxy.to_str().unwrap_or_default(),
                ])
                .output(),
        )
        .await
        .context("540p proxy generation timed out")??;
        if !st.status.success() || !proxy.exists() {
            let err = String::from_utf8_lossy(&st.stderr);
            bail!(
                "Failed normalizing video proxy: {}",
                err.chars().take(200).collect::<String>()
            );
        }
    }
    out.proxy_path = Some(proxy.clone());

    // 2. Filmstrip sprite (10 columns x up to 12 rows = up to 120 tiles at 160x90)
    let dur_s = (info.duration_ms.unwrap_or(5000) as f64 / 1000.0).max(1.0);
    let total_tiles = ((dur_s / 2.0).ceil() as usize).clamp(4, 120);
    let cols = 10i64;
    let rows = ((total_tiles as i64) + cols - 1) / cols;
    let step_fps = (total_tiles as f64 / dur_s).clamp(0.05, 4.0);
    let sprite = cache_dir.join(format!("{}_filmstrip.jpg", sha256));
    if !sprite.exists() {
        let vf_sprite = format!(
            "fps={:.4},scale=160:90:force_original_aspect_ratio=decrease,pad=160:90:(ow-iw)/2:(oh-ih)/2,tile={}x{}",
            step_fps, cols, rows
        );
        let _ = tokio::time::timeout(
            std::time::Duration::from_secs(90),
            tokio::process::Command::new("ffmpeg")
                .args([
                    "-protocol_whitelist",
                    "file,pipe",
                    "-nostdin",
                    "-y",
                    "-i",
                    proxy.to_str().unwrap_or_default(),
                    "-frames:v",
                    "1",
                    "-vf",
                    &vf_sprite,
                    "-q:v",
                    "5",
                    sprite.to_str().unwrap_or_default(),
                ])
                .output(),
        )
        .await;
    }
    if sprite.exists() {
        out.filmstrip_path = Some(sprite);
        out.filmstrip_cols = Some(cols);
        out.filmstrip_rows = Some(rows);
    }

    // 3. Multi-res waveform JSON + 16kHz WAV + loudness
    let wf = cache_dir.join(format!("{}_waveform.json", sha256));
    if !wf.exists() {
        generate_waveform_json(&proxy, &wf).await.ok();
    }
    if wf.exists() {
        out.waveform_path = Some(wf);
    }

    let wav16 = cache_dir.join(format!("{}_16k.wav", sha256));
    if !wav16.exists() {
        let _ = tokio::time::timeout(
            std::time::Duration::from_secs(90),
            tokio::process::Command::new("ffmpeg")
                .args([
                    "-protocol_whitelist",
                    "file,pipe",
                    "-nostdin",
                    "-y",
                    "-i",
                    proxy.to_str().unwrap_or_default(),
                    "-vn",
                    "-ac",
                    "1",
                    "-ar",
                    "16000",
                    "-c:a",
                    "pcm_s16le",
                    wav16.to_str().unwrap_or_default(),
                ])
                .output(),
        )
        .await;
    }
    if wav16.exists() {
        out.audio_wav_path = Some(wav16);
    }
    out.loudness_lufs = crate::pipeline::qa::measure_loudness_lufs(&proxy).await;

    info!(
        "Normalized video asset sha={} ({}x{}, vfr={}, hdr={})",
        &sha256[..12],
        info.width.unwrap_or(0),
        info.height.unwrap_or(0),
        info.is_vfr,
        info.is_hdr
    );
    Ok(out)
}

pub fn dir_total_bytes(root: &Path) -> u64 {
    let Ok(rd) = std::fs::read_dir(root) else {
        return 0;
    };
    let mut sum = 0u64;
    for entry in rd.flatten() {
        let p = entry.path();
        if p.is_dir() {
            sum += dir_total_bytes(&p);
        } else if let Ok(m) = entry.metadata() {
            sum += m.len();
        }
    }
    sum
}

pub fn evict_cache_to_budget(dirs: &[PathBuf], budget_bytes: u64) -> u64 {
    let mut files: Vec<(PathBuf, u64, std::time::SystemTime)> = Vec::new();
    for root in dirs {
        if let Ok(rd) = std::fs::read_dir(root) {
            for e in rd.flatten() {
                let p = e.path();
                if p.is_file() {
                    if let Ok(m) = e.metadata() {
                        files.push((p, m.len(), m.modified().unwrap_or(std::time::UNIX_EPOCH)));
                    }
                }
            }
        }
    }
    let mut total: u64 = files.iter().map(|f| f.1).sum();
    if total <= budget_bytes {
        return 0;
    }
    files.sort_by_key(|f| f.2);
    let mut freed = 0u64;
    for (p, sz, _) in files {
        if total <= budget_bytes * 8 / 10 {
            break;
        }
        if std::fs::remove_file(&p).is_ok() {
            total = total.saturating_sub(sz);
            freed += sz;
        }
    }
    freed
}

pub fn clear_cache_dirs(dirs: &[PathBuf]) -> u64 {
    let mut freed = 0u64;
    for root in dirs {
        if let Ok(rd) = std::fs::read_dir(root) {
            for e in rd.flatten() {
                let p = e.path();
                if p.is_file() {
                    let sz = e.metadata().map(|m| m.len()).unwrap_or(0);
                    if std::fs::remove_file(&p).is_ok() {
                        freed += sz;
                    }
                }
            }
        }
    }
    freed
}

pub async fn quarantine_file(src: &Path, quarantine_dir: &Path, reason: &str) {
    tokio::fs::create_dir_all(quarantine_dir).await.ok();
    let id = uuid::Uuid::new_v4().simple().to_string();
    let dest = quarantine_dir.join(format!("{}.quarantined", id));
    let meta_path = quarantine_dir.join(format!("{}.quarantine.json", id));

    let bytes = tokio::fs::metadata(src).await.map(|m| m.len()).unwrap_or(0);
    if tokio::fs::rename(src, &dest).await.is_err() {
        if tokio::fs::copy(src, &dest).await.is_ok() {
            let _ = tokio::fs::remove_file(src).await;
        } else {
            let _ = tokio::fs::remove_file(src).await;
        }
    }

    // Ensure quarantined file has zero execute bits and restricted permissions
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&dest, std::fs::Permissions::from_mode(0o600));
    }
    #[cfg(not(unix))]
    {
        if let Ok(meta) = std::fs::metadata(&dest) {
            let mut perms = meta.permissions();
            perms.set_readonly(true);
            let _ = std::fs::set_permissions(&dest, perms);
        }
    }

    let now_epoch = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let entry = QuarantineEntry {
        id: id.clone(),
        reason: reason.chars().take(240).collect(),
        bytes,
        created_at_epoch: now_epoch,
    };
    if let Ok(json_bytes) = serde_json::to_vec(&entry) {
        let _ = tokio::fs::write(&meta_path, json_bytes).await;
    }

    cleanup_quarantine(
        quarantine_dir,
        DEFAULT_QUARANTINE_TTL_SECS,
        MAX_QUARANTINE_BYTES,
    );
    warn!(
        "Quarantined rejected upload ({}): {}",
        reason,
        dest.display()
    );
}

fn remove_quarantined_pair(quarantine_dir: &Path, id: &str) -> u64 {
    let mut freed = 0u64;
    let blob = quarantine_dir.join(format!("{}.quarantined", id));
    let meta = quarantine_dir.join(format!("{}.quarantine.json", id));
    for p in [&blob, &meta] {
        if let Ok(m) = std::fs::metadata(p) {
            freed += m.len();
            #[cfg(not(unix))]
            {
                let mut perms = m.permissions();
                perms.set_readonly(false);
                let _ = std::fs::set_permissions(p, perms);
            }
            let _ = std::fs::remove_file(p);
        }
    }
    freed
}

pub fn cleanup_quarantine(quarantine_dir: &Path, ttl_secs: u64, max_bytes: u64) -> (usize, u64) {
    let Ok(rd) = std::fs::read_dir(quarantine_dir) else {
        return (0, 0);
    };
    let now_epoch = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let mut deleted = 0usize;
    let mut freed = 0u64;
    let mut kept: Vec<(u64, u64, String)> = Vec::new(); // (created_at, bytes, id)

    for ent in rd.flatten() {
        let p = ent.path();
        if !p.is_file() {
            continue;
        }
        let fname = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if let Some(id) = fname.strip_suffix(".quarantined") {
            let meta_path = quarantine_dir.join(format!("{}.quarantine.json", id));
            let created = std::fs::read(&meta_path)
                .ok()
                .and_then(|b| serde_json::from_slice::<QuarantineEntry>(&b).ok())
                .map(|q| q.created_at_epoch)
                .unwrap_or_else(|| {
                    ent.metadata()
                        .and_then(|m| m.modified())
                        .ok()
                        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                        .map(|d| d.as_secs())
                        .unwrap_or(now_epoch)
                });
            let sz = ent.metadata().map(|m| m.len()).unwrap_or(0);
            if now_epoch.saturating_sub(created) >= ttl_secs {
                freed += remove_quarantined_pair(quarantine_dir, id);
                deleted += 1;
            } else {
                kept.push((created, sz, id.to_string()));
            }
        }
    }

    let mut total: u64 = kept.iter().map(|x| x.1).sum();
    kept.sort_by_key(|x| x.0);
    for (_, sz, id) in kept {
        if total <= max_bytes {
            break;
        }
        freed += remove_quarantined_pair(quarantine_dir, &id);
        deleted += 1;
        total = total.saturating_sub(sz);
    }
    (deleted, freed)
}

pub fn list_quarantine_entries(quarantine_dir: &Path) -> Vec<QuarantineEntry> {
    let Ok(rd) = std::fs::read_dir(quarantine_dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for ent in rd.flatten() {
        let p = ent.path();
        if p.extension().and_then(|e| e.to_str()) == Some("json") {
            if let Ok(raw) = std::fs::read(&p) {
                if let Ok(q) = serde_json::from_slice::<QuarantineEntry>(&raw) {
                    out.push(q);
                }
            }
        }
    }
    out.sort_by(|a, b| b.created_at_epoch.cmp(&a.created_at_epoch));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitizes_valid_and_rejects_traversal_and_controls() {
        assert_eq!(
            sanitize_display_filename("clip 01.mp4").unwrap(),
            "clip 01.mp4"
        );
        assert!(sanitize_display_filename("../../etc/passwd.mp4").is_err());
        assert!(sanitize_display_filename("/abs/path/video.mp4").is_err());
        assert!(sanitize_display_filename("C:\\Windows\\system.mp4").is_err());
        assert!(sanitize_display_filename("bad\u{202E}gp4.exe").is_err());
        assert!(sanitize_display_filename("null\0byte.mp4").is_err());
    }

    #[test]
    fn blocks_svg_exe_m3u8_and_concat_even_when_renamed() {
        assert!(reject_disallowed_headers(b"MZ\x90\x00\x03\x00").is_err());
        assert!(reject_disallowed_headers(b"<svg xmlns='http://www.w3.org/2000/svg'>").is_err());
        assert!(reject_disallowed_headers(b"#EXTM3U\n#EXT-X-TARGETDURATION:10\n").is_err());
        assert!(reject_disallowed_headers(b"ffconcat version 1.0\nfile '/etc/passwd'\n").is_err());
        assert!(reject_disallowed_headers(b"file '/etc/passwd'\n").is_err());
    }

    #[test]
    fn guards_png_and_gif_bombs_before_decode() {
        let mut big_png = b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR".to_vec();
        big_png.extend_from_slice(&30000u32.to_be_bytes());
        big_png.extend_from_slice(&30000u32.to_be_bytes());
        let (w, h) = parse_png_dims(&big_png).unwrap();
        assert!(check_image_bounds(w, h).is_err());

        // 700 tiny frames GIF bomb
        let mut gif = b"GIF89a".to_vec();
        gif.extend_from_slice(&10u16.to_le_bytes());
        gif.extend_from_slice(&10u16.to_le_bytes());
        gif.extend_from_slice(&[0u8, 0, 0]);
        for _ in 0..700 {
            gif.extend_from_slice(&[0x2C, 0, 0, 0, 0, 1, 0, 1, 0, 0, 2, 1, 0x44, 0]);
        }
        gif.push(0x3B);
        assert!(parse_gif_dims_and_frames(&gif).is_err());
    }

    #[test]
    fn rejects_invalid_font_headers() {
        assert!(parse_sfnt_or_woff2_font(b"not_a_font_file_1234").is_err());
        assert!(
            parse_sfnt_or_woff2_font(b"wOF2\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00").is_err()
        );
    }
}
