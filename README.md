# vidu-cli

[中文文档](README.zh.md)

A command-line client for the [Vidu](https://www.vidu.io) video generation API.

## Agent Skill

vidu-cli has a companion Agent Skill that lets AI agents (Claude Code, Cursor, Copilot, OpenClaw, and more) call vidu-cli automatically:

```bash
# Install via npx skills (40+ agents supported)
npx skills add shengshu-ai/vidu-skills

# Install via ClawHub (OpenClaw ecosystem)
clawhub install github:shengshu-ai/vidu-skills
```

Once installed, the agent can generate videos and images from natural language — no manual CLI flags needed. See [vidu-skills](https://github.com/shengshu-ai/vidu-skills) for details.

## Installation

```bash
# Via npm (recommended)
npm install -g vidu-cli@latest

# Via cargo
cargo install vidu-cli
```

## Configuration

Set environment variables:

```bash
export VIDU_TOKEN=your_api_token
export VIDU_BASE_URL=https://service.vidu.cn  # China: service.vidu.cn, Global: service.vidu.com
```

## Usage

```
vidu-cli [--format json|table] <COMMAND>

Commands:
  upload   Upload an image or MP4/MOV video → get ssupload URI
  task     Task operations
  element  Element (reference material) operations
  creation Creation lists and favorites
  voice    Personal cloned voices
  quota    Quota, balance, and credit records
```

Output defaults to the existing JSON `ok` envelope. Use the global `--format table` for terminal summaries; scripts can keep the default JSON.

Replace `TASK_ID`, `VOICE_ID`, and pagination tokens below with values returned by the API. Numeric element ID `42`, creation ID `123`, and label IDs `1` and `2` are also examples; use real IDs you can access. Task IDs and creation IDs are separate resources.

---

### Upload

Upload a local image or MP4/MOV video and get a reusable `ssupload:?id=xxx` URI.

```bash
vidu-cli upload ./photo.jpg
vidu-cli upload ./reference.mp4
```

---

### Task

#### Submit a task

```bash
vidu-cli task submit --type <TYPE> --model-version <VERSION> \
  [--prompt <PROMPT>] [--duration <DURATION>] [--resolution <RESOLUTION>] [OPTIONS]
```

**Common options:**

| Option | Default | Description |
|--------|---------|-------------|
| `--duration` | MAGI-2 defaults to 4. Drama, Seedance 2.6, Wan 3, HappyWan, Kling, and PixVerse V7 default to 5. Other video models require a value | Video duration in seconds. See the model limits below. Image tasks ignore this option |
| `--resolution` | Drama, Seedance 2.6, Wan 3, HappyWan, and PixVerse V7 default to 720p. MAGI-2 and Kling default to 1080p | The available values depend on the model. Older models may require a value for submission and default to 1080p for quotes |
| `--aspect-ratio` | Drama, Wan 3, HappyWan: 16:9; otherwise backend default | Images accept positive `w:h` or `auto`; model `3.1` is limited to 1:10–10:1. Image 2.5 includes `3:2`, `2:3`, `21:9`, `9:21`. Ordinary Vidu video forwards positive `w:h`; SD2.0, Wan 3, and HappyWan include `21:9` / `adaptive`; SD2.5 retains the five standard ratios |
| `--schedule-mode` | auto | `nopeak` uses off-peak quota subject to server eligibility, remaining quota, and task/model rules; `claw_pass` uses pass quota; `normal` uses credits. Q4 defaults to `normal`, rejects `claw_pass`, and accepts `nopeak` subject to server rules. SD rejects `nopeak`; Drama, Wan 3, and HappyWan support only `normal` credits. Other models auto-detect an active claw pass, otherwise use `normal` |
| `--nopeak-accelerated` | account preference | With `nopeak`, `true` uses credits to accelerate and `false` uses low speed. An account without a saved choice must confirm first. Ignored for other schedule modes. |
| `--with-audio` | unchanged | Generate audio in video output on supported models. `--with-audio` enables; `--with-audio=false` disables. Available on `submit`, `cost` and `rerun`; separate from reference input `--audio` |
| `--audio` | - | Reference audio for `character2video` with SD (`3.2_a`), Q4, Drama, Wan 3, or HappyWan. SD/Q4: at most 3 files, WAV/MP3; SD ≤15 MiB and Q4 ≤20 MiB each. Drama: at most 10 files, local WAV/MP3 ≤15 MiB, rounded duration 4–30s each and ≤30s total. Q4: rounded duration 1–16s each. SD: rounded duration 2–15s each and ≤15s total. Wan 3: at most 5 files, ≤15 MiB each and ≤15s total, with no specified per-file minimum duration. HappyWan: at most 10 files, WAV/MP3 ≤15 MiB each, 2–45s each and ≤45s total |
| `--transition` | - | For `img2video` / `headtailimg2video`: `3.0` uses `creative` / `stable` (`img2video` defaults to `stable`, head/tail omission stays omitted), `3.1` / `3.2` select variants with `pro` / `speed`; `img2video` on 3.0/3.1/3.2 requires a transition, while first/last-frame mode allows omission; `character2video 3.2` requires a transition (`pro` / `speed` / `pro_ad` select its variants) (marketing mode: 3–16s); `text2video 3.2` uses `pro` / `speed` for variant selection; other known protocol values are also forwarded. Known values are forwarded unchanged for backend trials, entitlement and pricing; Q4 clears it later and Drama/Wan do not use it for generation |
| `--sample-count` | 1 | Positive int32; Drama, Wan 3, and HappyWan allow 1–4. Other entitlement and dynamic limits are checked by the backend |
| `--codec` | h265 | `h264`, `h265`, `h264_pro`, `h265_pro`; the server checks membership for pro codecs |
| `--movement-amplitude` | auto | Video motion intensity |

Seedance 2.6 image and first/last-frame tasks and PixVerse V7 image-to-video accept an omitted prompt. Other combinations require nonempty text. Limits count Unicode characters. The server also checks the text after expanding material references.

| Model / task | Maximum characters per text prompt |
|--------------|------------------------------------|
| Q4 (`3.4`) `img2video` and `character2video` | 20000 |
| Wan 3 (`viduq2-drama-std`), all four video task types | 20000 |
| HappyWan (`happywan`), `character2video` | 15000 |
| Seedance 2.6 standard/Flash and MAGI-2 | 15000 |
| Kling 4.0 | 25000 |
| Kling 4.5 | 22000 |
| PixVerse V7 | 20000 |
| Other supported generation combinations, including SD, Q3.1 Drama, and image tasks | 5000 |

UTF-8 prompt files read through `--prompt-path` / `--prompt-file` must also fit the local 1 MiB file-reading limit. Ordinary tasks allow up to 20 prompt objects, counting text, images, materials, and other prompts; Drama/Wan use their separate media-count rules. TTS has the separate segment and combined limits documented below.

Output codec selection does not depend on local `ffprobe` availability: submit/cost/rerun preserve the same requested codec. All images are prepared and validated before any upload. The general upload limit is 512 B–10 MiB for the final bytes; larger source images can be compressed to that limit, and model format/geometry checks apply to the prepared result. Material IDs and versions are positive int64 values. HappyWan also accepts material version 0. An empty name remains valid.

`--with-audio` controls generated output audio; `--audio` supplies a reference file and does not enable output audio by itself. Use the same audio choice for `task cost` and `task submit`. Omit the switch to keep current behavior; `task rerun` preserves the historical choice unless overridden. `task rerun --with-audio=false` also disables historical lip-sync settings. Audio support and quotes are determined by the model and backend.

**Task types and constraints:**

The table lists combinations supported by the current CLI. Limits were checked against infer source on 2026-11-16; see the [verification record (Chinese)](docs/parameter-alignment-audit.zh.md#2026-11-16-文档复核). Membership, trials, off-peak quota, and deployment configuration remain subject to server validation.

| Type | Models | Duration | Resolution | Aspect Ratio | Member features |
|------|--------|----------|------------|--------------|-----------------|
| `text2video` | 3.0, 3.1, 3.2, 3.2_a | 3.0→5s, 3.1→2-8s, 3.2→1-16s, 3.2_a→-1/4-15s | 1080p; SD: 480p/720p/1080p | Positive w:h; SD uses its own set | Seedance 2.0; membership above 5s for 3.1, above 10s for Q3 |
| `text2video` (Q3.1 Drama) | `viduq3.1-drama-std` | 4-30s (default 5) | 480p, 720p (default), 1080p | 16:9 (default), 9:16, 1:1, 4:3, 3:4 | Seedance 2.5 |
| `img2video` | 3.0, 3.1, 3.2, 3.2_a | 3.0→5s, 3.1→2-8s, 3.2→1-16s, 3.2_a→-1/4-15s | 1080p; SD: 480p/720p/1080p | — | Seedance 2.0; membership above 5s for 3.1, above 10s for Q3 |
| `img2video` (Q4) | 3.4 | 3-16s | 540p, 720p, 1080p, 2k, 4k | Inferred from image | Membership required above 10s and for 2k/4k |
| `headtailimg2video` | 3.0, 3.1, 3.2, 3.2_a | 3.0→5s, 3.1→2-8s, 3.2→1-16s, 3.2_a→-1/4-15s | 1080p; SD: 480p/720p/1080p | — | Seedance 2.0; membership above 5s for 3.1, above 10s for Q3 |
| `character2video` | 3.0, 3.1, 3.1_pro, 3.2, 3.2_a | 3.0→5s, 3.1→2-8s, 3.1_pro→-1/2-8s, 3.2→1-16s, 3.2_a→-1/4-15s | 1080p; SD: 480p/720p/1080p | Positive w:h; SD uses its own set | Seedance 2.0; membership above 5s for 3.1 / 3.1_pro, above 10s for Q3 |
| `character2video` (Q4) | 3.4 | 1-16s | 540p, 720p, 1080p, 2k, 4k | Positive w:h | Membership required above 10s and for 2k/4k |
| `character2video` (Q3.1 Drama) | `viduq3.1-drama-std` | 4-30s (default 5) | 480p, 720p (default), 1080p | 16:9 (default), 9:16, 1:1, 4:3, 3:4 | Seedance 2.5 |
| `text2video`, `img2video`, `headtailimg2video`, `character2video` (Wan 3) | `viduq2-drama-std` | 2-30s without video; 2-30s with video and input + output ≤30 (default 5) | 480p, 720p (default), 1080p | 16:9 (default), 9:16, 1:1, 4:3, 3:4, 21:9, adaptive | Wan 3 |
| `character2video` (HappyWan) | `happywan` | 2-45s (default 5) | 480p, 720p (default), 1080p | 16:9 (default), 9:16, 1:1, 4:3, 3:4, 21:9, adaptive | HappyWan |
| `text2image` | 3.1, 3.2_fast_m, 3.2_pro_m, 3.2_image_2, 3.2_image_2_5_fast, 3.2_image_2_5_pro | 0 (image) | 1080p, 2k, 4k | Positive w:h/auto; 3.1 limited to 1:10–10:1 | 3.2_pro_m, 3.2_image_2, Image 2.5 Fast / Pro |
| `reference2image` | 3.1, 3.2_fast_m, 3.2_pro_m, 3.2_image_2, 3.2_image_2_5_fast, 3.2_image_2_5_pro | 0 (image) | 1080p, 2k, 4k | Positive w:h/auto; 3.1 limited to 1:10–10:1 | 3.2_pro_m, 3.2_image_2, Image 2.5 Fast / Pro |
| `text2image`, `reference2image` (Image 2.6) | `3.2_image_2_6_fast`, `3.2_image_2_6_pro` | 0 (image) | 1080p (default), 2k, 4k; GIF uses 1080p settings | Positive w:h/auto; GIF uses 1:1 | Image 2.6 Fast / Pro |

**Member features**: Seedance 2.0 (`3.2_a`), Seedance 2.5 (`viduq3.1-drama-std`, also labeled Q3.1 Drama below), Wan 3 (`viduq2-drama-std`), `3.2_pro_m`, `3.2_image_2`, and Image 2.5 (`3.2_image_2_5_fast` / `3.2_image_2_5_pro`) require active membership entitlements, subject to any applicable server-approved trial. These requirements also apply when `task rerun` creates a new task with these models. Credit billing does not establish model access eligibility. A “—” in the table means no membership requirement is documented here.

**Image 2.5 Fast / Pro free trials**: Member features. Free trials are available only with remaining trial quota; active membership entitlements are required after trials are exhausted. Trial eligibility and remaining quota are determined by the server. Trial quotas are tracked separately for Fast / Pro and for text-to-image (`text2image`) / reference-to-image (`reference2image`).

**Image trial settings**: Dedicated trials for `3.2_fast_m`, `3.2_pro_m`, `3.2_image_2`, and Image 2.5 require `1080p`, a single sample, and a mode other than `nopeak`, plus a matching server-side task type, model, and remaining trial quota. These trials do not cover 2k/4k or batch requests; the server determines whether paid generation is available.

**Video duration membership limits**: `3.1` / `3.1_pro` allow up to 5 seconds for free users; 6–8 seconds require membership. Q3 (`3.2`) / Q4 (`3.4`) allow up to 10 seconds for free users; 11–16 seconds require membership. These limits do not apply to image tasks.

Reference counts are model-specific. For `character2video`, Q4 accepts up to **15 direct images**, Seedance 2.0 up to **9**; other supported legacy models with direct images only use the 20-prompt limit (**19 images** with one text). With materials, ordinary legacy models have a **7-image** budget, Q4/Seedance 2.0 use 15/9, and `3.1_pro` uses backend frame slots. An image `material` can expand into several images, or have a different modality: the backend resolves it and allocates its image budget. The CLI does not guess the modality of unclassified materials; phase 19 models count explicitly classified image materials as one slot. Q4 accepts text plus audio-only references; Both Seedance 2.0 and 2.5 require an image, image material, or video reference even when audio is present. Seedance 2.0 allows at most 3 videos and 3 audio files. For `3.1_pro`, the server selects references within a 48-slot budget: each image costs 4 slots, and video uses 4 slots per second as computed by the backend. A reference that does not fit may be omitted in full; this is not a 48-video limit or partial video trimming.

`reference2image` does not share the legacy 7-image validator. With one text prompt, up to **19 direct images** fit the backend's 20-prompt limit. When materials are present, the backend's separate image/material budget is 7: more than 7 direct images are rejected, and expanded material images use the remaining budget. Quote and submit do not resolve materials locally.

Q4 reference audio is WAV/MP3, ≤20 MiB, 1–16 rounded seconds per file, up to 3 files. Seedance 2.0 accepts WAV/MP3 ≤15 MiB, 2–15 rounded seconds per clip and ≤15 seconds per kind. Seedance 2.5 accepts 4–30 rounded seconds per clip and ≤30 seconds per kind. Seedance 2.0 output accepts `-1` (automatic) or 4–15s; Seedance 2.5 accepts 4–30s. Both expose native 480p/720p/1080p output; Seedance 2.0 retains the five standard output ratios plus 21:9 and adaptive; Seedance 2.5 retains the five standard ratios.

Seedance source images must be JPEG/PNG/WebP/BMP/TIFF/GIF, smaller than 30 MiB, sides 300–6000px and ratio 0.4–2.5 inclusive. Source videos are MP4/MOV ≤200 MiB; Seedance 2.0 video pixel counts must be 407,696–8,847,360. Seedance 2.0 references allow 9 images / 3 videos / 3 audios; Seedance 2.5 allows 30 / 10 / 10. Seedance reference generation requires an image or video, rather than audio alone. Local sources are validated before upload compression; existing upload metadata and expanded material components are checked by the server. All three phase 19 models support image/text material references. Video materials are unsupported.

Image 2.5 Fast/Pro supports the five standard ratios plus `3:2`, `2:3`, `21:9`, and `9:21`. Model `3.1` image generation supports `--aspect-ratio auto` (sent as an empty ratio for backend intent analysis) and a custom positive `w:h` within 1:10–10:1. Other image models also accept a parseable positive `w:h` or an empty automatic ratio; ordinary Vidu video ratios are forwarded, while SD/Drama/Wan retain their own explicit ratio sets. Passing syntax validation does not prove that an external execution service supports every custom ratio.

Wan 3 defaults to 5 seconds, 720p, 16:9 and `normal` credits.
It accepts 1-4 samples and rejects
automatic duration (`-1`), off-peak and pass modes. Transition is forwarded for backend policy.
`text2video` accepts text only; `img2video` requires one image;
`headtailimg2video` requires two images, in first/last order. Frame modes do not
accept audio/video references. `character2video` requires at least one reference
and allows up to 10 images, 5 videos and 5 audio files (20 media total), including
audio-only references. Original images (PNG must not have alpha) must be JPEG/PNG/BMP/WEBP with a 20 MiB model limit, sides
240-8000 px and ratio 1:8-8:1, and must also fit the general upload limit. Parseable local videos must be ≤100 MiB, sides
240-4096 px, without the image ratio limit. Each video must be 1-15s; audio has no specified minimum duration,
with at most 15s total per kind; input video plus output duration must be ≤30s. Output must be 2-30s with or without video input. For example, 15s of input video allows 2-15s output; 2s of input allows 2-28s output.
Local audio is WAV/MP3, ≤15 MiB. Existing `ssupload` references are checked by the
server, including the complete duration set when local and uploaded inputs mix.
Quotes are returned by the backend.

```bash
# Wan 3 text generation: 2 seconds, 480p
vidu-cli task submit --type text2video --prompt "a cat walking in the rain" \
  --model-version viduq2-drama-std --duration 2 --resolution 480p --wait

# Wan 3 with generated sound
vidu-cli task submit --type text2video --prompt "waves crashing on a beach" \
  --model-version viduq2-drama-std --duration 3 --with-audio --wait

# Wan 3 multimodal references (local files are uploaded automatically)
vidu-cli task submit --type character2video --prompt "use the character and soundtrack" \
  --model-version viduq2-drama-std --image ./character.jpg \
  --video ./reference.mp4 --audio ./soundtrack.wav --with-audio

# Quote uses identical model defaults; no generation or upload
vidu-cli task cost --type text2video --model-version viduq2-drama-std
```

**HappyWan reference-to-video**

HappyWan requires active membership and uses `normal` credits with 1–4 samples. It generates audio by default as part of the model output. Supply one text prompt and at least one image, video, or audio reference. The model accepts up to 50 images, 10 videos and 10 audios, with 71 prompt items including text and material references. The server checks existing uploads and expands image materials.

- Images support JPEG, PNG, BMP, WebP, TIFF and GIF, up to 30 MiB before the CLI's upload compression, with sides 240–8000 px.
- Videos support MP4/MOV up to 200 MiB, with sides 240–4096 px. Images and videos both require an aspect ratio within 1:8–8:1.
- Audio supports WAV/MP3 up to 15 MiB. Each video or audio clip can be 2–45 seconds, with separate 45-second totals for video and audio. Output has its own 2–45-second limit.

HappyWan quotes use the server's current price. When the task includes reference video, pass its total duration in milliseconds with `--reference-video-duration-ms`. Omit the flag for image/audio-only references.

```bash
# Quote 10 seconds of output with a 5-second reference video
vidu-cli task cost --type character2video --model-version happywan \
  --duration 10 --reference-video-duration-ms 5000

vidu-cli task submit --type character2video --model-version happywan \
  --prompt "Continue the shot in Video 1 with the character in Image 1" \
  --image ./character.jpg --video ./reference.mp4 --duration 10 --wait
```

**Seedance 2.6, MAGI-2, Kling, and PixVerse V7**

All six models require active membership and use `normal` credits. The two Seedance 2.6 variants support one to four outputs. The other four models produce one output per task. Seedance 2.6 and PixVerse V7 always generate audio. Kling 4.5 generates silent 480p drafts and 1080p clips.

| Model ID | Task types | Duration (default) | Resolution (default in bold) |
| --- | --- | --- | --- |
| `viduq4.1-drama-std` | Text, image, first/last frames, reference | 4–30s (5s) | **720p**, 1080p, 4k |
| `viduq4.1-drama-fast` | Text, image, first/last frames, reference | 4–30s (5s) | **720p**, 1080p |
| `magi-2` | Reference | 4–30s (4s) | **1080p** |
| `kling-4.0` | Text, image, first/last frames, reference | 3–30s (5s) | 720p, **1080p**, 4k |
| `kling-4.5` | Text, image, first/last frames | 3–45s (5s) | 480p, **1080p** |
| `pixverse-v7` | Text, first image, reference | 3–60s (5s) | 480p, **720p**, 1080p, 2k |

Use `text2video` for text, `img2video` for a first image, `headtailimg2video` for first and last frames, and `character2video` for references.

- **Seedance 2.6** follows the first image's aspect ratio for image and first/last-frame tasks. Text and reference tasks support 16:9 (default), 9:16, 1:1, 4:3, and 3:4. Reference generation requires an image, image subject, or video. Standard accepts up to 30 images, 10 videos, and 10 audio clips. Flash accepts 10, 5, and 5. Video and audio clips run 4–30s each, with a 30s total per media type.
- **MAGI-2** accepts up to 10 images or image subjects and 5 reference videos. Videos run 2–30s each and total up to 30s. Its quote is based on output duration.
- **Kling 4.0** accepts up to 5 reference videos for image, first/last-frame, and reference tasks. Videos run 3–30s each and total up to 30s. Reference tasks accept up to 10 images or image subjects.
- **PixVerse V7** defaults to `adaptive` for image tasks and 16:9 for text and reference tasks. Reference tasks accept up to 30 images or subjects, 5 videos, and 10 audio clips, including audio-only references. Video and audio clips run 3–30s each, with a 30s total per media type. Use WAV, MP3, or M4A audio.

Reference quotes accept repeatable `--video` URIs for Seedance 2.6 and PixVerse V7 reference tasks and for Kling 4.0 image, first/last-frame, and reference tasks. Upload each clip once and reuse its `ssupload_uri` for quoting and submission. Kling 4.0 quotes use the duration recorded at upload. The server measures it again at submission.

```bash
vidu-cli upload ./reference.mp4
# Replace 123 with the upload ID from the first command
vidu-cli task cost --type character2video --model-version viduq4.1-drama-std \
  --duration 10 --video 'ssupload:?id=123'
vidu-cli task submit --type character2video --model-version viduq4.1-drama-std \
  --duration 10 --video 'ssupload:?id=123' --prompt "Continue the shot" --wait
```

**Image 2.6 output**

Both Image 2.6 variants support `--output-format png|svg|gif` on `task submit`, `task cost`, and `task rerun`. PNG is the default. SVG supports one sample per task. For GIF, `--gif-preset` accepts `640x640_16` (16 frames) or `896x896_9` (9 frames, the default). The server uses square GIF settings regardless of the requested resolution or aspect ratio. Rerun keeps the source format and preset unless overridden.

Image 2.6 requires membership or an eligible trial as determined by the server. It supports normal credits and server-approved Claw Pass usage. Off-peak mode is unavailable.
Add `--use-trial` to `task submit` or `task rerun` to request applicable trial quota. Image 2.6 trials use 1080p settings, one sample, and normal scheduling. `task cost` reports the paid quote.

```bash
vidu-cli task cost --type text2image --model-version 3.2_image_2_6_fast \
  --output-format gif --gif-preset 640x640_16

vidu-cli task submit --type reference2image --model-version 3.2_image_2_6_pro \
  --image ./sketch.png --prompt "Make this a clean vector illustration" \
  --output-format svg --wait --output ./artwork.svg
```

**Examples:**

```bash
# Text to video
vidu-cli task submit \
  --type text2video \
  --prompt "a cat walking in the rain" \
  --model-version 3.2 \
  --duration 8 \
  --resolution 1080p \
  --aspect-ratio 16:9

# Q3.1 Drama (duration, resolution, and aspect ratio use model defaults)
vidu-cli task submit --type text2video --prompt "A quiet street at dawn" \
  --model-version viduq3.1-drama-std

# Image to video (local file or URL)
vidu-cli task submit \
  --type img2video \
  --prompt "the scene comes alive" \
  --model-version 3.1 \
  --duration 4 \
  --resolution 1080p \
  --transition pro \
  --image ./scene.jpg

# First-last frame video
vidu-cli task submit \
  --type headtailimg2video \
  --prompt "smooth transition" \
  --model-version 3.2 \
  --duration 5 \
  --resolution 1080p \
  --transition pro \
  --image ./start.jpg \
  --image ./end.jpg

# Character to video (with element material)
vidu-cli task submit \
  --type character2video \
  --prompt "character walks forward" \
  --model-version 3.2 \
  --duration 4 \
  --resolution 1080p \
  --transition pro \
  --image ./character.jpg \
  --material "mychar:42:1"
```

#### Get task result

```bash
vidu-cli task get <TASK_ID> [--details] [--output <DIR>]
```

Returns `task_id`, `state`, `type`, and `model`; failed tasks also include `err_code` and `err_msg`.

Use `--output` / `-o` to download media files to a local directory when the task is complete:

```bash
vidu-cli task get "$TASK_ID" --output ./results
```

If the task state is not `success`, the download is skipped and the response includes `download_skipped: "task not ready"`.

#### History, details, and waiting

```bash
vidu-cli task list --state success --pagesz 20
vidu-cli task get "$TASK_ID" --details
vidu-cli task wait "$TASK_ID" --timeout 1800 --poll-interval 5 --output ./results
vidu-cli --format table task list
```

Repeat `--state`, `--type`, or `--scene` to filter history; continue cursor pagination with `--page-token`. `get --details` adds raw `input`, `settings`, and `creations` containing actual `creation_id` values.

`submit`, `tts`, `lip-sync`, `compose`, `extend`, `upscale`, `upscale-image`, and `rerun` accept `--wait [--timeout 1800] [--output DIR]`. On submission commands, `--timeout` and `--output` require `--wait`. For example:

```bash
vidu-cli task submit --type text2video --prompt "A quiet street at dawn" \
  --model-version viduq3.1-drama-std --wait --output ./results
```

Progress goes to stderr and the final result goes to stdout. A timeout or interruption stops local waiting without canceling the server task; failure or timeout exits nonzero. `task get` remains a single query.

#### Manage tasks and reuse creations

```bash
vidu-cli task cancel "$TASK_ID"
vidu-cli task delete "$TASK_ID"
vidu-cli task rerun "$TASK_ID" --prompt "Change the scene to a rainy day" --wait
vidu-cli task extend --creation-id 123 --duration 4 --transition extendspeed --wait
vidu-cli task upscale-image --creation-id 123 --resolution 2k --wait
```

Cancellation is allowed before `processing`, except for `clip_compose`. Deletion soft-deletes history and rejects `queueing` or `processing` tasks. The server checks permissions and state.

`rerun` creates a new paid task from one of the six existing image/video submit types. Override the prompt (including `--prompt-path` / `--prompt-file`), model (`--model-version` / `--model`), duration, or resolution; historical references stay in place and a seed does not guarantee identical output. Extension requires an accessible completed 1080p video creation, uses model 3.1 and 1080p, and adds 1–7 seconds. The transition defaults to `extendspeed`, with `extendpro` also available; subscription and total-duration rules apply. Image upscaling takes an existing image creation and defaults to 2k; 720p, 1080p, 2k, and 4k are supported.

When `--model-version` actually changes, rerun keeps its existing migration behavior for variant settings: it preserves compatible selections, or selects `stable` for 3.0 image/first-last-frame video, selects `speed` where 3.1/3.2 requires `pro` or `speed`, or removes a transition the target generation model does not consume. This is a CLI model-migration default, not a backend prohibition. With no model change, explicit historical transitions are preserved for backend trial, entitlement and pricing checks. Historical `codec: unspecified` uses the backend's default codec when rerun. Incompatible scheduling falls back to the target model default (Q4/Drama: `normal`); the inherited vendor model is cleared for server selection. Historical style is preserved, with `general` used when switching to 3.0 without a style. Duration and resolution stay unchanged unless overridden, so adjust them when the target model requires different values.

#### Video upscaling and credit estimates

`task upscale` accepts an existing video creation or one video source. Exactly one of `--creation-id` and `--video` is required. `--resolution` is required and accepts `720p`, `1080p`, `2k`, or `4k`; source creations do not have to be 1080p.

```bash
# Existing creation: read duration automatically, wait, and download
vidu-cli task upscale --creation-id 123 --resolution 2k --wait --output ./results

# Local video: read duration and upload; returns task_id by default
vidu-cli task upscale --video ./input.mp4 --resolution 4k

# Remote source: specify the full source duration in positive integer seconds
vidu-cli task upscale --video 'https://example.com/input.mp4' --duration 8 --resolution 2k
vidu-cli task upscale --video 'ssupload:?id=123' --duration 8 --resolution 1080p

# Estimate with the same source, resolution, and duration rules
vidu-cli task upscale-cost --creation-id 123 --resolution 2k
vidu-cli task upscale-cost --video ./input.mp4 --resolution 4k
vidu-cli task upscale-cost --video 'ssupload:?id=123' --duration 8 --resolution 2k
```

Local files must be nonempty MP4/MOV/AVI videos, at most 500 MiB. Duration is read using the built-in MP4 parser, falling back to local `ffprobe`; an unreadable duration or missing video track is an error. Automatic durations round to integer seconds and must be in `1..2147483647`. `--duration` cannot override a creation or local file's duration. URL/ssupload inputs are not probed remotely: callers must supply the full source duration in that integer range. This value does not trim the video.

`upscale-cost` only requests a quote: it does not upload local files or create tasks, and does not accept `--wait`, `--timeout`, or `--output`. It returns the existing `cost_credits`, `current_credits`, `can_submit`, and `original_cost_credits` fields. Prices come from the server; `can_submit` reflects the balance at quote time and does not guarantee that source validation will pass.

Upscaling uses normal credit scheduling, with the provider selected by the server. Failed submissions are not automatically resubmitted. `--wait` defaults to 1800 seconds; a timeout leaves the task running and preserves its ID. Continue with `vidu-cli task wait "$TASK_ID" --timeout 1800 --output ./results`. Image upscaling remains available through the existing `upscale-image` command.

#### Lip sync

Drive mouth movement on an existing video using text or audio:

```bash
# Text mode
vidu-cli task lip-sync --video ./clip.mp4 --text "Hello, world!" --voice-id English_Aussie_Bloke

# Audio mode
vidu-cli task lip-sync --video ./clip.mp4 --audio ./speech.mp3
```

Supported video: MP4/MOV/AVI ≤500MB. Supported audio: MP3/WAV/AAC/M4A ≤100MB.

#### List available lip-sync voices

```bash
vidu-cli task lip-sync-voices
```

#### TTS (Text-to-Speech)

Convert text to speech audio:

```bash
# Basic usage (single segment)
vidu-cli task tts --prompt "Hello, this is a test." --voice-id English_Trustworth_Man

# Multi-segment with per-segment emotion
vidu-cli task tts \
  --text "Hello everyone!" \
  --text "This is exciting news." \
  --voice-id English_Trustworth_Man \
  --emotion happy \
  --emotion surprised \
  --subtitle-enable=false \
  --speed 1.2 \
  --volume 80 \
  --language-boost "English"
```

`--prompt` (single segment) and `--text` (repeatable, multi-segment) are mutually exclusive. When using `--text`, each `--emotion` flag pairs with the corresponding `--text` segment by order.

The CLI accepts at most 20 nonempty segments, each up to 2000 characters. Infer trims each segment and checks their concatenation: at most 2500 Han characters and 5000 total Unicode characters. Splitting text does not bypass these combined limits. `--subtitle-enable` defaults to true, and the server supports subtitles for a single segment only; multi-segment requests must set `--subtitle-enable=false`. Emotions must be `happy`, `sad`, `angry`, `fearful`, `disgusted`, `surprised`, `calm`, or `neutral`. The current CLI only checks emotion length; the enum and combined character counts are validated by the backend.

**Parameters:**

| Parameter | Required | Default | Range | Description |
|-----------|----------|---------|-------|-------------|
| `--prompt` | Yes* | - | 1-2000 chars | Single-segment text (*mutually exclusive with `--text`) |
| `--text` | Yes* | - | 1–20 segments, 1–2000 chars each | Multi-segment text (*mutually exclusive with `--prompt`); also subject to the combined limits above |
| `--voice-id` | Yes | - | See voice list | Voice ID for speech synthesis |
| `--speed` | No | 1.0 | 0.5-2.0 | Speech speed multiplier |
| `--volume` | No | 80 | 0-100 | Audio volume level |
| `--emotion` | No | - | English enum above, repeatable | Paired by order with `--text`; cannot outnumber text segments |
| `--subtitle-enable` | No | true | true / false | Subtitle JSON for a single segment; set false for multiple segments; alias `--subtitle-enabled` |
| `--language-boost` | No | - | Chinese, English, auto, etc. | Enhance recognition of specific languages/dialects |
| `--schedule-mode` | No | auto | claw_pass, nopeak, normal | Billing/queue mode. `nopeak` uses off-peak quota subject to server rules; `claw_pass` uses pass quota; `normal` uses credits. If omitted, an active claw pass is auto-detected; otherwise normal is used |

#### List available TTS voices

```bash
vidu-cli task tts-voices
```

---

### Cost Estimation

Query credit cost before submitting a task:

```bash
# Video/image tasks
vidu-cli task cost --type text2video --model-version 3.2 --duration 8

# Q3.1 Drama defaults to duration 5, resolution 720p, and aspect ratio 16:9
vidu-cli task cost --type text2video --model-version viduq3.1-drama-std

# TTS tasks (priced by character count)
vidu-cli task tts-cost --text "Hello, this is a test." --voice-id English_Trustworth_Man --pitch 0

# Lip-sync tasks
vidu-cli task lip-sync-cost --duration 5 --voice-id English_Aussie_Bloke
```

---

### Quota

```bash
# Query claw-pass daily quota status
vidu-cli quota pass

# Query user credit balance
vidu-cli quota credit

# Credit transaction records (zero-based numeric pages)
vidu-cli quota records --page 0 --pagesz 20
```

---

### Element

Manage personal, official, and community elements. These commands are available to all users without an environment switch.

`element create` creates a second-generation image element. Pass a numeric category ID from `element tags` to `--tag`. Use local files or HTTP image URLs, or pass existing platform asset IDs separately. The first image is the main image. The service generates a missing description for regular elements.

When creating an element or replacing media with `element update`, supply **1–3 images for regular elements** or **1–20 images for products**. If you also change the category, use the new category's limit.

```bash
vidu-cli element tags
vidu-cli element create --name "Product" --tag "$TAG_ID" --image ./product.png
vidu-cli element create --name "Product" --tag "$TAG_ID" --asset-id "$ASSET_ID"
# --asset_id is also accepted for creation and image replacement.
vidu-cli element update "$ELEMENT_ID" --asset_id "$ASSET_ID"
vidu-cli element update "$ELEMENT_ID" --tag "$TAG_ID"
```

**Products**

Use the numeric product category ID for `$PRODUCT_TAG_ID`. Supply `--name` and the images separately. Pass a JSON object or file path to `--brief` to set `extension.brief`.

```bash
vidu-cli element create --tag "$PRODUCT_TAG_ID" --name "Travel backpack" --image ./front.jpg --video ./demo.mp4 --brief ./product.json
vidu-cli element update "$ELEMENT_ID" --asset-id "$IMAGE_ASSET_ID" --video ./new.mp4
vidu-cli element update "$ELEMENT_ID" --image ./new.jpg
vidu-cli element update "$ELEMENT_ID" --image ./new.jpg --video ./front.mp4 --video ./side.mp4
vidu-cli element update "$ELEMENT_ID" --brief ./updated-product.json
```

Products accept repeated `--video` flags for local files, HTTP(S) URLs or completed material upload URIs (`ssupload:?id=...`). Uploads support MP4, MOV and WebM up to 50 MiB per file. Videos do not count toward the image limit.

**Supplying media replaces all existing images and videos.** Include every item you want in the result. Passing only images removes existing videos. When supplying video, include images via `--image` or `--asset-id`. Omitting all media flags leaves the media unchanged.

**Supplying `--brief` replaces the entire `extension.brief`.** Include all fields you want to keep. Sending only a price removes the previous brand, selling points and other details. Omit `--brief` to keep the current Brief or pass `--brief '{}'` to clear it. Use `--name` to rename a product. The server ignores `product_name` in the Brief. Media metadata in the Brief never triggers uploads or replaces assets.

Generation is an optional discovery condition: `--edition 1` selects first-generation elements and `--edition 2` selects second-generation elements. Usually no selection is needed; omit it to browse without a generation filter. It can be combined with supported keyword/category conditions and pagination.

| Command and source | Generation filter |
| --- | --- |
| `list` / `search --source personal` | `--edition 1` or `2` |
| `list` / `search --source official` | `--edition 1` or `2` |
| `favorites --source official` | `--edition 1` or `2` |
| `search` / `favorites --source community` | Not supported |

`list` defaults to personal; `search` and `favorites` default to community. Community search and collection lists do not support `--edition`. Personal/official search accepts edition as its only condition.

```bash
# Usually no generation selection is needed
vidu-cli element list --keyword "Product"

# Filter by generation when needed
vidu-cli element list --source official --edition 2 --keyword "Product"
vidu-cli element search --source personal --edition 1 --keyword "Character"
vidu-cli element search --source official --edition 2
vidu-cli element favorites --source official --edition 2
```

Personal, official and community discovery lists include `description`, truncated to 100 characters; missing descriptions are returned as an empty string. Use `get` for the full description.

The response field `edition` identifies element generation: `1` for first generation and `2` for second generation. Table output displays 第一代 / 第二代. Usually no generation filter is needed.

Get, update, delete and collection actions take an element ID without an edition argument. First-generation elements support personal label edits through `--label` / `--clear-labels`. Second-generation elements do not support personal labels. Create and second-generation updates accept one `--tag` platform category ID. Both generations support name and description edits. Update-name validity is checked by the service. First-generation updates support personal labels and preserve the existing style when editing the description; image replacement is currently unavailable. Image replacement with `--image` or `--asset-id` is supported only for second-generation image elements. Updating the tag replaces the existing category. You can submit a category change and replacement media in one update. `--tag` conflicts with `--label` and `--clear-labels`. Editing names, descriptions or images requires permission to edit the element. `--recaption` edits the description; a name/description edit does not re-upload images.

### Creations

```bash
vidu-cli creation list --page 0 --pagesz 20
vidu-cli creation list --favorites-only --page 0 --pagesz 20
vidu-cli creation favorite 123
vidu-cli creation unfavorite 123
```

Lists use numeric pages (offset pagination) and return `total`. Favorites include creations you can access, including other creators' work. Use creation IDs returned by `task get --details` or creation lists.

### Personal cloned voices

```bash
vidu-cli voice create --audio ./voice-sample.wav --name "My narrator" --wait --timeout 1800
vidu-cli voice list --pagesz 20
vidu-cli voice get "$VOICE_ID"
vidu-cli voice update "$VOICE_ID" --name "New narrator" --description "Story narration"
vidu-cli voice wait "$VOICE_ID" --timeout 1800
vidu-cli task tts --prompt "Hello" --voice-id "$VOICE_ID" --wait
```

Set `VOICE_ID` to the personal `voice_...` ID returned by create/list. Supply a local recording of 10–300 seconds, at most 20 MiB. Upload completion performs synchronous moderation; only approved audio is submitted for cloning using its `ssupload` URI. Cloning is paid by default. `--use-trial` explicitly requests a trial and never automatically falls back to a paid submission.

Without `--wait`, create returns the ID after upload moderation and clone submission. With it, create also waits for cloning. `--timeout` requires `--wait`, applies only to clone waiting, and defaults to 1800 seconds. `voice wait` uses SSE and has no polling interval; timeout or interruption leaves server cloning running. Lists use `--page-token` cursors. Create does not accept a description; change it afterward with update. There is no voice delete command. Existing `task tts-voices` and `task lip-sync-voices` continue to list official static voices.

## License

MIT

### Phase 19: Seedance 2.0 / 2.5 and Wan 3.0 references


Use `3.2_a` for Seedance 2.0, `viduq3.1-drama-std` for Seedance 2.5, and `viduq2-drama-std` for Wan 3.0. Membership is checked by the server. Seedance 2.0 accepts up to 9 images / 3 videos / 3 audios; Seedance 2.5 accepts 30 / 10 / 10. Native output resolutions are 480p, 720p and 1080p. Seedance images must be smaller than 30 MiB, JPEG/PNG/WebP/BMP/TIFF/GIF, with sides 300–6000px and ratio 0.4–2.5. Videos are MP4/MOV, ≤200 MiB; audio is WAV/MP3, ≤15 MiB. Seedance 2.0 references round to 2–15 seconds each and ≤15 seconds per kind; Seedance 2.5 references round to 4–30 seconds each and ≤30 seconds per kind.

All three models support image/text `--material name:id:version` references. The server classifies subjects and fills the remaining image budget in component order after direct images. Image subjects consume one slot, text subjects become prompt descriptions, and video subjects are unsupported. Seedance reference generation requires an image or video rather than audio alone; Wan retains audio-only reference support. Existing upload metadata and material component geometry are validated by the server.

Wan output must be 2-30 seconds with or without video references. Input video duration plus output duration must not exceed 30 seconds. Wan PNG inputs must not have an alpha channel; original image sizes and dimensions are checked before compression.

```bash
vidu-cli task submit --type character2video --model-version viduq3.1-drama-std \
  --prompt "A cinematic scene" --image ./reference.png --video ./reference.mp4 \
  --material hero:123:1 --duration 30 --resolution 720p --wait
```

### Off-peak confirmation and batch acceleration

For `--schedule-mode nopeak`, the CLI reads the authenticated account's shared preference. A new account is quoted the accelerated credit cost and receives `NopeakConfirmationRequired`; **no generation request is submitted**. Show the cost and low-speed notice to the user, ask them to choose, then repeat the generation command with `--nopeak-accelerated=true` or `--nopeak-accelerated=false` only after their confirmation. Do not interpret the recommended accelerated default as consent.

An accelerated choice becomes the account default across machines and agents. Subsequent accelerated calls still display the current credit cost. Low-speed confirmation is limited to three successful submissions per account in total, including the initial choice; switching to acceleration does not reset the count. After three choices, unspecified calls use the saved mode with a low-speed reminder when applicable. Choices and counts are saved only after task creation succeeds; failed creation does not change them. An explicit choice overrides the saved default. `task rerun` uses the current account choice rather than copying an old task's acceleration setting. `task cost`, `task tts-cost`, and `task lip-sync-cost` are read-only; quoting never saves a choice or increases its count.

`task compose` keeps its existing scheduling and cancellation behavior. Video composition does not support off-peak credit acceleration and does not use CLI mode confirmation, shared preferences, or upgrade gating.

```sh
# Request a quote and, if needed, user confirmation before creating anything.
vidu-cli task submit --type text2video --model-version 3.2 \
  --prompt "A sunrise" --duration 8 --resolution 1080p --schedule-mode nopeak

# After the user confirms accelerated generation:
vidu-cli task submit --type text2video --model-version 3.2 \
  --prompt "A sunrise" --duration 8 --resolution 1080p --schedule-mode nopeak \
  --nopeak-accelerated=true

# After the user chooses low speed, use the same command with:
# --nopeak-accelerated=false

# Quote existing queued low-speed tasks; does not charge or accelerate.
vidu-cli task accelerate 1001 1002
# After displaying the per-task quote and total and obtaining confirmation:
vidu-cli task accelerate 1001 1002 --confirm
```

Batch acceleration preserves per-task results. Only tasks eligible under the existing backend queue rules can accelerate. At least one successful acceleration also saves the account's accelerated default; an entirely failed batch does not change it. The execution request contains task IDs only; the backend checks eligibility and the current price again.

The server applies the account rollout to CLI requests. Outside the rollout, only low-speed off-peak is available; explicit acceleration, acceleration quotes, and batch acceleration are rejected. Inside the rollout, an old CLI generation request missing `settings.nopeak_accelerated` receives `CliUpgradeRequired`. Ask the user to confirm updating through their original installation channel, update, then retry. App, Web, cloud MCP, normal generation, and pass mode keep their existing behavior.

Insufficient credits never cause an automatic downgrade or resubmission. Ask the user to add credits or explicitly choose low speed. Write requests are not automatically retried. The existing backend controls the accelerated price, rounding, off-peak quota, queue priority, waiting configuration, cancellation and failure refunds; the CLI does not calculate or submit a debit amount.
