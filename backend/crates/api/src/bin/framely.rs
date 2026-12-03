use novaclip_worker::pipeline::captions::fetch_and_validate_platform_captions;
use novaclip_worker::pipeline::download::{download_with_options, extract_audio, get_video_duration};
use novaclip_worker::pipeline::ingest::{run_doctor, LinkAccessOptions};
use novaclip_worker::pipeline::transcribe::{classify_stt_error, transcribe_audio_chunked};
use serde_json::json;
use std::path::Path;
use std::time::Instant;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let sub = args.get(1).map(|s| s.as_str()).unwrap_or("help");
    let json_mode = args.iter().any(|a| a == "--json");
    let local_only = args.iter().any(|a| a == "--local-only");

    match sub {
        "doctor" => {
            let opts = LinkAccessOptions {
                temp_dir: std::env::var("TEMP_DIR").unwrap_or_else(|_| "temp".into()),
                source_height: 1080,
                max_duration_seconds: 14_400,
                ..Default::default()
            };
            let report = run_doctor(&opts).await;
            if json_mode {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                println!("Framely Doctor: {}", if report.healthy { "HEALTHY" } else { "NEEDS ATTENTION" });
                for c in &report.checks {
                    println!("  [{}] {}: {}", c.status, c.name, c.detail);
                    if let Some(fix) = &c.fix {
                        println!("         fix: {}", fix);
                    }
                }
            }
            if !report.healthy {
                std::process::exit(1);
            }
        }
        "transcribe" => {
            let target = args
                .iter()
                .skip(2)
                .find(|a| !a.starts_with('-'))
                .ok_or_else(|| anyhow::anyhow!("Usage: framely transcribe <url_or_path> [--local-only] [--lang <code>] [--json]"))?;
            let lang_arg = args
                .windows(2)
                .find(|w| w[0] == "--lang")
                .map(|w| w[1].clone())
                .unwrap_or_default();
            let temp_dir = std::env::var("TEMP_DIR").unwrap_or_else(|_| "temp".into());
            std::fs::create_dir_all(&temp_dir).ok();
            let opts = LinkAccessOptions {
                temp_dir: temp_dir.clone(),
                source_height: 360,
                max_duration_seconds: 36_000,
                ..Default::default()
            };

            let started = Instant::now();
            let is_url = target.starts_with("http://") || target.starts_with("https://");

            if !local_only && is_url {
                if let Ok((tr, src)) = fetch_and_validate_platform_captions(target, 0.0, &lang_arg, &opts).await {
                    let out = json!({
                        "ok": true,
                        "source": src,
                        "words_count": tr.words.len(),
                        "duration": tr.duration,
                        "elapsed_ms": started.elapsed().as_millis() as u64,
                        "preview": tr.full_text.chars().take(160).collect::<String>(),
                    });
                    println!("{}", serde_json::to_string(&out)?);
                    return Ok(());
                }
            }

            let media_path = if is_url {
                download_with_options(target, &opts).await?
            } else {
                Path::new(target).to_path_buf()
            };
            let dur = get_video_duration(&media_path).await.unwrap_or(0.0);
            let audio = match extract_audio(&media_path, &temp_dir).await {
                Ok(a) => a,
                Err(e) => {
                    let f = classify_stt_error(&e.to_string());
                    println!("{}", serde_json::to_string(&json!({
                        "ok": false,
                        "error_code": f.code,
                        "error": f.message,
                        "elapsed_ms": started.elapsed().as_millis() as u64
                    }))?);
                    std::process::exit(1);
                }
            };

            match transcribe_audio_chunked(
                &audio,
                dur,
                &temp_dir,
                "whisper",
                "",
                Path::new("models/vosk-model-small-en-us-0.15"),
                Path::new("models/ggml-base.bin"),
                Path::new("models/segmentation-3.0.onnx"),
                Path::new("models/wespeaker_en_voxceleb_CAM++.onnx"),
            )
            .await
            {
                Ok(tr) => {
                    let out = json!({
                        "ok": true,
                        "source": "faster_whisper",
                        "words_count": tr.words.len(),
                        "duration": tr.duration,
                        "elapsed_ms": started.elapsed().as_millis() as u64,
                        "preview": tr.full_text.chars().take(160).collect::<String>(),
                    });
                    println!("{}", serde_json::to_string(&out)?);
                }
                Err(e) => {
                    let f = classify_stt_error(&e.to_string());
                    println!("{}", serde_json::to_string(&json!({
                        "ok": false,
                        "error_code": f.code,
                        "error": f.message,
                        "elapsed_ms": started.elapsed().as_millis() as u64
                    }))?);
                    std::process::exit(1);
                }
            }
        }
        _ => {
            println!("Usage: framely <doctor|transcribe> [options]");
        }
    }
    Ok(())
}
