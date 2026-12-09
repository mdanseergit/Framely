#!/usr/bin/env python3
"""
Framely local faster-whisper transcription sidecar.
- Stores models under ~/.framely/models (or FRAMELY_MODELS_DIR)
- Auto-selects device/compute_type and model size
- Uses Silero VAD, word_timestamps=True, condition_on_previous_text=False,
  temperature fallback, and no-repeat/compression thresholds to prevent loops
- Checks for repetitive hallucination loops and retries with safer settings
- Auto-downgrades model/compute on OOM
"""
import argparse
import json
import os
import re
import shutil
import sys
from pathlib import Path
from typing import Any, Dict, List, Optional, Tuple


def default_models_dir() -> Path:
    env = os.environ.get("FRAMELY_MODELS_DIR", "").strip()
    if env:
        return Path(env)
    return Path.home() / ".framely" / "models"


def detect_hardware() -> Tuple[str, str, str]:
    """Returns (device, compute_type, recommended_model)."""
    device = "cpu"
    compute_type = "int8"
    recommended = "base"
    try:
        import ctranslate2  # type: ignore

        cuda_count = ctranslate2.get_cuda_device_count()
        if cuda_count > 0:
            device = "cuda"
            compute_type = "float16"
            recommended = "small"
            return device, compute_type, recommended
    except Exception:
        pass

    cpu_cores = os.cpu_count() or 2
    if cpu_cores >= 12:
        recommended = "base"
    elif cpu_cores >= 4:
        recommended = "base"
    else:
        recommended = "tiny"
    return device, compute_type, recommended


def detect_hallucination(words: List[Dict[str, Any]], segments: List[Dict[str, Any]]) -> bool:
    """Detect repeated-phrase Whisper hallucination loops."""
    if len(segments) >= 5:
        norm = [re.sub(r"\W+", " ", s.get("text", "").lower()).strip() for s in segments]
        norm = [t for t in norm if len(t) >= 4]
        if len(norm) >= 5:
            streak = 1
            for i in range(1, len(norm)):
                if norm[i] == norm[i - 1]:
                    streak += 1
                    if streak >= 4:
                        return True
                else:
                    streak = 1
    if len(words) >= 40:
        tokens = [re.sub(r"\W+", "", w.get("word", "").lower()) for w in words]
        tokens = [t for t in tokens if t]
        # Check sliding 4-gram repetition ratio
        grams = [tuple(tokens[i : i + 4]) for i in range(0, max(0, len(tokens) - 3))]
        if len(grams) >= 20 and len(set(grams)) / len(grams) < 0.22:
            return True
    return False


def doctor_check(models_dir: Path) -> Dict[str, Any]:
    disk = shutil.disk_usage(str(models_dir.parent if models_dir.parent.exists() else Path.home()))
    free_gb = round(disk.free / (1024**3), 2)
    try:
        import faster_whisper  # type: ignore
        fw_ok = True
        fw_ver = getattr(faster_whisper, "__version__", "installed")
    except Exception as exc:
        return {
            "faster_whisper": False,
            "error": str(exc),
            "models_dir": str(models_dir),
            "cached_models": [],
            "free_disk_gb": free_gb,
        }

    device, compute_type, rec = detect_hardware()
    vad_ok = True
    try:
        from faster_whisper import vad as _vad  # type: ignore  # noqa: F401
    except Exception:
        vad_ok = False

    cached = []
    if models_dir.exists():
        for p in models_dir.iterdir():
            if p.is_dir() and ("whisper" in p.name.lower() or p.name in {"tiny", "base", "small", "medium", "large-v3-turbo"}):
                cached.append(p.name)

    return {
        "faster_whisper": fw_ok,
        "version": fw_ver,
        "device": device,
        "compute_type": compute_type,
        "recommended_model": rec,
        "vad_available": vad_ok,
        "models_dir": str(models_dir),
        "cached_models": sorted(cached),
        "free_disk_gb": free_gb,
    }


def load_audio_float32_16k(audio_path: str):
    """Load audio as 16 kHz mono float32 numpy array without relying on PyAV av.open(metadata_errors=...)."""
    import subprocess
    import wave
    import numpy as np  # type: ignore

    p = Path(audio_path)
    if p.suffix.lower() == ".wav":
        try:
            with wave.open(audio_path, "rb") as wf:
                if wf.getnchannels() == 1 and wf.getframerate() == 16000 and wf.getsampwidth() == 2:
                    raw = wf.readframes(wf.getnframes())
                    return np.frombuffer(raw, dtype=np.int16).astype(np.float32) / 32768.0
        except Exception:
            pass

    proc = subprocess.run(
        [
            "ffmpeg",
            "-v",
            "error",
            "-i",
            audio_path,
            "-vn",
            "-ac",
            "1",
            "-ar",
            "16000",
            "-f",
            "s16le",
            "-",
        ],
        capture_output=True,
        check=True,
    )
    return np.frombuffer(proc.stdout, dtype=np.int16).astype(np.float32) / 32768.0


def transcribe_with_model(
    model: Any,
    audio_path: str,
    model_size: str,
    device: str,
    compute_type: str,
    language: Optional[str],
    strict_anti_loop: bool = False,
) -> Dict[str, Any]:
    audio_input = load_audio_float32_16k(audio_path)
    temps = [0.0] if strict_anti_loop else [0.0, 0.2, 0.4, 0.6]
    segments_iter, info = model.transcribe(
        audio_input,
        language=language or None,
        beam_size=1 if strict_anti_loop else 3,
        vad_filter=True,
        vad_parameters={"min_silence_duration_ms": 500},
        word_timestamps=True,
        condition_on_previous_text=False,
        temperature=temps,
        no_speech_threshold=0.65 if strict_anti_loop else 0.6,
        compression_ratio_threshold=2.1 if strict_anti_loop else 2.4,
        repetition_penalty=1.15 if strict_anti_loop else 1.05,
        no_repeat_ngram_size=3 if strict_anti_loop else 0,
    )

    words: List[Dict[str, Any]] = []
    segments: List[Dict[str, Any]] = []
    text_parts: List[str] = []

    for seg in segments_iter:
        txt = (seg.text or "").strip()
        if not txt:
            continue
        segments.append({"start": float(seg.start), "end": float(seg.end), "text": txt})
        text_parts.append(txt)
        if getattr(seg, "words", None):
            for w in seg.words:
                tok = (w.word or "").strip()
                if not tok:
                    continue
                words.append(
                    {
                        "word": tok,
                        "start": float(w.start),
                        "end": float(w.end),
                        "confidence": float(getattr(w, "probability", 0.9) or 0.9),
                        "punctuated_word": tok,
                        "speaker": None,
                    }
                )
        else:
            # Synthesize word spans from segment if tokenizer suppressed word bounds
            parts = txt.split()
            span = max(0.05, float(seg.end) - float(seg.start))
            step = span / max(1, len(parts))
            for idx, tok in enumerate(parts):
                s_t = float(seg.start) + idx * step
                e_t = s_t + step * 0.92
                words.append(
                    {
                        "word": tok,
                        "start": round(s_t, 3),
                        "end": round(e_t, 3),
                        "confidence": 0.85,
                        "punctuated_word": tok,
                        "speaker": None,
                    }
                )

    full_text = " ".join(text_parts).strip()
    duration = float(getattr(info, "duration", 0.0) or (words[-1]["end"] if words else 0.0))
    return {
        "ok": True,
        "model": model_size,
        "device": device,
        "compute_type": compute_type,
        "language": getattr(info, "language", language or "unknown"),
        "language_probability": float(getattr(info, "language_probability", 0.0) or 0.0),
        "duration": duration,
        "full_text": full_text,
        "words": words,
        "segments": segments,
    }


def transcribe_once(
    audio_path: str,
    model_size: str,
    models_dir: Path,
    device: str,
    compute_type: str,
    language: Optional[str],
    strict_anti_loop: bool = False,
) -> Dict[str, Any]:
    from faster_whisper import WhisperModel  # type: ignore

    models_dir.mkdir(parents=True, exist_ok=True)
    model = WhisperModel(
        model_size,
        device=device,
        compute_type=compute_type,
        download_root=str(models_dir),
    )
    return transcribe_with_model(
        model,
        audio_path,
        model_size,
        device,
        compute_type,
        language,
        strict_anti_loop=strict_anti_loop,
    )


def emit_error(code: str, message: str, exit_code: int = 1) -> None:
    print(json.dumps({"ok": False, "error_code": code, "error": message}), flush=True)
    sys.exit(exit_code)


def main() -> None:
    parser = argparse.ArgumentParser(description="Framely faster-whisper local STT")
    parser.add_argument("--check", action="store_true", help="Return doctor readiness JSON")
    parser.add_argument("--download-model", help="Pre-download and verify a Whisper model size")
    parser.add_argument("--audio", help="Path to audio file (16kHz mono wav/mp3)")
    parser.add_argument("--batch-manifest", help="JSON manifest [{id, audio, language}] to transcribe in one loaded model")
    parser.add_argument("--output", help="Write transcript JSON to path instead of stdout")
    parser.add_argument("--model", default=os.environ.get("FRAMELY_WHISPER_MODEL", "auto"))
    parser.add_argument("--language", default="")
    args = parser.parse_args()

    models_dir = default_models_dir()

    if args.check:
        print(json.dumps(doctor_check(models_dir), ensure_ascii=False))
        return

    if args.download_model:
        try:
            from faster_whisper import WhisperModel  # type: ignore

            models_dir.mkdir(parents=True, exist_ok=True)
            device, compute_type, _ = detect_hardware()
            WhisperModel(
                args.download_model,
                device=device,
                compute_type=compute_type,
                download_root=str(models_dir),
            )
            print(json.dumps({"ok": True, "model": args.download_model, "models_dir": str(models_dir)}))
        except Exception as exc:
            emit_error("model_download_failed", f"Failed to download Whisper model {args.download_model}: {exc}")
        return

    if args.batch_manifest:
        try:
            from faster_whisper import WhisperModel  # type: ignore

            items = json.loads(Path(args.batch_manifest).read_text(encoding="utf-8"))
            device, compute_type, rec = detect_hardware()
            chosen_model = rec if args.model in ("", "auto") else args.model
            effective_device = "cpu" if compute_type == "int8" and device == "cuda" else device
            models_dir.mkdir(parents=True, exist_ok=True)
            model = WhisperModel(
                chosen_model,
                device=effective_device,
                compute_type=compute_type,
                download_root=str(models_dir),
            )
            results: Dict[str, Any] = {}
            for item in items:
                item_id = str(item["id"])
                aud = str(item["audio"])
                item_lang = str(item.get("language") or args.language or "").strip() or None
                try:
                    cand = transcribe_with_model(
                        model, aud, chosen_model, effective_device, compute_type, item_lang, strict_anti_loop=False
                    )
                    if detect_hallucination(cand["words"], cand["segments"]):
                        cand = transcribe_with_model(
                            model, aud, chosen_model, effective_device, compute_type, item_lang, strict_anti_loop=True
                        )
                    results[item_id] = cand
                except Exception as exc:
                    results[item_id] = {"ok": False, "error": str(exc)}
            payload = json.dumps({"ok": True, "results": results}, ensure_ascii=False)
            if args.output:
                Path(args.output).parent.mkdir(parents=True, exist_ok=True)
                Path(args.output).write_text(payload, encoding="utf-8")
            else:
                print(payload)
        except Exception as exc:
            emit_error("batch_failed", f"Batch transcription failed: {exc}")
        return

    if not args.audio:
        emit_error("audio_extract_failed", "--audio path is required")
    if not os.path.exists(args.audio):
        emit_error("audio_extract_failed", f"Audio file not found: {args.audio}")

    device, compute_type, rec = detect_hardware()
    chosen_model = rec if args.model in ("", "auto") else args.model
    lang = args.language.strip() or None

    res: Optional[Dict[str, Any]] = None
    attempts = [(chosen_model, compute_type, False)]
    if chosen_model != "tiny":
        attempts.append(("tiny", "int8", False))

    last_err = ""
    for m_size, c_type, strict in attempts:
        try:
            candidate = transcribe_once(
                args.audio,
                m_size,
                models_dir,
                "cpu" if c_type == "int8" and device == "cuda" else device,
                c_type,
                lang,
                strict_anti_loop=strict,
            )
            if detect_hallucination(candidate["words"], candidate["segments"]):
                # Retry once with strict anti-loop parameters
                candidate = transcribe_once(
                    args.audio,
                    m_size,
                    models_dir,
                    "cpu" if c_type == "int8" and device == "cuda" else device,
                    c_type,
                    lang,
                    strict_anti_loop=True,
                )
                if detect_hallucination(candidate["words"], candidate["segments"]):
                    emit_error("hallucination_detected", "Detected repeated-phrase hallucination loop even after strict retry.")
            res = candidate
            break
        except MemoryError as exc:
            last_err = str(exc)
            continue
        except Exception as exc:
            msg = str(exc)
            last_err = msg
            low = msg.lower()
            if "out of memory" in low or "alloc" in low or "cuda" in low:
                continue
            if "connection" in low or "ssl" in low or "http" in low or "huggingface" in low:
                emit_error("model_download_failed", f"Model download error: {msg}")
            emit_error("audio_extract_failed" if "decode" in low or "ffmpeg" in low or "invalid data" in low else "model_missing", msg)

    if res is None:
        emit_error("out_of_memory", f"Out of memory across fallback models: {last_err}")

    if not res["words"] and not res["full_text"]:
        emit_error("empty_transcript", "No spoken words detected in this audio track (music-only or silent audio).")

    payload = json.dumps(res, ensure_ascii=False)
    if args.output:
        Path(args.output).parent.mkdir(parents=True, exist_ok=True)
        Path(args.output).write_text(payload, encoding="utf-8")
    else:
        print(payload)


if __name__ == "__main__":
    main()
