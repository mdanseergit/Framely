use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use tracing::info;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeepgramWord {
    pub word: String,
    pub start: f64,
    pub end: f64,
    pub confidence: f64,
    pub punctuated_word: Option<String>,
    pub speaker: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpeakerSegment {
    pub start: f64,
    pub end: f64,
    pub speaker: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimestampedTranscript {
    pub full_text: String,
    pub words: Vec<DeepgramWord>,
    pub duration: f64,
}

/// Format seconds to MM:SS
pub fn seconds_to_mmss(secs: f64) -> String {
    let total = secs as u64;
    let m = total / 60;
    let s = total % 60;
    format!("{:02}:{:02}", m, s)
}

/// Build chunked transcript lines with timestamps for the LLM prompt
pub fn build_transcript_for_prompt(transcript: &TimestampedTranscript) -> String {
    if transcript.words.is_empty() {
        return transcript.full_text.clone();
    }

    let mut lines = Vec::new();
    let mut chunk_words: Vec<&DeepgramWord> = Vec::new();
    let words_per_chunk = 40;

    for (i, word) in transcript.words.iter().enumerate() {
        chunk_words.push(word);
        if chunk_words.len() >= words_per_chunk || i == transcript.words.len() - 1 {
            let start = seconds_to_mmss(chunk_words.first().unwrap().start);
            let end = seconds_to_mmss(chunk_words.last().unwrap().end);
            let text: String = chunk_words
                .iter()
                .map(|w| w.punctuated_word.as_deref().unwrap_or(&w.word))
                .collect::<Vec<_>>()
                .join(" ");
            lines.push(format!("[{} - {}] {}", start, end, text));
            chunk_words.clear();
        }
    }
    lines.join("\n")
}

/// Helper to decode audio to 16kHz mono s16le PCM via ffmpeg
async fn decode_pcm_s16le(audio_path: &Path) -> Result<Vec<i16>> {
    let output = tokio::process::Command::new("ffmpeg")
        .args([
            "-y",
            "-i",
            audio_path.to_str().unwrap_or_default(),
            "-vn",
            "-ac",
            "1",
            "-ar",
            "16000",
            "-f",
            "s16le",
            "-",
        ])
        .output()
        .await
        .context("Failed to execute ffmpeg for s16le PCM extraction")?;

    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr);
        anyhow::bail!("ffmpeg s16le decode failed: {}", err);
    }

    let bytes = output.stdout;
    let mut pcm = Vec::with_capacity(bytes.len() / 2);
    for chunk in bytes.chunks_exact(2) {
        pcm.push(i16::from_le_bytes([chunk[0], chunk[1]]));
    }
    Ok(pcm)
}

/// Helper to decode audio to 16kHz mono f32le PCM via ffmpeg
async fn decode_pcm_f32le(audio_path: &Path) -> Result<Vec<f32>> {
    let output = tokio::process::Command::new("ffmpeg")
        .args([
            "-y",
            "-i",
            audio_path.to_str().unwrap_or_default(),
            "-vn",
            "-ac",
            "1",
            "-ar",
            "16000",
            "-f",
            "f32le",
            "-",
        ])
        .output()
        .await
        .context("Failed to execute ffmpeg for f32le PCM extraction")?;

    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr);
        anyhow::bail!("ffmpeg f32le decode failed: {}", err);
    }

    let bytes = output.stdout;
    let mut pcm = Vec::with_capacity(bytes.len() / 4);
    for chunk in bytes.chunks_exact(4) {
        let sample_bytes = [chunk[0], chunk[1], chunk[2], chunk[3]];
        pcm.push(f32::from_le_bytes(sample_bytes));
    }
    Ok(pcm)
}

/// Transcribe audio locally using Vosk batch recognition
#[cfg(feature = "vosk")]
pub async fn transcribe_with_vosk(
    audio_path: &Path,
    model_path: &Path,
    seg_model: &Path,
    emb_model: &Path,
) -> Result<TimestampedTranscript> {
    info!(
        "Transcribing locally with Vosk: {} (model: {})",
        audio_path.display(),
        model_path.display()
    );

    let pcm = decode_pcm_s16le(audio_path).await?;
    let model_path_buf = model_path.to_path_buf();

    let transcript_res =
        tokio::task::spawn_blocking::<_, anyhow::Result<TimestampedTranscript>>(move || {
            let model_str = model_path_buf
                .to_str()
                .context("Invalid Vosk model path string")?;
            let model = vosk::Model::new(model_str)
                .ok_or_else(|| anyhow::anyhow!("Failed to load Vosk model from '{}'", model_str))?;

            let mut recognizer = vosk::Recognizer::new(&model, 16000.0)
                .ok_or_else(|| anyhow::anyhow!("Failed to create Vosk recognizer"))?;

            recognizer.set_words(true);

            let mut words = Vec::new();
            let chunk_size = 8000; // 0.5s at 16kHz

            for chunk in pcm.chunks(chunk_size) {
                if let Ok(vosk::DecodingState::Finalized) = recognizer.accept_waveform(chunk) {
                    if let Some(single) = recognizer.result().single() {
                        for w in single.result {
                            words.push(DeepgramWord {
                                word: w.word.to_string(),
                                start: f64::from(w.start),
                                end: f64::from(w.end),
                                confidence: f64::from(w.conf),
                                punctuated_word: Some(w.word.to_string()),
                                speaker: None,
                            });
                        }
                    }
                }
            }

            if let Some(single) = recognizer.final_result().single() {
                for w in single.result {
                    words.push(DeepgramWord {
                        word: w.word.to_string(),
                        start: f64::from(w.start),
                        end: f64::from(w.end),
                        confidence: f64::from(w.conf),
                        punctuated_word: Some(w.word.to_string()),
                        speaker: None,
                    });
                }
            }

            let full_text = words
                .iter()
                .map(|w| w.word.as_str())
                .collect::<Vec<_>>()
                .join(" ");
            let duration = words.last().map(|w| w.end).unwrap_or(0.0);

            info!(
                "Vosk transcription complete: {} words, {:.1}s",
                words.len(),
                duration
            );

            Ok(TimestampedTranscript {
                full_text,
                words,
                duration,
            })
        })
        .await
        .context("Vosk blocking task panicked")?;

    let mut transcript = transcript_res?;
    if !transcript.words.is_empty() {
        diarize_words_local(audio_path, &mut transcript.words, seg_model, emb_model)
            .await
            .ok();
    }
    Ok(transcript)
}

#[cfg(not(feature = "vosk"))]
pub async fn transcribe_with_vosk(
    _audio_path: &Path,
    _model_path: &Path,
    _seg_model: &Path,
    _emb_model: &Path,
) -> Result<TimestampedTranscript> {
    anyhow::bail!(
        "Vosk not compiled in this build (feature disabled for CI). Use Deepgram or Whisper."
    )
}

/// Transcribe audio locally using Whisper batch recognition
#[cfg(feature = "whisper")]
pub async fn transcribe_with_whisper(
    audio_path: &Path,
    model_path: &Path,
    seg_model: &Path,
    emb_model: &Path,
) -> Result<TimestampedTranscript> {
    info!(
        "Transcribing locally with Whisper: {} (model: {})",
        audio_path.display(),
        model_path.display()
    );

    let pcm_f32 = decode_pcm_f32le(audio_path).await?;
    let model_path_buf = model_path.to_path_buf();

    let transcript_res =
        tokio::task::spawn_blocking::<_, anyhow::Result<TimestampedTranscript>>(move || {
            let model_str = model_path_buf
                .to_str()
                .context("Invalid Whisper model path string")?;
            let ctx_params = whisper_rs::WhisperContextParameters::default();
            let context = whisper_rs::WhisperContext::new_with_params(model_str, ctx_params)
                .map_err(|e| {
                    anyhow::anyhow!("Failed to load Whisper model from '{}': {}", model_str, e)
                })?;

            let mut params =
                whisper_rs::FullParams::new(whisper_rs::SamplingStrategy::Greedy { best_of: 1 });
            params.set_n_threads(4);
            params.set_language(None); // Auto-detect language instead of hardcoding "en"
            params.set_print_special(false);
            params.set_print_progress(false);
            params.set_print_realtime(false);
            params.set_print_timestamps(false);
            params.set_token_timestamps(true);
            params.set_split_on_word(true);
            params.set_suppress_blank(true);
            params.set_suppress_nst(true);
            params.set_temperature(0.0);

            let mut state = context
                .create_state()
                .map_err(|e| anyhow::anyhow!("Failed to create Whisper state: {}", e))?;

            state
                .full(params, &pcm_f32)
                .map_err(|e| anyhow::anyhow!("Whisper inference failed: {}", e))?;

            let mut words = Vec::new();
            let mut full_text_parts = Vec::new();

            let segment_count = state
                .full_n_segments()
                .map_err(|e| anyhow::anyhow!("Whisper segment count error: {}", e))?;

            for i in 0..segment_count {
                let text = state
                    .full_get_segment_text(i)
                    .map_err(|e| anyhow::anyhow!("Whisper text error at segment {}: {}", i, e))?;
                let start = state.full_get_segment_t0(i).unwrap_or(0) as f64 / 100.0;
                let end = state.full_get_segment_t1(i).unwrap_or(0) as f64 / 100.0;

                let trimmed = text.trim();
                if !trimmed.is_empty() {
                    full_text_parts.push(trimmed.to_string());

                    let n_tokens = state.full_n_tokens(i).unwrap_or(0);
                    let mut segment_prob = 0.0f32;
                    let mut segment_token_count = 0;

                    for j in 0..n_tokens {
                        if let Ok(token_data) = state.full_get_token_data(i, j) {
                            if token_data.id < context.token_eot() {
                                segment_prob += token_data.p;
                                segment_token_count += 1;
                            }
                        }
                    }

                    let confidence = if segment_token_count > 0 {
                        f64::from(segment_prob / segment_token_count as f32)
                    } else {
                        1.0
                    };

                    // Emit per-word entries for karaoke timing rather than a single segment entry
                    let split_words: Vec<&str> = trimmed.split_whitespace().collect();
                    let count = split_words.len().max(1);
                    let step = (end - start).max(0.1) / count as f64;
                    for (wi, token) in split_words.into_iter().enumerate() {
                        let ws = start + wi as f64 * step;
                        let we = start + (wi + 1) as f64 * step;
                        words.push(DeepgramWord {
                            word: token.to_lowercase(),
                            start: ws,
                            end: we,
                            confidence,
                            punctuated_word: Some(token.to_string()),
                            speaker: None,
                        });
                    }
                }
            }

            let full_text = full_text_parts.join(" ");
            let duration = words.last().map(|w| w.end).unwrap_or(0.0);

            info!(
                "Whisper transcription complete: {} words, {:.1}s",
                words.len(),
                duration
            );

            Ok(TimestampedTranscript {
                full_text,
                words,
                duration,
            })
        })
        .await
        .context("Whisper blocking task panicked")?;

    let mut transcript = transcript_res?;
    if !transcript.words.is_empty() {
        diarize_words_local(audio_path, &mut transcript.words, seg_model, emb_model)
            .await
            .ok();
    }
    Ok(transcript)
}

#[cfg(not(feature = "whisper"))]
pub async fn transcribe_with_whisper(
    _audio_path: &Path,
    _model_path: &Path,
    _seg_model: &Path,
    _emb_model: &Path,
) -> Result<TimestampedTranscript> {
    anyhow::bail!(
        "Whisper not compiled in this build (feature disabled for CI). Use Deepgram or Vosk."
    )
}

/// Unified transcription entry point supporting Deepgram, Groq/OpenAI, faster-whisper, whisper.cpp, whisper-rs, and Vosk.
pub fn is_valid_api_key(key: &str) -> bool {
    let k = key.trim();
    !k.is_empty() && !k.starts_with("your_") && !k.contains("api_key_here") && k.len() >= 12
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SttFailure {
    pub code: String,
    pub message: String,
    pub action_label: String,
    pub action_target: String,
}

pub fn classify_stt_error(raw: &str) -> SttFailure {
    let low = raw.to_lowercase();
    let (code, msg, label, target) = if low.contains("no_audio_stream") {
        (
            "no_audio_stream",
            "This video has no audio track to transcribe.",
            "Try another video",
            "/",
        )
    } else if low.contains("audio_extract_failed") {
        (
            "audio_extract_failed",
            "Could not extract audio from the video file.",
            "Upload .srt / .vtt instead",
            "upload_subs",
        )
    } else if low.contains("model_download_failed") {
        (
            "model_download_failed",
            "Could not download the local Whisper model.",
            "Check network / manual cache ~/.framely/models",
            "/settings?tab=providers",
        )
    } else if low.contains("model_missing")
        || low.contains("faster-whisper") && low.contains("not found")
    {
        (
            "model_missing",
            "Local speech model or faster-whisper sidecar is missing.",
            "Install model or check Doctor",
            "/settings?tab=providers",
        )
    } else if low.contains("out_of_memory") || low.contains("out of memory") {
        (
            "out_of_memory",
            "System ran out of memory during local transcription (auto-retry with tiny/int8 failed).",
            "Switch model to tiny in Settings",
            "/settings?tab=providers",
        )
    } else if low.contains("hallucination_detected") {
        (
            "hallucination_detected",
            "Repeated-phrase hallucination detected in audio segment.",
            "Upload .srt / .vtt captions",
            "upload_subs",
        )
    } else if low.contains("empty_transcript") {
        (
            "empty_transcript",
            "No spoken words were detected (instrumental or silent video).",
            "Upload .srt / .vtt or pick a spoken video",
            "upload_subs",
        )
    } else if low.contains("429") || low.contains("rate_limited") || low.contains("rate limit") {
        (
            "provider_rate_limited",
            "Cloud transcription rate limit reached.",
            "Try again (uses local Whisper)",
            "retry",
        )
    } else if low.contains("provider_key_missing") {
        (
            "provider_key_missing",
            "Requested cloud STT provider has no valid API key configured.",
            "Configure Providers or use Local Whisper",
            "/settings?tab=providers",
        )
    } else if low.contains("timed out") || low.contains("timeout") {
        (
            "timeout",
            "Transcription timed out on a slow chunk.",
            "Retry task (completed chunks resume automatically)",
            "retry",
        )
    } else if low.contains("language") && low.contains("unclear") {
        (
            "language_unclear",
            "Could not confidently detect spoken language.",
            "Pick language manually",
            "/settings?tab=providers",
        )
    } else {
        (
            "audio_extract_failed",
            "Transcription failed across local and configured providers.",
            "Upload .srt / .vtt instead",
            "upload_subs",
        )
    };
    SttFailure {
        code: code.into(),
        message: format!("{} ({})", msg, raw.chars().take(180).collect::<String>()),
        action_label: label.into(),
        action_target: target.into(),
    }
}

fn find_faster_whisper_python_and_script() -> Option<(String, String)> {
    let script_candidates = [
        "scripts/faster_whisper_stt.py",
        "backend/scripts/faster_whisper_stt.py",
        "../scripts/faster_whisper_stt.py",
    ];
    let script = script_candidates.iter().find(|p| Path::new(p).exists())?;

    let py_candidates = [
        ".venv-stt/Scripts/python.exe",
        "backend/.venv-stt/Scripts/python.exe",
        ".venv-stt/bin/python",
        "backend/.venv-stt/bin/python",
        "python3",
        "python",
    ];
    let py = py_candidates
        .iter()
        .find(|p| p.starts_with("python") || Path::new(p).exists())?;
    Some(((*py).to_string(), (*script).to_string()))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SttDoctorReport {
    pub faster_whisper: bool,
    pub version: Option<String>,
    pub device: String,
    pub compute_type: String,
    pub recommended_model: String,
    pub vad_available: bool,
    pub models_dir: String,
    pub cached_models: Vec<String>,
    pub free_disk_gb: f64,
    pub whisper_cpp_available: bool,
}

pub async fn stt_doctor_report() -> SttDoctorReport {
    let whisper_cpp_available = tokio::process::Command::new("whisper-cli")
        .arg("--help")
        .output()
        .await
        .map(|o| o.status.success())
        .unwrap_or(false);

    if let Some((py, script)) = find_faster_whisper_python_and_script() {
        if let Ok(out) = tokio::time::timeout(
            std::time::Duration::from_secs(12),
            tokio::process::Command::new(&py)
                .args([&script, "--check"])
                .env("PYTHONIOENCODING", "utf-8")
                .env("PYTHONUTF8", "1")
                .output(),
        )
        .await
        {
            if let Ok(output) = out {
                if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&output.stdout) {
                    let cached = v["cached_models"]
                        .as_array()
                        .map(|a| {
                            a.iter()
                                .filter_map(|x| x.as_str().map(String::from))
                                .collect()
                        })
                        .unwrap_or_default();
                    return SttDoctorReport {
                        faster_whisper: v["faster_whisper"].as_bool().unwrap_or(false),
                        version: v["version"].as_str().map(String::from),
                        device: v["device"].as_str().unwrap_or("cpu").to_string(),
                        compute_type: v["compute_type"].as_str().unwrap_or("int8").to_string(),
                        recommended_model: v["recommended_model"]
                            .as_str()
                            .unwrap_or("base")
                            .to_string(),
                        vad_available: v["vad_available"].as_bool().unwrap_or(false),
                        models_dir: v["models_dir"]
                            .as_str()
                            .unwrap_or("~/.framely/models")
                            .to_string(),
                        cached_models: cached,
                        free_disk_gb: v["free_disk_gb"].as_f64().unwrap_or(0.0),
                        whisper_cpp_available,
                    };
                }
            }
        }
    }

    SttDoctorReport {
        faster_whisper: false,
        version: None,
        device: "cpu".into(),
        compute_type: "int8".into(),
        recommended_model: "base".into(),
        vad_available: false,
        models_dir: "~/.framely/models".into(),
        cached_models: Vec::new(),
        free_disk_gb: 0.0,
        whisper_cpp_available,
    }
}

pub async fn transcribe_with_faster_whisper(
    audio_path: &Path,
    model_size: &str,
    language: &str,
) -> Result<TimestampedTranscript> {
    let (py, script) = find_faster_whisper_python_and_script().ok_or_else(|| {
        anyhow::anyhow!("MODEL_MISSING::faster-whisper sidecar script or Python not found")
    })?;
    info!(
        "Transcribing with faster-whisper ({}, model={}): {}",
        py,
        model_size,
        audio_path.display()
    );

    let out_json_path = audio_path.with_extension("fw.json");
    let mut args = vec![
        script,
        "--audio".to_string(),
        audio_path.to_str().unwrap_or_default().to_string(),
        "--output".to_string(),
        out_json_path.to_str().unwrap_or_default().to_string(),
        "--model".to_string(),
        if model_size.trim().is_empty() {
            "auto".into()
        } else {
            model_size.trim().to_string()
        },
    ];
    if !language.trim().is_empty() && language != "auto" {
        args.push("--language".into());
        args.push(language.trim().to_string());
    }

    let output = tokio::time::timeout(
        std::time::Duration::from_secs(900),
        tokio::process::Command::new(&py)
            .args(&args)
            .env("PYTHONIOENCODING", "utf-8")
            .env("PYTHONUTF8", "1")
            .output(),
    )
    .await
    .map_err(|_| anyhow::anyhow!("TIMEOUT::faster-whisper timed out after 900s"))?
    .context("Failed to spawn faster-whisper sidecar")?;

    let raw_payload = if out_json_path.exists() {
        let s = tokio::fs::read_to_string(&out_json_path)
            .await
            .unwrap_or_default();
        let _ = tokio::fs::remove_file(&out_json_path).await;
        s
    } else {
        String::from_utf8_lossy(&output.stdout).to_string()
    };

    let v: serde_json::Value = serde_json::from_str(raw_payload.trim()).map_err(|_| {
        let stderr = String::from_utf8_lossy(&output.stderr);
        anyhow::anyhow!(
            "MODEL_MISSING::faster-whisper failed ({}): {}",
            output.status,
            stderr.chars().take(240).collect::<String>()
        )
    })?;

    if !v["ok"].as_bool().unwrap_or(false) {
        let code = v["error_code"]
            .as_str()
            .unwrap_or("model_missing")
            .to_uppercase();
        let err = v["error"].as_str().unwrap_or("faster-whisper error");
        anyhow::bail!("{}::{}", code, err);
    }

    let words: Vec<DeepgramWord> = serde_json::from_value(v["words"].clone()).unwrap_or_default();
    let full_text = v["full_text"].as_str().unwrap_or("").to_string();
    let duration = v["duration"]
        .as_f64()
        .unwrap_or_else(|| words.last().map(|w| w.end).unwrap_or(0.0));

    if words.is_empty() && full_text.trim().is_empty() {
        anyhow::bail!("EMPTY_TRANSCRIPT::No speech detected in audio.");
    }

    Ok(TimestampedTranscript {
        full_text,
        words,
        duration,
    })
}

/// Transcribe a batch of short audio slices in a single Python/WhisperModel process
/// so multi-clip refinement loads the model once instead of N times.
pub async fn transcribe_batch_with_faster_whisper(
    items: &[(String, PathBuf)],
    model_size: &str,
    language: &str,
    work_dir: &Path,
) -> Result<std::collections::HashMap<String, TimestampedTranscript>> {
    use std::collections::HashMap;
    if items.is_empty() {
        return Ok(HashMap::new());
    }
    let (py, script) = find_faster_whisper_python_and_script().ok_or_else(|| {
        anyhow::anyhow!("MODEL_MISSING::faster-whisper sidecar script or Python not found")
    })?;
    tokio::fs::create_dir_all(work_dir).await.ok();
    let batch_id = uuid::Uuid::new_v4().simple().to_string();
    let manifest_path = work_dir.join(format!("fw_batch_{}.json", batch_id));
    let out_json_path = work_dir.join(format!("fw_batch_{}_out.json", batch_id));

    let manifest_entries: Vec<serde_json::Value> = items
        .iter()
        .map(|(id, p)| {
            serde_json::json!({
                "id": id,
                "audio": p.to_str().unwrap_or_default(),
                "language": if language == "auto" { "" } else { language },
            })
        })
        .collect();
    tokio::fs::write(&manifest_path, serde_json::to_vec(&manifest_entries)?).await?;

    let mut args = vec![
        script,
        "--batch-manifest".to_string(),
        manifest_path.to_str().unwrap_or_default().to_string(),
        "--output".to_string(),
        out_json_path.to_str().unwrap_or_default().to_string(),
        "--model".to_string(),
        if model_size.trim().is_empty() {
            "base".into()
        } else {
            model_size.trim().to_string()
        },
    ];
    if !language.trim().is_empty() && language != "auto" {
        args.push("--language".into());
        args.push(language.trim().to_string());
    }

    info!(
        "Batch transcribing {} refine clips in 1 faster-whisper process (model={})",
        items.len(),
        model_size
    );
    let output = tokio::time::timeout(
        std::time::Duration::from_secs(600),
        tokio::process::Command::new(&py)
            .args(&args)
            .env("PYTHONIOENCODING", "utf-8")
            .env("PYTHONUTF8", "1")
            .output(),
    )
    .await
    .map_err(|_| anyhow::anyhow!("TIMEOUT::faster-whisper batch timed out"))?
    .context("Failed to spawn faster-whisper batch")?;

    let raw_payload = if out_json_path.exists() {
        tokio::fs::read_to_string(&out_json_path)
            .await
            .unwrap_or_default()
    } else {
        String::from_utf8_lossy(&output.stdout).to_string()
    };
    let _ = tokio::fs::remove_file(&manifest_path).await;
    let _ = tokio::fs::remove_file(&out_json_path).await;

    let v: serde_json::Value = serde_json::from_str(raw_payload.trim()).map_err(|_| {
        let stderr = String::from_utf8_lossy(&output.stderr);
        anyhow::anyhow!(
            "faster-whisper batch failed ({}): {}",
            output.status,
            stderr.chars().take(240).collect::<String>()
        )
    })?;
    if !v["ok"].as_bool().unwrap_or(false) {
        anyhow::bail!(
            "faster-whisper batch error: {}",
            v["error"].as_str().unwrap_or("unknown")
        );
    }

    let mut out_map = HashMap::new();
    if let Some(obj) = v["results"].as_object() {
        for (id, entry) in obj {
            if entry["ok"].as_bool().unwrap_or(false) {
                let words: Vec<DeepgramWord> =
                    serde_json::from_value(entry["words"].clone()).unwrap_or_default();
                let full_text = entry["full_text"].as_str().unwrap_or("").to_string();
                let duration = entry["duration"]
                    .as_f64()
                    .unwrap_or_else(|| words.last().map(|w| w.end).unwrap_or(0.0));
                if !words.is_empty() {
                    out_map.insert(
                        id.clone(),
                        TimestampedTranscript {
                            full_text,
                            words,
                            duration,
                        },
                    );
                }
            }
        }
    }
    Ok(out_map)
}

pub async fn transcribe_with_whisper_cpp(
    audio_path: &Path,
    model_path: &Path,
) -> Result<TimestampedTranscript> {
    if !model_path.exists() {
        anyhow::bail!(
            "MODEL_MISSING::whisper.cpp model missing at {}",
            model_path.display()
        );
    }
    let prefix = audio_path.with_extension("wcpp");
    let output = tokio::process::Command::new("whisper-cli")
        .args([
            "-m",
            model_path.to_str().unwrap_or_default(),
            "-f",
            audio_path.to_str().unwrap_or_default(),
            "-oj",
            "-of",
            prefix.to_str().unwrap_or_default(),
            "-l",
            "auto",
        ])
        .output()
        .await
        .context("whisper-cli not available")?;
    if !output.status.success() {
        anyhow::bail!(
            "whisper-cli failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    let json_path = PathBuf::from(format!("{}.json", prefix.display()));
    let raw = tokio::fs::read_to_string(&json_path).await?;
    let _ = tokio::fs::remove_file(&json_path).await;
    let v: serde_json::Value = serde_json::from_str(&raw)?;
    let mut words = Vec::new();
    let mut parts = Vec::new();
    if let Some(arr) = v["transcription"].as_array() {
        for seg in arr {
            let txt = seg["text"].as_str().unwrap_or("").trim();
            if txt.is_empty() {
                continue;
            }
            parts.push(txt.to_string());
            let s = seg["offsets"]["from"].as_f64().unwrap_or(0.0) / 1000.0;
            let e = seg["offsets"]["to"].as_f64().unwrap_or(s * 1000.0 + 1000.0) / 1000.0;
            let toks: Vec<&str> = txt.split_whitespace().collect();
            let step = (e - s).max(0.1) / toks.len().max(1) as f64;
            for (i, tok) in toks.iter().enumerate() {
                let ws = s + i as f64 * step;
                words.push(DeepgramWord {
                    word: (*tok).to_string(),
                    start: ws,
                    end: ws + step * 0.9,
                    confidence: 0.88,
                    punctuated_word: Some((*tok).to_string()),
                    speaker: None,
                });
            }
        }
    }
    let duration = words.last().map(|w| w.end).unwrap_or(0.0);
    Ok(TimestampedTranscript {
        full_text: parts.join(" "),
        words,
        duration,
    })
}

pub async fn transcribe_with_openai_or_groq(
    audio_path: &Path,
    use_groq: bool,
) -> Result<TimestampedTranscript> {
    let (key, url, model) = if use_groq {
        (
            std::env::var("GROQ_API_KEY").unwrap_or_default(),
            "https://api.groq.com/openai/v1/audio/transcriptions",
            "whisper-large-v3-turbo",
        )
    } else {
        (
            std::env::var("OPENAI_API_KEY").unwrap_or_default(),
            "https://api.openai.com/v1/audio/transcriptions",
            "whisper-1",
        )
    };
    if !is_valid_api_key(&key) {
        anyhow::bail!("PROVIDER_KEY_MISSING::Cloud Whisper key missing");
    }
    let bytes = tokio::fs::read(audio_path).await?;
    let file_part = reqwest::multipart::Part::bytes(bytes)
        .file_name("audio.wav")
        .mime_str("audio/wav")?;
    let form = reqwest::multipart::Form::new()
        .part("file", file_part)
        .text("model", model)
        .text("response_format", "verbose_json");
    let resp = reqwest::Client::new()
        .post(url)
        .bearer_auth(key.trim())
        .multipart(form)
        .timeout(std::time::Duration::from_secs(300))
        .send()
        .await?;
    if resp.status().as_u16() == 429 {
        anyhow::bail!("PROVIDER_RATE_LIMITED::Cloud STT rate limit (429)");
    }
    if !resp.status().is_success() {
        anyhow::bail!(
            "Cloud STT HTTP {}: {}",
            resp.status(),
            resp.text().await.unwrap_or_default()
        );
    }
    let v: serde_json::Value = resp.json().await?;
    let full_text = v["text"].as_str().unwrap_or("").to_string();
    let mut words = Vec::new();
    if let Some(segs) = v["segments"].as_array() {
        for s in segs {
            let txt = s["text"].as_str().unwrap_or("").trim();
            let start = s["start"].as_f64().unwrap_or(0.0);
            let end = s["end"].as_f64().unwrap_or(start + 1.0);
            let toks: Vec<&str> = txt.split_whitespace().collect();
            let step = (end - start).max(0.1) / toks.len().max(1) as f64;
            for (i, tok) in toks.iter().enumerate() {
                let ws = start + i as f64 * step;
                words.push(DeepgramWord {
                    word: (*tok).to_string(),
                    start: ws,
                    end: ws + step * 0.9,
                    confidence: 0.9,
                    punctuated_word: Some((*tok).to_string()),
                    speaker: None,
                });
            }
        }
    }
    let duration = words.last().map(|w| w.end).unwrap_or(0.0);
    Ok(TimestampedTranscript {
        full_text,
        words,
        duration,
    })
}

pub async fn transcribe_audio(
    audio_path: &Path,
    provider: &str,
    deepgram_api_key: &str,
    vosk_model_path: &Path,
    whisper_model_path: &Path,
    seg_model: &Path,
    emb_model: &Path,
) -> Result<TimestampedTranscript> {
    let model_size = std::env::var("FRAMELY_WHISPER_MODEL").unwrap_or_else(|_| "auto".into());
    let p = provider.to_lowercase();

    // Explicit Vosk only when user literally requested Vosk and model exists
    if p == "vosk" && vosk_model_path.exists() {
        if let Ok(tr) =
            transcribe_with_vosk(audio_path, vosk_model_path, seg_model, emb_model).await
        {
            return Ok(tr);
        }
    }

    // Explicit Deepgram / Cloud only if key is valid, else seamlessly fall back to faster-whisper
    if p == "deepgram" && is_valid_api_key(deepgram_api_key) {
        if let Ok(tr) = transcribe_with_deepgram(audio_path, deepgram_api_key).await {
            return Ok(tr);
        }
    } else if p == "groq" {
        if let Ok(tr) = transcribe_with_openai_or_groq(audio_path, true).await {
            return Ok(tr);
        }
    } else if p == "openai" {
        if let Ok(tr) = transcribe_with_openai_or_groq(audio_path, false).await {
            return Ok(tr);
        }
    }

    // Primary local STT: faster-whisper (Python CTranslate2 + Silero VAD)
    match transcribe_with_faster_whisper(audio_path, &model_size, "").await {
        Ok(tr) => return Ok(tr),
        Err(fw_err) => {
            let msg = fw_err.to_string();
            // Do not mask true empty_transcript / hallucination errors with missing compiled Vosk stub
            if msg.contains("EMPTY_TRANSCRIPT") || msg.contains("HALLUCINATION_DETECTED") {
                return Err(fw_err);
            }
            // Fallback 2: whisper.cpp binary / compiled whisper-rs / compiled vosk
            if let Ok(tr) = transcribe_with_whisper_cpp(audio_path, whisper_model_path).await {
                return Ok(tr);
            }
            if whisper_model_path.exists() {
                if let Ok(tr) =
                    transcribe_with_whisper(audio_path, whisper_model_path, seg_model, emb_model)
                        .await
                {
                    return Ok(tr);
                }
            }
            if vosk_model_path.exists() {
                if let Ok(tr) =
                    transcribe_with_vosk(audio_path, vosk_model_path, seg_model, emb_model).await
                {
                    return Ok(tr);
                }
            }
            // Fallback 3: cloud STT if valid keys exist
            if is_valid_api_key(deepgram_api_key) {
                return transcribe_with_deepgram(audio_path, deepgram_api_key).await;
            }
            if is_valid_api_key(&std::env::var("GROQ_API_KEY").unwrap_or_default()) {
                return transcribe_with_openai_or_groq(audio_path, true).await;
            }
            if is_valid_api_key(&std::env::var("OPENAI_API_KEY").unwrap_or_default()) {
                return transcribe_with_openai_or_groq(audio_path, false).await;
            }
            Err(fw_err)
        }
    }
}

/// Find silence timestamps via ffmpeg `silencedetect` so long-audio chunks split at natural pauses.
async fn detect_silences(audio_path: &Path) -> Vec<f64> {
    let out = tokio::time::timeout(
        std::time::Duration::from_secs(45),
        tokio::process::Command::new("ffmpeg")
            .args([
                "-i",
                audio_path.to_str().unwrap_or_default(),
                "-af",
                "silencedetect=noise=-35dB:d=0.4",
                "-f",
                "null",
                "-",
            ])
            .output(),
    )
    .await;
    let mut splits = Vec::new();
    if let Ok(Ok(o)) = out {
        let stderr = String::from_utf8_lossy(&o.stderr);
        for line in stderr.lines() {
            if let Some(pos) = line.find("silence_end:") {
                let tail = &line[pos + "silence_end:".len()..];
                if let Some(num_str) = tail.trim().split_whitespace().next() {
                    if let Ok(t) = num_str.parse::<f64>() {
                        splits.push(t);
                    }
                }
            }
        }
    }
    splits
}

fn plan_chunk_windows(total_duration: f64, silences: &[f64]) -> Vec<(usize, f64, f64)> {
    const TARGET_CHUNK: f64 = 600.0;
    const OVERLAP: f64 = 10.0;
    if total_duration <= TARGET_CHUNK + 30.0 {
        return vec![(0, 0.0, total_duration.max(1.0))];
    }
    let mut windows = Vec::new();
    let mut start = 0.0;
    let mut idx = 0usize;
    while start < total_duration {
        let nominal_end = (start + TARGET_CHUNK).min(total_duration);
        let split_end = if nominal_end >= total_duration - 20.0 {
            total_duration
        } else {
            // Snap within [nominal_end - 45s, nominal_end + 30s] to a real silence pause
            silences
                .iter()
                .copied()
                .filter(|&s| {
                    s >= (nominal_end - 45.0).max(start + 120.0)
                        && s <= (nominal_end + 30.0).min(total_duration)
                })
                .min_by(|a, b| {
                    (a - nominal_end)
                        .abs()
                        .partial_cmp(&(b - nominal_end).abs())
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .unwrap_or(nominal_end)
        };
        windows.push((idx, start, split_end));
        if split_end >= total_duration - 1.0 {
            break;
        }
        start = (split_end - OVERLAP).max(start + 10.0);
        idx += 1;
    }
    windows
}

/// Resumable, silence-aligned, disk-cached chunked transcription for long audio.
pub async fn transcribe_audio_chunked(
    audio_path: &Path,
    total_duration: f64,
    temp_dir: &str,
    provider: &str,
    deepgram_api_key: &str,
    vosk_model_path: &Path,
    whisper_model_path: &Path,
    seg_model: &Path,
    emb_model: &Path,
) -> Result<TimestampedTranscript> {
    if total_duration <= 630.0 {
        return transcribe_audio(
            audio_path,
            provider,
            deepgram_api_key,
            vosk_model_path,
            whisper_model_path,
            seg_model,
            emb_model,
        )
        .await;
    }

    let silences = detect_silences(audio_path).await;
    let windows = plan_chunk_windows(total_duration, &silences);

    // Cache directory keyed by audio stem so restarts/resumes reuse completed chunks
    let stem = audio_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("audio");
    let cache_dir = Path::new(temp_dir).join("stt_cache").join(stem);
    tokio::fs::create_dir_all(&cache_dir).await.ok();

    info!(
        "Resumable silence-aligned chunked STT: {:.1}s across {} chunks (cache={})",
        total_duration,
        windows.len(),
        cache_dir.display()
    );

    let concurrency = std::env::var("FRAMELY_STT_CONCURRENCY")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(2)
        .clamp(1, 4);
    let sem = std::sync::Arc::new(tokio::sync::Semaphore::new(concurrency));
    let mut handles = Vec::with_capacity(windows.len());

    for (idx, start, end) in windows {
        let sem = sem.clone();
        let cache_dir = cache_dir.clone();
        let audio_path = audio_path.to_path_buf();
        let provider = provider.to_string();
        let dg_key = deepgram_api_key.to_string();
        let vosk_p = vosk_model_path.to_path_buf();
        let whisp_p = whisper_model_path.to_path_buf();
        let seg_p = seg_model.to_path_buf();
        let emb_p = emb_model.to_path_buf();

        handles.push(tokio::spawn(async move {
            let chunk_json = cache_dir.join(format!("chunk_{:04}.json", idx));
            if chunk_json.exists() {
                if let Ok(raw) = tokio::fs::read_to_string(&chunk_json).await {
                    if let Ok(cached) = serde_json::from_str::<TimestampedTranscript>(&raw) {
                        info!(
                            "Reusing persisted STT chunk {} ({} words)",
                            idx,
                            cached.words.len()
                        );
                        return Ok::<(usize, f64, TimestampedTranscript), anyhow::Error>((
                            idx, start, cached,
                        ));
                    }
                }
            }

            let _permit = sem
                .acquire()
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string()))?;
            let chunk_wav = cache_dir.join(format!("chunk_{:04}.wav", idx));
            let len = (end - start).max(1.0);
            let status = tokio::process::Command::new("ffmpeg")
                .args([
                    "-y",
                    "-ss",
                    &format!("{:.3}", start),
                    "-t",
                    &format!("{:.3}", len),
                    "-i",
                    audio_path.to_str().unwrap_or_default(),
                    "-ac",
                    "1",
                    "-ar",
                    "16000",
                    "-c:a",
                    "pcm_s16le",
                    chunk_wav.to_str().unwrap_or_default(),
                ])
                .status()
                .await?;

            if !status.success() {
                tokio::fs::remove_file(&chunk_wav).await.ok();
                anyhow::bail!(
                    "AUDIO_EXTRACT_FAILED::ffmpeg chunk split failed at {:.1}s",
                    start
                );
            }

            let res = transcribe_audio(
                &chunk_wav, &provider, &dg_key, &vosk_p, &whisp_p, &seg_p, &emb_p,
            )
            .await;
            tokio::fs::remove_file(&chunk_wav).await.ok();
            let tr = res?;
            if let Ok(ser) = serde_json::to_string(&tr) {
                tokio::fs::write(&chunk_json, ser).await.ok();
            }
            Ok((idx, start, tr))
        }));
    }

    let mut completed: Vec<(usize, f64, TimestampedTranscript)> = Vec::new();
    for h in handles {
        completed.push(h.await.context("STT chunk task panicked")??);
    }
    completed.sort_by_key(|(idx, _, _)| *idx);

    let mut merged_words: Vec<DeepgramWord> = Vec::new();
    let mut merged_text: Vec<String> = Vec::new();
    for (_idx, offset, chunk_tr) in completed {
        let last_end = merged_words.last().map(|w| w.end).unwrap_or(-1.0);
        for mut w in chunk_tr.words {
            w.start += offset;
            w.end += offset;
            if w.start >= last_end - 0.15 {
                merged_words.push(w);
            }
        }
        if !chunk_tr.full_text.trim().is_empty() {
            merged_text.push(chunk_tr.full_text);
        }
    }

    let duration = merged_words.last().map(|w| w.end).unwrap_or(total_duration);
    Ok(TimestampedTranscript {
        full_text: merged_text.join(" "),
        words: merged_words,
        duration,
    })
}

#[cfg(feature = "diarize")]
pub async fn diarize_words_local(
    audio_path: &Path,
    words: &mut Vec<DeepgramWord>,
    _segmentation_model: &Path,
    _embedding_model: &Path,
) -> Result<()> {
    if words.is_empty() {
        return Ok(());
    }

    let audio_path_buf = audio_path.to_path_buf();
    let mut words_clone = words.clone();

    let res = tokio::task::spawn_blocking(move || -> Result<Vec<DeepgramWord>> {
        use speakrs::{ExecutionMode, OwnedDiarizationPipeline};

        let temp_wav = audio_path_buf.with_extension("pyannote_tmp.wav");
        let status = std::process::Command::new("ffmpeg")
            .args([
                "-y",
                "-i",
                audio_path_buf.to_str().unwrap_or_default(),
                "-vn",
                "-ac",
                "1",
                "-ar",
                "16000",
                "-f",
                "wav",
                temp_wav.to_str().unwrap_or_default(),
            ])
            .status()?;

        if !status.success() {
            anyhow::bail!("FFmpeg conversion failed");
        }

        let mut reader = hound::WavReader::open(&temp_wav)?;
        let samples: Vec<f32> = reader
            .samples::<i16>()
            .map(|s| (s.unwrap_or(0) as f32) / 32768.0)
            .collect();
        let _ = std::fs::remove_file(&temp_wav);

        let mut pipeline = OwnedDiarizationPipeline::from_pretrained(ExecutionMode::Cpu)?;
        let result = pipeline.run(&samples)?;

        struct SpeakerSegment {
            start: f64,
            end: f64,
            speaker: String,
        }
        let segments: Vec<SpeakerSegment> = result
            .discrete_diarization
            .to_segments()
            .into_iter()
            .map(|s| SpeakerSegment {
                start: s.start as f64,
                end: s.end as f64,
                speaker: s.speaker,
            })
            .collect();

        println!("--> speakrs extracted {} speaker segments", segments.len());

        let mut speaker_map = std::collections::HashMap::new();
        let mut next_id = 0;

        for word in words_clone.iter_mut() {
            let word_mid = word.start + (word.end - word.start) / 2.0;
            let mut found = false;
            for segment in &segments {
                if word_mid >= segment.start && word_mid <= segment.end {
                    let spk_id = *speaker_map
                        .entry(segment.speaker.clone())
                        .or_insert_with(|| {
                            let id = next_id;
                            next_id += 1;
                            id
                        });
                    word.speaker = Some(spk_id);
                    found = true;
                    break;
                }
            }
            if !found {
                word.speaker = Some(0);
            }
        }

        Ok(words_clone)
    })
    .await?;

    if let Ok(updated_words) = res {
        *words = updated_words;
        tracing::info!(
            "speakrs diarization applied successfully to {} words",
            words.len()
        );
    }

    Ok(())
}

#[cfg(not(feature = "diarize"))]
pub async fn diarize_words_local(
    _audio_path: &Path,
    _words: &mut Vec<DeepgramWord>,
    _segmentation_model: &Path,
    _embedding_model: &Path,
) -> Result<()> {
    // Diarization disabled for this build (CI lite) — Deepgram already provides speaker tags
    Ok(())
}

/// Transcribe audio with Deepgram Nova-3
pub async fn transcribe_with_deepgram(
    audio_path: &Path,
    api_key: &str,
) -> Result<TimestampedTranscript> {
    info!(
        "Transcribing with Deepgram Nova-3: {}",
        audio_path.display()
    );

    let audio_bytes = tokio::fs::read(audio_path)
        .await
        .context("Failed to read audio file")?;
    let file_size = audio_bytes.len();
    info!(
        "Audio file size: {} bytes ({:.1} MB)",
        file_size,
        file_size as f64 / 1_048_576.0
    );

    let client = reqwest::Client::new();
    let response = client
        .post("https://api.deepgram.com/v1/listen?model=nova-3&smart_format=true&punctuate=true&utterances=false&words=true&diarize_model=latest&detect_language=true")
        .header("Authorization", format!("Token {}", api_key))
        .header("Content-Type", "audio/mpeg")
        .body(audio_bytes)
        .timeout(std::time::Duration::from_secs(600))
        .send()
        .await
        .context("Deepgram request failed")?;

    if !response.status().is_success() {
        let status = response.status();
        let body = response.text().await.unwrap_or_default();
        anyhow::bail!("Deepgram error {}: {}", status, body);
    }

    let json: serde_json::Value = response
        .json()
        .await
        .context("Failed to parse Deepgram response")?;

    let alternative = json
        .pointer("/results/channels/0/alternatives/0")
        .context("Unexpected Deepgram response shape")?;

    let full_text = alternative["transcript"].as_str().unwrap_or("").to_string();

    let words: Vec<DeepgramWord> = alternative["words"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|w| {
                    Some(DeepgramWord {
                        word: w["word"].as_str()?.to_string(),
                        start: w["start"].as_f64()?,
                        end: w["end"].as_f64()?,
                        confidence: w["confidence"].as_f64().unwrap_or(1.0),
                        punctuated_word: w["punctuated_word"].as_str().map(|s| s.to_string()),
                        speaker: w["speaker"].as_i64().map(|s| s as i32),
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    let duration = words.last().map(|w| w.end).unwrap_or(0.0);
    let speakers: Vec<i32> = words.iter().filter_map(|w| w.speaker).collect();
    info!(
        "Transcription complete: {} words, {:.1}s (diarized speakers: {:?})",
        words.len(),
        duration,
        speakers
    );

    Ok(TimestampedTranscript {
        full_text,
        words,
        duration,
    })
}

/// Split transcript into 30-minute chunks with 2-minute overlap
pub fn chunk_transcript(
    transcript: &TimestampedTranscript,
    chunk_mins: f64,
    overlap_mins: f64,
) -> Vec<Vec<&DeepgramWord>> {
    let chunk_secs = chunk_mins * 60.0;
    let overlap_secs = overlap_mins * 60.0;
    let mut chunks = Vec::new();
    let mut start = 0.0f64;

    loop {
        let end = start + chunk_secs;
        let chunk: Vec<&DeepgramWord> = transcript
            .words
            .iter()
            .filter(|w| w.start >= start && w.start < end)
            .collect();
        if chunk.is_empty() {
            break;
        }
        chunks.push(chunk);
        let actual_end = end;
        if actual_end >= transcript.duration {
            break;
        }
        start = (actual_end - overlap_secs).max(0.0);
    }
    chunks
}

/// Merge word-level diarization into `{start, end, speaker}` segments inside a
/// clip window, with timestamps shifted so the window starts at t=0.
pub fn speaker_segments_for_window(
    words: &[DeepgramWord],
    start: f64,
    end: f64,
) -> Vec<SpeakerSegment> {
    let mut segments: Vec<SpeakerSegment> = Vec::new();
    for w in words {
        if w.end < start || w.start > end {
            continue;
        }
        let speaker = match w.speaker {
            Some(s) => s,
            None => continue,
        };
        let s = (w.start - start).max(0.0);
        let e = (w.end - start).max(0.0);
        if let Some(last) = segments.last_mut() {
            if last.speaker == speaker && s <= last.end + 0.3 {
                last.end = e.max(last.end);
                continue;
            }
        }
        segments.push(SpeakerSegment {
            start: s,
            end: e,
            speaker,
        });
    }
    segments
}
