use crate::pipeline::templates::{resolve_template_with_intensity, EditPlan, TemplateDefinition};
use crate::pipeline::transcribe::DeepgramWord;
use anyhow::Result;
use std::path::{Path, PathBuf};

/// Caption template styles
#[derive(Debug, Clone)]
pub struct CaptionStyle {
    pub font_family: String,
    pub font_size: i32,
    pub primary_color: String, // ASS format: &H00BBGGRR&
    pub highlight_color: String,
    pub stroke_color: String,
    pub stroke_width: i32,
    pub show_hook_title: bool,
    pub uppercase: bool,
    pub word_pop: bool,
    pub background: bool,
    pub glow: bool,
    pub max_words_per_line: usize,
    pub position_y_frac: f64,
    pub animation: String, // karaoke_pop | bounce | shake | typewriter | slide_fade | static
    pub profanity_mask: bool,
    pub emphasis_words: Vec<String>,
}

/// Convert hex #RRGGBB to ASS &H00BBGGRR& format
fn hex_to_ass(hex: &str) -> String {
    let h = hex.trim_start_matches('#');
    if h.len() != 6 {
        return "&H00FFFFFF&".to_string();
    }
    let r = &h[0..2];
    let g = &h[2..4];
    let b = &h[4..6];
    format!("&H00{}{}{}&", b, g, r)
}

pub fn mask_profanity(word: &str) -> String {
    let lower = word.to_ascii_lowercase();
    let trimmed = lower.trim_matches(|c: char| !c.is_ascii_alphanumeric());
    let banned = [
        "fuck", "shit", "bitch", "asshole", "damn", "cunt", "bastard",
    ];
    if banned
        .iter()
        .any(|b| trimmed == *b || trimmed.starts_with(b))
        && word.len() >= 3
    {
        let mut chars = word.chars();
        let first = chars.next().unwrap_or('*');
        let stars: String = std::iter::repeat('*')
            .take(word.chars().count().saturating_sub(1))
            .collect();
        format!("{}{}", first, stars)
    } else {
        word.to_string()
    }
}

pub fn caption_style_from_template(
    tpl: &TemplateDefinition,
    plan: Option<&EditPlan>,
) -> CaptionStyle {
    let uppercase = tpl.caption_animation != "typewriter" && tpl.caption_animation != "slide_fade";
    let anim = tpl.caption_animation.clone();
    let emphasis_words = plan
        .map(|p| {
            p.emphasis_words
                .iter()
                .map(|e| e.word.to_ascii_lowercase())
                .collect()
        })
        .unwrap_or_default();
    let profanity_mask = plan.map(|p| p.profanity_mask).unwrap_or(false);
    CaptionStyle {
        font_family: tpl.font_family.clone(),
        font_size: tpl.font_size.max(32),
        primary_color: hex_to_ass(&tpl.primary_hex),
        highlight_color: hex_to_ass(&tpl.highlight_hex),
        stroke_color: hex_to_ass(&tpl.stroke_hex),
        stroke_width: if tpl.category == "Minimal Clean" {
            2
        } else {
            5
        },
        show_hook_title: false,
        uppercase,
        word_pop: anim != "static",
        background: matches!(
            tpl.category.as_str(),
            "Brutalist Framely"
                | "Documentary & Cinematic"
                | "News & Explainer"
                | "Product & Business"
        ),
        glow: tpl.category == "Gaming Hype" || tpl.category == "Motivational & Bold",
        max_words_per_line: tpl.words_per_line.max(2),
        position_y_frac: tpl.position_y_frac.clamp(0.55, 0.88),
        animation: anim,
        profanity_mask,
        emphasis_words,
    }
}

pub fn build_ass_from_edit_plan(
    clip_words: &[&DeepgramWord],
    clip_start_secs: f64,
    plan: &EditPlan,
    clip_duration: f64,
    width: u32,
    height: u32,
    font_size_override: Option<i32>,
) -> String {
    let tpl = resolve_template_with_intensity(&plan.template_id, &plan.intensity);
    let mut style = caption_style_from_template(&tpl, Some(plan));
    if let Some(fs) = font_size_override {
        style.font_size = fs.max(20);
    }
    build_ass_content(
        clip_words,
        clip_start_secs,
        &style,
        plan.hook_text.as_deref(),
        clip_duration,
        width,
        height,
    )
}

pub fn get_caption_style(
    template: &str,
    font_family: &str,
    font_size: i32,
    font_color: &str,
) -> CaptionStyle {
    // Support matching any 30+ template ID directly first
    let known_ids = [
        "bold-pop",
        "clean-minimal",
        "karaoke-highlight",
        "neon-glow",
        "podcast-dark",
        "mrbeast-punch",
        "apple-editorial",
        "framely-brutal-pink",
    ];
    if known_ids.contains(&template) || template.contains('-') {
        let tpl = resolve_template_with_intensity(template, "balanced");
        let mut st = caption_style_from_template(&tpl, None);
        if font_size > 0 {
            st.font_size = font_size.max(20);
        }
        return st;
    }
    match template {
        "bold" | "hormozi" => CaptionStyle {
            font_family: "THEBOLDFONT".to_string(),
            font_size: 48,
            primary_color: hex_to_ass("#FFFFFF"),
            highlight_color: hex_to_ass("#00FF66"),
            stroke_color: hex_to_ass("#000000"),
            stroke_width: 5,
            show_hook_title: false,
            uppercase: true,
            word_pop: true,
            background: false,
            glow: false,
            max_words_per_line: 3,
            position_y_frac: 0.74,
            animation: "karaoke_pop".into(),
            profanity_mask: false,
            emphasis_words: Vec::new(),
        },
        "vibrant" | "mrbeast" => CaptionStyle {
            font_family: "THEBOLDFONT".to_string(),
            font_size: 52,
            primary_color: hex_to_ass("#FFFF00"),
            highlight_color: hex_to_ass("#FF2D2D"),
            stroke_color: hex_to_ass("#000000"),
            stroke_width: 6,
            show_hook_title: false,
            uppercase: true,
            word_pop: true,
            background: false,
            glow: false,
            max_words_per_line: 3,
            position_y_frac: 0.70,
            animation: "bounce".into(),
            profanity_mask: false,
            emphasis_words: Vec::new(),
        },
        "tiktok" => CaptionStyle {
            font_family: "TikTokSans-Regular".to_string(),
            font_size: 44,
            primary_color: hex_to_ass("#FFFFFF"),
            highlight_color: hex_to_ass("#FE2C55"),
            stroke_color: hex_to_ass("#000000"),
            stroke_width: 4,
            show_hook_title: false,
            uppercase: true,
            word_pop: true,
            background: false,
            glow: false,
            max_words_per_line: 4,
            position_y_frac: 0.78,
            animation: "karaoke_pop".into(),
            profanity_mask: false,
            emphasis_words: Vec::new(),
        },
        "neon" => CaptionStyle {
            font_family: "THEBOLDFONT".to_string(),
            font_size: 46,
            primary_color: hex_to_ass("#00FFFF"),
            highlight_color: hex_to_ass("#FF00FF"),
            stroke_color: hex_to_ass("#002A6B"),
            stroke_width: 3,
            show_hook_title: false,
            uppercase: true,
            word_pop: true,
            background: false,
            glow: true,
            max_words_per_line: 4,
            position_y_frac: 0.76,
            animation: "karaoke_pop".into(),
            profanity_mask: false,
            emphasis_words: Vec::new(),
        },
        "podcast" => CaptionStyle {
            font_family: "TikTokSans-Regular".to_string(),
            font_size: 40,
            primary_color: hex_to_ass("#FFFFFF"),
            highlight_color: hex_to_ass("#FFB800"),
            stroke_color: hex_to_ass("#1A1A1A"),
            stroke_width: 3,
            show_hook_title: false,
            uppercase: true,
            word_pop: false,
            background: true,
            glow: false,
            max_words_per_line: 5,
            position_y_frac: 0.80,
            animation: "slide_fade".into(),
            profanity_mask: false,
            emphasis_words: Vec::new(),
        },
        "minimal" => CaptionStyle {
            font_family: "TikTokSans-Regular".to_string(),
            font_size: 38,
            primary_color: hex_to_ass("#FFFFFF"),
            highlight_color: hex_to_ass("#FFFFFF"),
            stroke_color: hex_to_ass("#000000"),
            stroke_width: 1,
            show_hook_title: false,
            uppercase: true,
            word_pop: false,
            background: true,
            glow: false,
            max_words_per_line: 6,
            position_y_frac: 0.82,
            animation: "slide_fade".into(),
            profanity_mask: false,
            emphasis_words: Vec::new(),
        },
        "cinematic" => CaptionStyle {
            font_family: "THEBOLDFONT".to_string(),
            font_size: 44,
            primary_color: hex_to_ass("#FFD700"),
            highlight_color: hex_to_ass("#FFFFFF"),
            stroke_color: hex_to_ass("#000000"),
            stroke_width: 4,
            show_hook_title: false,
            uppercase: true,
            word_pop: true,
            background: false,
            glow: false,
            max_words_per_line: 4,
            position_y_frac: 0.75,
            animation: "slide_fade".into(),
            profanity_mask: false,
            emphasis_words: Vec::new(),
        },
        "cyber" => CaptionStyle {
            font_family: "THEBOLDFONT".to_string(),
            font_size: 48,
            primary_color: hex_to_ass("#39FF14"),
            highlight_color: hex_to_ass("#00FFFF"),
            stroke_color: hex_to_ass("#000000"),
            stroke_width: 5,
            show_hook_title: false,
            uppercase: true,
            word_pop: true,
            background: false,
            glow: true,
            max_words_per_line: 3,
            position_y_frac: 0.76,
            animation: "shake".into(),
            profanity_mask: false,
            emphasis_words: Vec::new(),
        },
        "clean" => CaptionStyle {
            font_family: "TikTokSans-Regular".to_string(),
            font_size: 42,
            primary_color: hex_to_ass("#FFFFFF"),
            highlight_color: hex_to_ass("#FFE000"),
            stroke_color: hex_to_ass("#000000"),
            stroke_width: 3,
            show_hook_title: false,
            uppercase: true,
            word_pop: true,
            background: true,
            glow: false,
            max_words_per_line: 4,
            position_y_frac: 0.78,
            animation: "karaoke_pop".into(),
            profanity_mask: false,
            emphasis_words: Vec::new(),
        },
        "typewriter" | "mono" => CaptionStyle {
            font_family: "JetBrainsMono-Bold".to_string(),
            font_size: 38,
            primary_color: hex_to_ass("#FBF3E4"),
            highlight_color: hex_to_ass("#EB64B6"),
            stroke_color: hex_to_ass("#0B0D0B"),
            stroke_width: 3,
            show_hook_title: false,
            uppercase: false,
            word_pop: true,
            background: true,
            glow: false,
            max_words_per_line: 4,
            position_y_frac: 0.78,
            animation: "typewriter".into(),
            profanity_mask: false,
            emphasis_words: Vec::new(),
        },
        "bounce" | "gaming" => CaptionStyle {
            font_family: "Anton".to_string(),
            font_size: 52,
            primary_color: hex_to_ass("#FFFFFF"),
            highlight_color: hex_to_ass("#FF2D2D"),
            stroke_color: hex_to_ass("#000000"),
            stroke_width: 6,
            show_hook_title: false,
            uppercase: true,
            word_pop: true,
            background: false,
            glow: false,
            max_words_per_line: 3,
            position_y_frac: 0.72,
            animation: "bounce".into(),
            profanity_mask: false,
            emphasis_words: Vec::new(),
        },
        "fade" | "editorial" | "subtitle" => CaptionStyle {
            font_family: "Inter".to_string(),
            font_size: 38,
            primary_color: hex_to_ass("#FFFFFF"),
            highlight_color: hex_to_ass("#F3E7CF"),
            stroke_color: hex_to_ass("#000000"),
            stroke_width: 2,
            show_hook_title: false,
            uppercase: false,
            word_pop: false,
            background: true,
            glow: false,
            max_words_per_line: 6,
            position_y_frac: 0.84,
            animation: "slide_fade".into(),
            profanity_mask: false,
            emphasis_words: Vec::new(),
        },
        "boxed" | "retro" | "highlight" | "outline" => CaptionStyle {
            font_family: "SpaceGrotesk-Bold".to_string(),
            font_size: 46,
            primary_color: hex_to_ass("#FBF3E4"),
            highlight_color: hex_to_ass("#EB64B6"),
            stroke_color: hex_to_ass("#0B0D0B"),
            stroke_width: 5,
            show_hook_title: false,
            uppercase: true,
            word_pop: true,
            background: true,
            glow: false,
            max_words_per_line: 4,
            position_y_frac: 0.76,
            animation: "karaoke_pop".into(),
            profanity_mask: false,
            emphasis_words: Vec::new(),
        },
        _ => CaptionStyle {
            font_family: font_family.to_string(),
            font_size: font_size.max(44),
            primary_color: hex_to_ass(font_color),
            highlight_color: hex_to_ass("#FFE000"),
            stroke_color: hex_to_ass("#000000"),
            stroke_width: 4,
            show_hook_title: false,
            uppercase: true,
            word_pop: true,
            background: false,
            glow: false,
            max_words_per_line: 4,
            position_y_frac: 0.80,
            animation: "karaoke_pop".into(),
            profanity_mask: false,
            emphasis_words: Vec::new(),
        },
    }
}

pub fn ass_timestamp(secs: f64) -> String {
    let s = secs.max(0.0);
    let h = (s / 3600.0) as u64;
    let m = ((s % 3600.0) / 60.0) as u64;
    let sec = s % 60.0;
    format!("{}:{:02}:{:05.2}", h, m, sec)
}

pub fn escape_ass(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace('{', "\\{")
        .replace('}', "\\}")
}

/// Build ASS karaoke subtitle script content without spawning FFmpeg.
pub fn build_ass_content(
    clip_words: &[&DeepgramWord],
    clip_start_secs: f64,
    style: &CaptionStyle,
    hook_title: Option<&str>,
    clip_duration: f64,
    width: u32,
    height: u32,
) -> String {
    let y_pos = (height as f64 * style.position_y_frac) as u32;

    // Build ASS header
    let mut ass = format!(
        r#"[Script Info]
ScriptType: v4.00+
PlayResX: {}
PlayResY: {}
WrapStyle: 2
ScaledBorderAndShadow: yes

[V4+ Styles]
Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding
Style: Default,{},{},{},&H00000000,{},{},1,0,0,0,100,100,0,0,1,{},0,5,60,60,60,1

[Events]
Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text
"#,
        width,
        height,
        style.font_family,
        style.font_size,
        style.primary_color,
        style.stroke_color,
        if style.background {
            "&H99000000"
        } else {
            "&H00000000"
        },
        style.stroke_width,
    );

    // Hook title banner (only shown if show_hook_title is explicitly enabled)
    if style.show_hook_title {
        if let Some(title) = hook_title {
            let title_text = if style.uppercase {
                title.to_uppercase()
            } else {
                title.to_string()
            };
            let title_end = clip_duration.min(4.0);
            let title_y = (height as f64 * 0.07) as u32;
            ass.push_str(&format!(
                "Dialogue: 0,{},{},Default,,0,0,0,,{{\\pos({},{})\\c{}\\fs{}\\bord3\\shad2}}{}\n",
                ass_timestamp(0.0),
                ass_timestamp(title_end),
                width / 2,
                title_y,
                hex_to_ass("#FFE000"),
                (style.font_size as f64 * 0.85) as i32,
                escape_ass(&title_text)
            ));
        }
    }

    // Word-by-word karaoke captions
    let mut line_words: Vec<&DeepgramWord> = Vec::new();
    for word in clip_words {
        let ws = word.start - clip_start_secs;
        if ws < 0.0 {
            continue;
        }

        line_words.push(word);

        if line_words.len() >= style.max_words_per_line {
            flush_caption_line(&mut ass, &line_words, clip_start_secs, style, y_pos, width);
            line_words.clear();
        }
    }
    if !line_words.is_empty() {
        flush_caption_line(&mut ass, &line_words, clip_start_secs, style, y_pos, width);
    }

    ass
}

/// Burn ASS karaoke subtitles into a clip using FFmpeg
pub async fn burn_captions(
    input: &Path,
    output_dir: &Path,
    clip_words: &[&DeepgramWord],
    clip_start_secs: f64,
    style: &CaptionStyle,
    hook_title: Option<&str>,
    clip_duration: f64,
    width: u32,
    height: u32,
) -> Result<PathBuf> {
    tokio::fs::create_dir_all(output_dir).await?;
    let ass_path = output_dir.join(format!("captions_{}.ass", uuid::Uuid::new_v4()));
    let output_path = output_dir.join(format!("captioned_{}.mp4", uuid::Uuid::new_v4()));
    let ass = build_ass_content(
        clip_words,
        clip_start_secs,
        style,
        hook_title,
        clip_duration,
        width,
        height,
    );
    tokio::fs::write(&ass_path, &ass).await?;

    // Escape path for FFmpeg subtitles filter
    let ass_escaped = ass_path
        .to_str()
        .unwrap()
        .replace('\\', "/")
        .replace(':', "\\:");

    let status = tokio::process::Command::new("ffmpeg")
        .args([
            "-y",
            "-i",
            input.to_str().unwrap(),
            "-vf",
            &format!("subtitles=filename='{}'", ass_escaped),
            "-c:v",
            "libx264",
            "-preset",
            "fast",
            "-crf",
            "18",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "copy",
            "-movflags",
            "+faststart",
            output_path.to_str().unwrap(),
        ])
        .status()
        .await?;

    tokio::fs::remove_file(&ass_path).await.ok();

    if !status.success() {
        anyhow::bail!("FFmpeg subtitle burn failed");
    }
    Ok(output_path)
}

fn flush_caption_line(
    ass: &mut String,
    words: &[&DeepgramWord],
    clip_start: f64,
    style: &CaptionStyle,
    y_pos: u32,
    width: u32,
) {
    if words.is_empty() {
        return;
    }

    let format_word = |w: &DeepgramWord| -> String {
        let raw_t = w.punctuated_word.as_deref().unwrap_or(&w.word);
        let cleaned = if style.profanity_mask {
            mask_profanity(raw_t)
        } else {
            raw_t.to_string()
        };
        if style.uppercase {
            cleaned.to_uppercase()
        } else {
            cleaned
        }
    };

    if style.word_pop && style.animation != "slide_fade" && style.animation != "static" {
        for (i, target_word) in words.iter().enumerate() {
            let ws = (target_word.start - clip_start).max(0.0);
            let we = (target_word.end - clip_start).max(ws + 0.12);

            let mut line_formatted = String::new();
            for (j, w) in words.iter().enumerate() {
                if style.animation == "typewriter" && j > i {
                    continue;
                }
                let text = format_word(w);
                let is_emph = style
                    .emphasis_words
                    .iter()
                    .any(|e| !e.is_empty() && text.to_ascii_lowercase().contains(e.as_str()));

                if i == j {
                    let active_tag = match style.animation.as_str() {
                        "bounce" => format!(
                            "{{\\c{}\\fscx100\\fscy100\\t(0,110,\\fscx128\\fscy128)\\t(110,240,\\fscx108\\fscy108)}}{}{{\\r}} ",
                            style.highlight_color,
                            escape_ass(&text)
                        ),
                        "shake" => format!(
                            "{{\\c{}\\fscx116\\fscy116\\frz3\\t(0,75,\\frz-3)\\t(75,150,\\frz0)}}{}{{\\r}} ",
                            style.highlight_color,
                            escape_ass(&text)
                        ),
                        _ => format!(
                            "{{\\c{}\\fscx{}\\fscy{}}}{}{{\\r}} ",
                            style.highlight_color,
                            if is_emph { 124 } else { 114 },
                            if is_emph { 124 } else { 114 },
                            escape_ass(&text)
                        ),
                    };
                    line_formatted.push_str(&active_tag);
                } else {
                    let color = if is_emph {
                        &style.highlight_color
                    } else {
                        &style.primary_color
                    };
                    line_formatted.push_str(&format!("{{\\c{}}}{} ", color, escape_ass(&text)));
                }
            }

            ass.push_str(&format!(
                "Dialogue: 0,{},{},Default,,0,0,0,,{{\\pos({},{})}}{}\n",
                ass_timestamp(ws),
                ass_timestamp(we),
                width / 2,
                y_pos,
                line_formatted.trim_end()
            ));
        }
    } else {
        let line_start = words.first().unwrap().start - clip_start;
        let line_end = words.last().unwrap().end - clip_start;
        let full_line: String = words
            .iter()
            .map(|w| format_word(*w))
            .collect::<Vec<_>>()
            .join(" ");
        let fade_tag = if style.animation == "slide_fade" {
            "\\fad(120,90)"
        } else {
            ""
        };

        ass.push_str(&format!(
            "Dialogue: 0,{},{},Default,,0,0,0,,{{\\pos({},{}){}\\c{}}}{}\n",
            ass_timestamp(line_start.max(0.0)),
            ass_timestamp(line_end.max(line_start + 0.15)),
            width / 2,
            y_pos,
            fade_tag,
            style.primary_color,
            escape_ass(&full_line)
        ));
    }
}

pub fn get_clip_words<'a>(
    all_words: &'a [crate::pipeline::transcribe::DeepgramWord],
    start_secs: f64,
    end_secs: f64,
) -> Vec<&'a DeepgramWord> {
    all_words
        .iter()
        .filter(|w| w.start >= start_secs && w.end <= end_secs + 0.5)
        .collect()
}
