use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TemplateDefinition {
    pub id: String,
    pub name: String,
    pub category: String,
    pub description: String,
    pub font_family: String,
    pub font_size: i32,
    pub primary_hex: String,
    pub highlight_hex: String,
    pub stroke_hex: String,
    pub caption_animation: String,
    pub words_per_line: usize,
    pub position_y_frac: f64,
    pub default_layout: String,
    pub color_grade: String,
    pub zoom_punch: bool,
    pub fade_transitions: bool,
    pub progress_bar: bool,
    pub hook_card: bool,
    pub lower_third: bool,
    pub music_mood: String,
    pub sfx_cue: String,
    pub trim_silences: bool,
    pub supports_rich_overlay: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EmphasisCue {
    pub word: String,
    pub at_sec: Option<f64>,
    pub color_hex: Option<String>,
    pub scale_pct: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ZoomCue {
    pub at_sec: f64,
    pub duration_sec: Option<f64>,
    pub scale: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SfxCue {
    pub at_sec: f64,
    pub cue: String, // "whoosh" | "pop" | "ding"
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrollCue {
    pub at_sec: f64,
    pub duration_sec: f64,
    pub query: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EditPlan {
    pub template_id: String,
    pub intensity: String, // "clean" | "balanced" | "hyped"
    pub hook_text: Option<String>,
    pub lower_third_name: Option<String>,
    #[serde(default)]
    pub emphasis_words: Vec<EmphasisCue>,
    #[serde(default)]
    pub zoom_cues: Vec<ZoomCue>,
    #[serde(default)]
    pub sfx_cues: Vec<SfxCue>,
    #[serde(default)]
    pub broll_queries: Vec<BrollCue>,
    pub music_mood: Option<String>,
    pub transition: Option<String>,
    pub color_grade: Option<String>,
    #[serde(default)]
    pub profanity_mask: bool,
    #[serde(default)]
    pub trim_silences: bool,
    #[serde(default)]
    pub auto_emoji: bool,
    pub progress_bar: Option<bool>,
}

fn tpl(
    id: &str,
    name: &str,
    category: &str,
    desc: &str,
    font: &str,
    primary: &str,
    highlight: &str,
    anim: &str,
    wpl: usize,
    layout: &str,
    grade: &str,
    zoom: bool,
    bar: bool,
    hook: bool,
    lower: bool,
    mood: &str,
    sfx: &str,
) -> TemplateDefinition {
    TemplateDefinition {
        id: id.into(),
        name: name.into(),
        category: category.into(),
        description: desc.into(),
        font_family: font.into(),
        font_size: 46,
        primary_hex: primary.into(),
        highlight_hex: highlight.into(),
        stroke_hex: "#0B0D0B".into(),
        caption_animation: anim.into(),
        words_per_line: wpl,
        position_y_frac: 0.76,
        default_layout: layout.into(),
        color_grade: grade.into(),
        zoom_punch: zoom,
        fade_transitions: true,
        progress_bar: bar,
        hook_card: hook,
        lower_third: lower,
        music_mood: mood.into(),
        sfx_cue: sfx.into(),
        trim_silences: false,
        supports_rich_overlay: false,
    }
}

/// Curated catalog of 30 original Short-form templates across 10 categories (each works in clean/balanced/hyped intensity).
pub fn builtin_templates() -> Vec<TemplateDefinition> {
    vec![
        // 1. Podcast & Interview
        tpl(
            "podcast-duo-clean",
            "Podcast Duo Clean",
            "Podcast & Interview",
            "Dual speaker framing with warm grade & lower-third",
            "Inter",
            "#FBF3E4",
            "#EB64B6",
            "karaoke_pop",
            4,
            "fit",
            "warm",
            false,
            false,
            true,
            true,
            "lofi",
            "none",
        ),
        tpl(
            "podcast-host-pop",
            "Podcast Host Pop",
            "Podcast & Interview",
            "Punchy karaoke pop subtitles with active zoom beats",
            "Montserrat",
            "#FFFFFF",
            "#FFE000",
            "karaoke_pop",
            3,
            "full",
            "clean",
            true,
            false,
            true,
            true,
            "chill",
            "pop",
        ),
        tpl(
            "podcast-split-spotlight",
            "Split Spotlight",
            "Podcast & Interview",
            "Top-bottom speaker clarity with pink accent bar",
            "Space Grotesk",
            "#FBF3E4",
            "#EB64B6",
            "bounce",
            3,
            "fit",
            "clean",
            true,
            true,
            true,
            true,
            "lofi",
            "whoosh",
        ),
        // 2. Talking Head & Educator
        tpl(
            "educator-clarity",
            "Educator Clarity",
            "Talking Head & Educator",
            "Crisp uppercase callouts, tight pacing, clean grade",
            "Inter",
            "#FFFFFF",
            "#00E5FF",
            "karaoke_pop",
            4,
            "full",
            "clean",
            true,
            true,
            true,
            true,
            "ambient",
            "ding",
        ),
        tpl(
            "bold-pop",
            "Bold Pop",
            "Talking Head & Educator",
            "High-contrast 2-word impact with punch-in zoom",
            "Anton",
            "#FFFFFF",
            "#FFE000",
            "bounce",
            2,
            "full",
            "vivid",
            true,
            true,
            true,
            false,
            "upbeat",
            "pop",
        ),
        tpl(
            "whiteboard-punch",
            "Whiteboard Punch",
            "Talking Head & Educator",
            "Typewriter crisp phrasing with lower-third cue",
            "Space Grotesk",
            "#FBF3E4",
            "#EB64B6",
            "typewriter",
            4,
            "fit",
            "clean",
            false,
            true,
            true,
            true,
            "ambient",
            "ding",
        ),
        // 3. Gaming Hype
        tpl(
            "gaming-rage-pop",
            "Gaming Hype Pop",
            "Gaming Hype",
            "Rapid shake + neon green pop for highlight clips",
            "Anton",
            "#FFFFFF",
            "#39FF14",
            "shake",
            2,
            "full",
            "vivid",
            true,
            true,
            true,
            false,
            "synth",
            "whoosh",
        ),
        tpl(
            "neon-arcade",
            "Neon Arcade",
            "Gaming Hype",
            "Vibrant cyan/pink karaoke highlight with whip cuts",
            "Poppins",
            "#FFFFFF",
            "#FF3CA6",
            "karaoke_pop",
            3,
            "full",
            "vivid",
            true,
            true,
            true,
            false,
            "synth",
            "pop",
        ),
        tpl(
            "combo-shake",
            "Combo Streak",
            "Gaming Hype",
            "1-2 word rapid kinetic bounce with vivid contrast",
            "Bebas Neue",
            "#FFE000",
            "#FF3366",
            "bounce",
            2,
            "full",
            "vivid",
            true,
            true,
            true,
            false,
            "electronic",
            "ding",
        ),
        // 4. News & Explainer
        tpl(
            "news-breaking-lower",
            "Breaking Explainer",
            "News & Explainer",
            "Broadcast lower-third + crisp clean line captions",
            "Inter",
            "#FFFFFF",
            "#FF4444",
            "slide_fade",
            5,
            "fit",
            "clean",
            false,
            true,
            true,
            true,
            "pulse",
            "whoosh",
        ),
        tpl(
            "explainer-kinetic",
            "Kinetic Fact Drop",
            "News & Explainer",
            "Highlighted stat emphasis with clean slide transitions",
            "Montserrat",
            "#FBF3E4",
            "#FFE000",
            "karaoke_pop",
            4,
            "fit",
            "cinematic",
            true,
            true,
            true,
            false,
            "ambient",
            "ding",
        ),
        tpl(
            "headline-ticker",
            "Headline Ticker",
            "News & Explainer",
            "Top hook headline banner + bottom timeline bar",
            "Space Grotesk",
            "#FFFFFF",
            "#EB64B6",
            "typewriter",
            4,
            "fit",
            "clean",
            false,
            true,
            true,
            true,
            "pulse",
            "none",
        ),
        // 5. Motivational & Bold
        tpl(
            "hormozi-impact",
            "Big Impact",
            "Motivational & Bold",
            "Heavy centered 2-word stack with yellow/green emphasis",
            "Anton",
            "#FFFFFF",
            "#FFE000",
            "bounce",
            2,
            "full",
            "cinematic",
            true,
            false,
            true,
            false,
            "cinematic",
            "whoosh",
        ),
        tpl(
            "big-word-highlight",
            "Big Word Highlight",
            "Motivational & Bold",
            "Boxed single active word highlight for maximum scroll stop",
            "Bebas Neue",
            "#FFFFFF",
            "#00FFA3",
            "karaoke_pop",
            2,
            "full",
            "vivid",
            true,
            true,
            true,
            false,
            "cinematic",
            "pop",
        ),
        tpl(
            "amber-thunder",
            "Amber Thunder",
            "Motivational & Bold",
            "Warm punch grade with shake emphasis on key claims",
            "Anton",
            "#FBF3E4",
            "#FF9900",
            "shake",
            3,
            "full",
            "warm",
            true,
            true,
            true,
            false,
            "cinematic",
            "whoosh",
        ),
        // 6. Documentary & Cinematic
        tpl(
            "cinematic-lower-third",
            "Cinematic Lower-Third",
            "Documentary & Cinematic",
            "Filmic contrast grade, subtle serif-feel lower fade",
            "Inter",
            "#FBF3E4",
            "#E6C27A",
            "slide_fade",
            5,
            "fit",
            "cinematic",
            false,
            false,
            false,
            true,
            "cinematic",
            "none",
        ),
        tpl(
            "docu-noir",
            "Docu Noir",
            "Documentary & Cinematic",
            "High-contrast monochrome grade with crisp white text",
            "Montserrat",
            "#FFFFFF",
            "#EB64B6",
            "typewriter",
            4,
            "fit",
            "mono",
            false,
            true,
            true,
            true,
            "ambient",
            "none",
        ),
        tpl(
            "warm-anamorphic",
            "Warm Storyteller",
            "Documentary & Cinematic",
            "Warm color balance + slow zoom push-in",
            "Poppins",
            "#FBF3E4",
            "#FFAA44",
            "slide_fade",
            4,
            "fit",
            "warm",
            true,
            false,
            true,
            true,
            "lofi",
            "none",
        ),
        // 7. Comedy & Meme
        tpl(
            "comic-burst",
            "Comic Burst",
            "Comedy & Meme",
            "Bouncy comic pop + auto emoji + whip cut",
            "Poppins",
            "#FFFFFF",
            "#FFE000",
            "bounce",
            2,
            "full",
            "vivid",
            true,
            false,
            true,
            false,
            "quirky",
            "pop",
        ),
        tpl(
            "typewriter-snappy",
            "Snappy Deadpan",
            "Comedy & Meme",
            "Fast silence-trimmed timing with typewriter captions",
            "Space Grotesk",
            "#FFFFFF",
            "#EB64B6",
            "typewriter",
            3,
            "full",
            "clean",
            true,
            false,
            false,
            false,
            "none",
            "pop",
        ),
        tpl(
            "reaction-bounce",
            "Reaction Bounce",
            "Comedy & Meme",
            "Vibrant color pop + shake cue on punchline",
            "Anton",
            "#FFFFFF",
            "#00E5FF",
            "shake",
            2,
            "fit",
            "vivid",
            true,
            true,
            true,
            false,
            "quirky",
            "ding",
        ),
        // 8. Product & Business
        tpl(
            "saas-clean-card",
            "Product Demo Card",
            "Product & Business",
            "Crisp Fit frame preserving screen share UI + top hook",
            "Inter",
            "#FBF3E4",
            "#EB64B6",
            "karaoke_pop",
            4,
            "fit",
            "clean",
            false,
            true,
            true,
            true,
            "lofi",
            "ding",
        ),
        tpl(
            "founder-metrics",
            "Founder Metrics",
            "Product & Business",
            "Highlights revenue/growth numbers with clean punch zoom",
            "Space Grotesk",
            "#FFFFFF",
            "#00E5FF",
            "karaoke_pop",
            3,
            "full",
            "clean",
            true,
            true,
            true,
            true,
            "ambient",
            "pop",
        ),
        tpl(
            "pitch-minimal",
            "Pitch Deck Minimal",
            "Product & Business",
            "Executive brutalist typography over landscape slides",
            "Inter",
            "#0B0D0B",
            "#EB64B6",
            "slide_fade",
            4,
            "fit",
            "clean",
            false,
            true,
            true,
            true,
            "lofi",
            "none",
        ),
        // 9. Minimal Clean
        tpl(
            "minimal-whisper",
            "Minimal Whisper",
            "Minimal Clean",
            "Quiet clean framing, soft lower caption, zero clutter",
            "Inter",
            "#FBF3E4",
            "#FFFFFF",
            "slide_fade",
            5,
            "full",
            "clean",
            false,
            false,
            false,
            false,
            "none",
            "none",
        ),
        tpl(
            "editorial-clean",
            "Editorial Clean",
            "Minimal Clean",
            "Crisp editorial fade lines + gentle loudness balance",
            "Poppins",
            "#FFFFFF",
            "#FBF3E4",
            "slide_fade",
            5,
            "fit",
            "clean",
            false,
            false,
            false,
            true,
            "ambient",
            "none",
        ),
        tpl(
            "subtle-glass",
            "Subtle Glow",
            "Minimal Clean",
            "Soft highlight word box with clean audio mix",
            "Inter",
            "#FFFFFF",
            "#A78BFA",
            "karaoke_pop",
            4,
            "full",
            "clean",
            false,
            false,
            false,
            false,
            "lofi",
            "none",
        ),
        // 10. Brutalist Framely
        tpl(
            "framely-brutal-pink",
            "Framely Brutal Pink",
            "Brutalist Framely",
            "Cream/Black/Pink brutalist hook card + bottom bar",
            "Space Grotesk",
            "#FBF3E4",
            "#EB64B6",
            "karaoke_pop",
            3,
            "fit",
            "clean",
            true,
            true,
            true,
            true,
            "lofi",
            "pop",
        ),
        tpl(
            "framely-halftone-pop",
            "Halftone Pop",
            "Brutalist Framely",
            "Signature Framely bold stacked captions + zoom punch",
            "Anton",
            "#FFFFFF",
            "#EB64B6",
            "bounce",
            2,
            "full",
            "vivid",
            true,
            true,
            true,
            false,
            "upbeat",
            "whoosh",
        ),
        tpl(
            "framely-black-cream",
            "Black & Cream Classic",
            "Brutalist Framely",
            "High-contrast Cream ink with Black stroke & pink bar",
            "Space Grotesk",
            "#FBF3E4",
            "#EB64B6",
            "typewriter",
            3,
            "fit",
            "clean",
            true,
            true,
            true,
            true,
            "lofi",
            "ding",
        ),
    ]
}

pub fn find_template(id: &str) -> TemplateDefinition {
    let all = builtin_templates();
    all.into_iter().find(|t| t.id == id).unwrap_or_else(|| {
        builtin_templates()
            .into_iter()
            .find(|t| t.id == "framely-brutal-pink")
            .unwrap()
    })
}

/// Apply Clean / Balanced / Hyped intensity multiplier onto a template.
pub fn resolve_template_with_intensity(template_id: &str, intensity: &str) -> TemplateDefinition {
    let mut t = find_template(template_id);
    match intensity {
        "clean" => {
            t.zoom_punch = false;
            t.progress_bar = false;
            t.sfx_cue = "none".into();
            t.font_size = 40;
            if t.caption_animation == "shake" || t.caption_animation == "bounce" {
                t.caption_animation = "karaoke_pop".into();
            }
        }
        "hyped" => {
            t.zoom_punch = true;
            t.progress_bar = true;
            t.hook_card = true;
            t.font_size = 52;
            if t.words_per_line > 3 {
                t.words_per_line = 2;
            }
            if t.sfx_cue == "none" {
                t.sfx_cue = "pop".into();
            }
        }
        _ => {}
    }
    t
}

/// Strictly validate an agent/LLM EditPlan against safety & schema rules, filling defaults from template.
pub fn validate_edit_plan(val: &Value) -> Result<EditPlan> {
    let mut plan: EditPlan = serde_json::from_value(val.clone())?;
    if !matches!(plan.intensity.as_str(), "clean" | "balanced" | "hyped") {
        plan.intensity = "balanced".into();
    }
    let tpl_def = resolve_template_with_intensity(&plan.template_id, &plan.intensity);
    plan.template_id = tpl_def.id.clone();

    if let Some(ref h) = plan.hook_text {
        if h.len() > 120 || h.contains("`") || h.contains("$(") {
            bail!("Unsafe or oversized hook_text rejected");
        }
    }
    if let Some(ref cg) = plan.color_grade {
        if !matches!(
            cg.as_str(),
            "clean" | "warm" | "cinematic" | "vivid" | "mono"
        ) {
            bail!("Unsupported color_grade '{}'", cg);
        }
    }
    for sfx in &plan.sfx_cues {
        if !matches!(sfx.cue.as_str(), "whoosh" | "pop" | "ding" | "none") {
            bail!("Unsupported SFX cue '{}'", sfx.cue);
        }
    }
    if plan.emphasis_words.len() > 25 {
        plan.emphasis_words.truncate(25);
    }
    if plan.zoom_cues.len() > 15 {
        plan.zoom_cues.truncate(15);
    }
    Ok(plan)
}

pub fn edit_plan_json_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "template_id": { "type": "string" },
            "intensity": { "type": "string", "enum": ["clean", "balanced", "hyped"] },
            "hook_text": { "type": "string" },
            "lower_third_name": { "type": "string" },
            "emphasis_words": { "type": "array", "items": { "type": "object", "properties": { "word": { "type": "string" }, "at_sec": { "type": "number" }, "color_hex": { "type": "string" } }, "required": ["word"] } },
            "zoom_cues": { "type": "array", "items": { "type": "object", "properties": { "at_sec": { "type": "number" }, "scale": { "type": "number" } }, "required": ["at_sec"] } },
            "sfx_cues": { "type": "array", "items": { "type": "object", "properties": { "at_sec": { "type": "number" }, "cue": { "type": "string", "enum": ["whoosh", "pop", "ding"] } }, "required": ["at_sec", "cue"] } },
            "color_grade": { "type": "string", "enum": ["clean", "warm", "cinematic", "vivid", "mono"] },
            "trim_silences": { "type": "boolean" },
            "profanity_mask": { "type": "boolean" },
            "auto_emoji": { "type": "boolean" },
            "progress_bar": { "type": "boolean" }
        },
        "required": ["template_id", "intensity"]
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thirty_templates_across_ten_categories() {
        let all = builtin_templates();
        assert!(all.len() >= 30);
        let cats: std::collections::HashSet<&str> =
            all.iter().map(|t| t.category.as_str()).collect();
        assert_eq!(cats.len(), 10);
    }

    #[test]
    fn edit_plan_validation_rejects_unsafe_input() {
        let bad =
            json!({"template_id":"bold-pop","intensity":"balanced","hook_text":"$(rm -rf /)"});
        assert!(validate_edit_plan(&bad).is_err());
        let good =
            json!({"template_id":"bold-pop","intensity":"hyped","hook_text":"STOP DOING THIS"});
        assert!(validate_edit_plan(&good).is_ok());
    }
}
