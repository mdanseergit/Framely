#!/usr/bin/env python3
"""
Generate examples/framely-sample-talk.mp4:
A ~180s (3-minute) original product talk about launching Framely workflows,
hook pacing, and vertical captions. Zero copyrighted media.
Uses edge-tts narration if available, else crisp offline ffmpeg audio + slides.
"""
import asyncio
import importlib.util
import os
import shutil
import subprocess
import sys
import tempfile

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), ".."))
OUT_PATH = os.path.join(ROOT, "examples", "framely-sample-talk.mp4")

CHAPTERS = [
    (
        "01 / HOOK FIRST",
        "Start with a claim, contrast, or surprise inside the first three seconds.",
        "Most creators bury their best insight at minute twelve. Move the payoff to second one so viewers earn context instead of waiting for it.",
        30,
    ),
    (
        "02 / FRAMING & ASPECT RATIO",
        "Keep faces centered inside vertical 9:16 frames without clipping hands.",
        "When you convert a widescreen talk into vertical clips, switch to split or trio framing whenever two speakers or a screen share matter.",
        30,
    ),
    (
        "03 / CAPTION HIERARCHY",
        "Use high-contrast kinetic captions that stay readable with sound muted.",
        "Over seventy percent of mobile feeds start muted. Strong black-on-cream or bold white-with-outline captions double completion rates.",
        30,
    ),
    (
        "04 / ZERO-KEY LOCAL PIPELINE",
        "Run faster-whisper or Whisper locally and score hooks with Ollama.",
        "Framely runs the entire clip extraction, subtitle burn-in, and scoring pipeline locally with zero mandatory paid API keys.",
        30,
    ),
    (
        "05 / AGENT WORKFLOWS (MCP)",
        "Drive Framely from Claude Code, Cursor, Codex, or Antigravity via /open/mcp.",
        "Ask your AI assistant to clip any talk, search timestamped moments, translate captions, and bundle a ready-to-post ZIP archive.",
        30,
    ),
    (
        "06 / SHIP & MEASURE",
        "Pick the top three ranked clips, trim tight, and test titles on two feeds.",
        "Every clip gets a clear Viral Score and rationale. Pick the strongest openings, export MP4 or SRT files, and iterate weekly.",
        30,
    ),
]


async def try_tts(text: str, out_audio_path: str) -> bool:
    try:
        import edge_tts  # type: ignore

        communicate = edge_tts.Communicate(text, "en-US-GuyNeural")
        await communicate.save(out_audio_path)
        return os.path.exists(out_audio_path) and os.path.getsize(out_audio_path) > 1000
    except Exception:
        return False


def render_slide_png(title: str, subtitle: str, body: str, idx: int, png_path: str) -> None:
    try:
        from PIL import Image, ImageDraw, ImageFont  # type: ignore

        w, h = 1280, 720
        img = Image.new("RGB", (w, h), (251, 243, 228))  # Cream #FBF3E4
        draw = ImageDraw.Draw(img)

        # Brutalist pink header stripe & solid black frame
        draw.rectangle([48, 48, w - 48, h - 48], fill=(251, 243, 228), outline=(11, 13, 11), width=6)
        draw.rectangle([48, 48, w - 48, 136], fill=(235, 100, 182), outline=(11, 13, 11), width=6)

        try:
            font_lg = ImageFont.truetype("C:/Windows/Fonts/arialbd.ttf", 40)
            font_md = ImageFont.truetype("C:/Windows/Fonts/arialbd.ttf", 34)
            font_sm = ImageFont.truetype("C:/Windows/Fonts/arial.ttf", 26)
        except Exception:
            font_lg = ImageFont.load_default()
            font_md = font_lg
            font_sm = font_lg

        draw.text((80, 72), f"FRAMELY SAMPLE TALK   //   {title}", fill=(11, 13, 11), font=font_lg)
        draw.text((80, 190), subtitle[:72], fill=(11, 13, 11), font=font_md)

        # Wrap body lines cleanly
        words = body.split()
        lines, cur = [], ""
        for word in words:
            test = (cur + " " + word).strip()
            if len(test) > 58:
                lines.append(cur)
                cur = word
            else:
                cur = test
        if cur:
            lines.append(cur)

        y = 285
        for line in lines:
            draw.text((80, y), line, fill=(11, 13, 11), font=font_sm)
            y += 42

        # Bottom progress bar
        bar_w = int((w - 160) * ((idx + 1) / len(CHAPTERS)))
        draw.rectangle([80, h - 120, w - 80, h - 88], fill=(243, 231, 207), outline=(11, 13, 11), width=4)
        draw.rectangle([80, h - 120, 80 + bar_w, h - 88], fill=(11, 13, 11))
        img.save(png_path)
    except Exception:
        # Pure ffmpeg fallback canvas if Pillow unavailable
        subprocess.run(
            [
                "ffmpeg",
                "-y",
                "-f",
                "lavfi",
                "-i",
                "color=c=0xFBF3E4:s=1280x720:d=1",
                "-frames:v",
                "1",
                png_path,
            ],
            check=True,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )


def main() -> None:
    os.makedirs(os.path.dirname(OUT_PATH), exist_ok=True)
    with tempfile.TemporaryDirectory() as tmp:
        segments = []
        for idx, (title, subtitle, body, dur) in enumerate(CHAPTERS):
            print(f"[{idx + 1}/{len(CHAPTERS)}] Rendering {title}...", flush=True)
            png = os.path.join(tmp, f"slide_{idx}.png")
            mp3 = os.path.join(tmp, f"voice_{idx}.wav")
            seg = os.path.join(tmp, f"seg_{idx}.mp4")
            render_slide_png(title, subtitle, body, idx, png)

            script = f"{subtitle} {body}"
            has_tts = asyncio.run(try_tts(script, mp3)) if importlib.util.find_spec("edge_tts") else False
            print(f"    slide png + audio tts={has_tts}", flush=True)

            if has_tts:
                subprocess.run(
                    [
                        "ffmpeg",
                        "-y",
                        "-framerate",
                        "1",
                        "-loop",
                        "1",
                        "-t",
                        str(dur),
                        "-i",
                        png,
                        "-i",
                        mp3,
                        "-filter_complex",
                        f"[1:a]apad=whole_dur={dur}[a]",
                        "-map",
                        "0:v",
                        "-map",
                        "[a]",
                        "-t",
                        str(dur),
                        "-c:v",
                        "libx264",
                        "-preset",
                        "ultrafast",
                        "-tune",
                        "stillimage",
                        "-pix_fmt",
                        "yuv420p",
                        "-r",
                        "10",
                        "-c:a",
                        "aac",
                        "-b:a",
                        "96k",
                        "-shortest",
                        seg,
                    ],
                    check=True,
                    stdout=subprocess.DEVNULL,
                    stderr=subprocess.DEVNULL,
                )
            else:
                freq = 220 + idx * 35
                subprocess.run(
                    [
                        "ffmpeg",
                        "-y",
                        "-framerate",
                        "1",
                        "-loop",
                        "1",
                        "-t",
                        str(dur),
                        "-i",
                        png,
                        "-f",
                        "lavfi",
                        "-i",
                        f"sine=frequency={freq}:sample_rate=44100:duration={dur}",
                        "-filter:a",
                        "volume=0.05",
                        "-t",
                        str(dur),
                        "-c:v",
                        "libx264",
                        "-preset",
                        "ultrafast",
                        "-tune",
                        "stillimage",
                        "-pix_fmt",
                        "yuv420p",
                        "-r",
                        "10",
                        "-c:a",
                        "aac",
                        "-b:a",
                        "96k",
                        "-shortest",
                        seg,
                    ],
                    check=True,
                    stdout=subprocess.DEVNULL,
                    stderr=subprocess.DEVNULL,
                )
            segments.append(seg)

        concat_file = os.path.join(tmp, "concat.txt")
        with open(concat_file, "w", encoding="utf-8") as fh:
            for s in segments:
                fh.write(f"file '{s.replace(chr(92), '/')}'\n")

        out_tmp = os.path.join(tmp, "out.mp4")
        subprocess.run(
            [
                "ffmpeg",
                "-y",
                "-f",
                "concat",
                "-safe",
                "0",
                "-i",
                concat_file,
                "-c",
                "copy",
                "-movflags",
                "+faststart",
                out_tmp,
            ],
            check=True,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
        shutil.copy2(out_tmp, OUT_PATH)

    size_kb = os.path.getsize(OUT_PATH) // 1024
    print(f"Generated {OUT_PATH} ({size_kb} KB)")


if __name__ == "__main__":
    main()
