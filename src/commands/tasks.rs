use crate::{client, validators};
use lofty::prelude::AudioFile;
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};

#[derive(Debug, PartialEq, Eq)]
struct NormalizedTaskSettings {
    duration: i64,
    resolution: String,
    aspect_ratio: Option<String>,
}

#[derive(clap::Args, Default)]
pub struct ImageOutputOptions {
    #[arg(long, value_parser = clap::builder::PossibleValuesParser::new(validators::IMAGE26_FORMATS),
        help = "Image output format. Image 2.6 supports png (default), svg, and gif. Rerun preserves the source format by default.")]
    output_format: Option<String>,
    #[arg(long, value_parser = clap::builder::PossibleValuesParser::new(validators::IMAGE26_GIF_PRESETS),
        help = concat!(
            "Image 2.6 GIF requests support only 896×896 at 9 frames (896x896_9, default) ",
            "or 640×640 at 16 frames (640x640_16). Other size and frame count combinations will fail."
        ))]
    gif_preset: Option<String>,
    #[arg(skip)]
    pub(super) use_trial: bool,
}

impl ImageOutputOptions {
    pub fn with_trial(mut self, use_trial: bool) -> Self {
        self.use_trial = use_trial;
        self
    }

    pub(super) fn apply(&self, settings: &mut Value) {
        if let Some(format) = &self.output_format {
            settings["output_format"] = json!(format);
            if format != "gif" {
                settings.as_object_mut().unwrap().remove("gif_preset");
            }
        }
        if let Some(preset) = &self.gif_preset {
            settings["gif_preset"] = json!(preset);
        }
        if self.use_trial {
            settings["use_trial"] = json!(true);
        }
    }
}

fn generation_video_defaults(
    task_type: &str,
    model: &str,
) -> Option<(i64, &'static str, Option<&'static str>)> {
    validators::video_model_defaults(task_type, model).or_else(|| {
        matches!(
            model,
            validators::DRAMA_MODEL_VERSION
                | validators::WAN_MODEL_VERSION
                | validators::HAPPYWAN_MODEL_VERSION
        )
        .then_some((5, "720p", Some("16:9")))
    })
}

/// Match the backend's request normalization before shared settings validation.
/// Used by submit, quote, and rerun so all three send the same effective settings.
pub(super) fn normalize_generation_settings(task_type: &str, settings: &mut Value) {
    let Some(settings) = settings.as_object_mut() else {
        return;
    };
    let model = settings
        .get("model_version")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    if settings
        .get("sample_count")
        .is_none_or(|value| value.as_i64() == Some(0))
    {
        settings.insert("sample_count".into(), json!(1));
    }
    if ["text2image", "reference2image"].contains(&task_type) {
        settings.insert("duration".into(), json!(0));
        if validators::is_image26_model(&model) {
            if settings
                .get("output_format")
                .is_none_or(|value| value == "")
            {
                settings.insert("output_format".into(), json!("png"));
            }
            if settings.get("resolution").is_none_or(|value| value == "") {
                settings.insert("resolution".into(), json!("1080p"));
            }
            if settings
                .get("output_format")
                .is_some_and(|value| value == "gif")
            {
                if settings.get("gif_preset").is_none_or(|value| value == "") {
                    settings.insert(
                        "gif_preset".into(),
                        json!(validators::IMAGE26_DEFAULT_GIF_PRESET),
                    );
                }
                settings.insert("resolution".into(), json!("1080p"));
                settings.insert("aspect_ratio".into(), json!("1:1"));
            }
        }
    } else if let Some((default_duration, default_resolution, default_ratio)) =
        generation_video_defaults(task_type, &model)
    {
        if settings
            .get("duration")
            .is_none_or(|value| value.as_i64() == Some(0))
        {
            settings.insert("duration".into(), json!(default_duration));
        }
        if settings.get("resolution").is_none_or(|value| value == "") {
            settings.insert("resolution".into(), json!(default_resolution));
        }
        if let Some(default_ratio) = default_ratio {
            if settings.get("aspect_ratio").is_none_or(|value| value == "") {
                settings.insert("aspect_ratio".into(), json!(default_ratio));
            }
        } else {
            // Seedance 2.6 image tasks derive their ratio from the first frame.
            settings.remove("aspect_ratio");
        }
        if validators::always_generates_audio(&model) {
            settings.insert("with_audio".into(), json!(true));
        }
    }
    // Preserve explicit transitions: Vidu uses the original value for trials,
    // entitlement checks and pricing before a model may ignore or clear it.
    if settings
        .get("transition")
        .and_then(Value::as_str)
        .is_some_and(|value| value.is_empty() || value == "unspecified")
    {
        settings.remove("transition");
    }
    if model == "3.0"
        && task_type == "img2video"
        && settings
            .get("transition")
            .is_none_or(|value| value.as_str() == Some(""))
    {
        settings.insert("transition".into(), json!("stable"));
    }
    if model == "3.0"
        && task_type == "text2video"
        && settings
            .get("style")
            .is_none_or(|value| value.as_str() == Some(""))
    {
        settings.insert("style".into(), json!("general"));
    }
}

fn normalize_task_settings(
    task_type: &str,
    model_version: &str,
    duration: Option<i64>,
    resolution: Option<&str>,
    aspect_ratio: Option<&str>,
    legacy_resolution_default: Option<&str>,
) -> Result<NormalizedTaskSettings, String> {
    let is_image_type = task_type == "text2image" || task_type == "reference2image";
    let video_defaults = generation_video_defaults(task_type, model_version);
    let duration = if is_image_type {
        0
    } else {
        duration
            .or_else(|| video_defaults.map(|(duration, _, _)| duration))
            .ok_or_else(|| "duration is required for this task type".to_string())?
    };
    let resolution = resolution
        .or_else(|| {
            video_defaults
                .map(|(_, resolution, _)| resolution)
                .or_else(|| validators::is_image26_model(model_version).then_some("1080p"))
                .or(legacy_resolution_default)
        })
        .ok_or_else(|| "resolution is required for this model".to_string())?
        .to_string();
    let mut normalized =
        json!({"model_version": model_version, "duration": duration, "resolution": resolution});
    if let Some(aspect_ratio) = aspect_ratio {
        normalized["aspect_ratio"] = json!(aspect_ratio);
    }
    normalize_generation_settings(task_type, &mut normalized);
    Ok(NormalizedTaskSettings {
        duration: normalized["duration"].as_i64().unwrap(),
        resolution: normalized["resolution"].as_str().unwrap().into(),
        aspect_ratio: normalized["aspect_ratio"].as_str().map(str::to_string),
    })
}

// Keep the established CLI option mapping and shared call signature.
#[allow(clippy::too_many_arguments)]
fn build_submit_body(
    task_type: &str,
    prompts: Vec<Value>,
    duration: i64,
    model_version: &str,
    aspect_ratio: Option<&str>,
    transition: Option<&str>,
    resolution: &str,
    sample_count: i64,
    codec: &str,
    movement_amplitude: &str,
    schedule_mode: Option<&str>,
    with_audio: Option<bool>,
    image_output: &ImageOutputOptions,
) -> Value {
    let mut body = json!({
        "type": task_type,
        "input": {
            "prompts": prompts,
            "editor_mode": "normal",
            "enhance": true
        },
        "settings": {
            "duration": duration,
            "model_version": model_version,
            "sample_count": sample_count,
            "codec": codec,
            "resolution": resolution,
        }
    });

    if let Some(mode) = schedule_mode {
        body["settings"]["schedule_mode"] = json!(mode);
    }
    if let Some(with_audio) = validators::always_generates_audio(model_version)
        .then_some(true)
        .or(with_audio)
    {
        body["input"]["with_audio"] = json!(with_audio);
        body["settings"]["with_audio"] = json!(with_audio);
    }
    if let Some(ar) = aspect_ratio {
        body["settings"]["aspect_ratio"] = json!(ar);
    }
    if let Some(tr) = transition {
        body["settings"]["transition"] = json!(tr);
    }
    if movement_amplitude != "auto" {
        body["settings"]["movement_amplitude"] = json!(movement_amplitude);
    }
    image_output.apply(&mut body["settings"]);
    normalize_generation_settings(task_type, &mut body["settings"]);
    body
}

fn build_credit_query_params(body: &Value) -> std::collections::HashMap<String, String> {
    let mut params =
        std::collections::HashMap::from([("type".into(), body["type"].as_str().unwrap().into())]);
    for (key, value) in body["settings"].as_object().unwrap() {
        let value = value
            .as_str()
            .map(str::to_string)
            .unwrap_or_else(|| value.to_string());
        params.insert(format!("settings.{key}"), value);
    }
    params
}

fn resolve_schedule_mode(explicit: Option<&str>, model_version: Option<&str>) -> String {
    match validators::preferred_schedule_mode(model_version, explicit) {
        Ok(Some(mode)) => return mode,
        Ok(None) => {}
        Err(err) => client::fail("client_error", &err, None, None, None),
    }
    let base = client::base_url();
    let data = client::request_json(
        "GET",
        &format!("{}/credit/v1/claw-pass/status", base),
        None,
        None,
        None,
    );
    let has_pass = data
        .get("has_pass")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    if has_pass {
        "claw_pass".to_string()
    } else {
        "normal".to_string()
    }
}
/// Pick the effective prompt text from `--prompt` and `--prompt-path`.
///
/// `--prompt` wins when both are provided. When only `--prompt-path` is set we
/// read the file via `validators::read_prompt_file`. Errors are reported
/// through the standard `client::fail` JSON contract.
fn resolve_prompt_inputs(prompt: Option<&str>, prompt_path: Option<&str>) -> Option<String> {
    if let Some(text) = prompt {
        return Some(text.to_string());
    }
    if let Some(path) = prompt_path {
        match validators::read_prompt_file(path) {
            Ok(s) => return Some(s),
            Err(e) => client::fail("client_error", &e, None, None, None),
        }
    }
    None
}

fn generation_preflight_prompts(
    prompt: Option<&str>,
    images: &[String],
    materials: &[String],
    audios: &[String],
    videos: &[String],
) -> Result<Vec<Value>, String> {
    let mut prompts: Vec<_> = prompt
        .into_iter()
        .map(|content| json!({"type": "text", "content": content}))
        .collect();
    for (kind, inputs) in [("image", images), ("audio", audios), ("video", videos)] {
        prompts.extend(inputs.iter().map(|input| {
            let content = if input.starts_with("ssupload:") {
                input.as_str()
            } else {
                "ssupload:?id=1"
            };
            json!({"type": kind, "content": content})
        }));
    }
    for material in materials {
        let parts: Vec<_> = material.split(':').collect();
        if parts.len() != 3 {
            return Err(format!(
                "Invalid material format '{}'. Expected 'name:id:version'",
                material
            ));
        }
        prompts.push(json!({"type": "material", "name": parts[0], "material": {"id": parts[1], "version": parts[2]}}));
    }
    Ok(prompts)
}

enum PreparedImageInput {
    Uploaded(String),
    Local(crate::commands::upload::PreparedImage),
}

fn prepare_generation_image_input(
    input: &str,
    model_version: &str,
) -> Result<PreparedImageInput, String> {
    if input.starts_with("ssupload:") {
        return Ok(PreparedImageInput::Uploaded(input.into()));
    }
    let mut temporary = None;
    let path = if input.starts_with("http://") || input.starts_with("https://") {
        let mut response = reqwest::blocking::get(input)
            .and_then(reqwest::blocking::Response::error_for_status)
            .map_err(|error| {
                format!(
                    "Failed to download image: {}",
                    client::network_error_message(error, input)
                )
            })?;
        let mut file = tempfile::NamedTempFile::new()
            .map_err(|error| format!("Cannot prepare image: {error}"))?;
        std::io::copy(&mut response, &mut file)
            .map_err(|error| format!("Cannot download image: {error}"))?;
        temporary = Some(file);
        temporary
            .as_ref()
            .unwrap()
            .path()
            .to_str()
            .ok_or("Image path is not valid UTF-8")?
    } else {
        input
    };
    if validators::is_seedance26(model_version)
        || [
            validators::SEEDANCE_2_0_MODEL_VERSION,
            validators::DRAMA_MODEL_VERSION,
        ]
        .contains(&model_version)
    {
        validators::validate_seedance_image_file(path)?;
    } else if [
        validators::WAN_MODEL_VERSION,
        validators::HAPPYWAN_MODEL_VERSION,
    ]
    .contains(&model_version)
    {
        let error = validators::validate_wan_image_file(path, model_version);
        if !error.is_empty() {
            return Err(error);
        }
    }
    let image = crate::commands::upload::prepare_image(path)?;
    validate_prepared_generation_image(&image, model_version)?;
    drop(temporary);
    Ok(PreparedImageInput::Local(image))
}

fn validate_prepared_generation_image(
    image: &crate::commands::upload::PreparedImage,
    model_version: &str,
) -> Result<(), String> {
    if model_version == validators::WAN_MODEL_VERSION {
        if !["image/jpeg", "image/png", "image/bmp", "image/webp"].contains(&image.mime.as_str()) {
            return Err("Wan 3 reference images must be JPEG, PNG, BMP, or WebP".into());
        }
        validators::validate_wan_media_dimensions(image.width, image.height, 8000, "Wan 3")?;
    } else if validators::is_seedance26(model_version)
        || [
            validators::SEEDANCE_2_0_MODEL_VERSION,
            validators::DRAMA_MODEL_VERSION,
        ]
        .contains(&model_version)
    {
        if ![
            "image/jpeg",
            "image/png",
            "image/webp",
            "image/bmp",
            "image/tiff",
            "image/gif",
        ]
        .contains(&image.mime.as_str())
        {
            return Err(
                "Seedance reference images must be JPEG, PNG, WebP, BMP, TIFF or GIF".into(),
            );
        }
        validators::validate_seedance_image_dimensions(image.width, image.height)?;
    }
    Ok(())
}

fn reference_audio_durations(
    task_type: &str,
    model_version: &str,
    audios: &[String],
    has_reference_video: bool,
) -> Vec<Option<f64>> {
    let err = validators::validate_reference_audio_count(task_type, model_version, audios.len());
    if !err.is_empty() {
        client::fail("client_error", &err, None, None, None);
    }
    let mut total = 0.0;
    audios
        .iter()
        .map(|audio| {
            if audio.starts_with("ssupload:") {
                return None;
            }
            if audio.starts_with("http://") || audio.starts_with("https://") {
                client::fail("client_error", "HTTP/HTTPS URLs are not supported for audio input. Use a local file path or ssupload:?id=...", None, None, None);
            }
            let err = validators::validate_reference_audio_file_for_model(audio, model_version);
            if !err.is_empty() {
                client::fail("client_error", &err, None, None, None);
            }
            let duration = read_audio_duration_f64(audio);
            // New reference models and HappyWan validate their audio durations in milliseconds.
            total += if validators::is_seedance26(model_version)
                || matches!(model_version, validators::HAPPYWAN_MODEL_VERSION | validators::PIXVERSE_MODEL_VERSION)
            {
                (duration * 1000.0).round() / 1000.0
            } else {
                duration.round()
            };
            if let Err(err) = validate_reference_audio_duration(
                model_version,
                duration,
                total,
                has_reference_video,
            ) {
                client::fail("client_error", &err, None, None, None);
            }
            Some(duration)
        })
        .collect()
}

fn validate_reference_audio_duration(
    model_version: &str,
    duration: f64,
    total_duration: f64,
    _has_reference_video: bool,
) -> Result<(), String> {
    if model_version == validators::HAPPYWAN_MODEL_VERSION {
        return validate_happywan_reference_duration("audio", duration, total_duration);
    }
    if validators::is_seedance26(model_version)
        || model_version == validators::PIXVERSE_MODEL_VERSION
    {
        let min = if model_version == validators::PIXVERSE_MODEL_VERSION {
            3.0
        } else {
            4.0
        };
        if !(min * 1000.0..=30_000.0).contains(&(duration * 1000.0).round())
            || total_duration > 30.0
        {
            return Err(format!("{model_version} reference audio must be {min}–30s per clip and at most 30s in total"));
        }
        return Ok(());
    }
    let duration = duration.round();
    let range = match model_version {
        "3.4" => Some((1.0, 16.0)),
        validators::SEEDANCE_2_0_MODEL_VERSION => Some((2.0, 15.0)),
        validators::DRAMA_MODEL_VERSION => Some((4.0, 30.0)),
        // Wan audio has a total-duration limit, but no documented per-file minimum.
        validators::WAN_MODEL_VERSION => None,
        _ => None,
    };
    if let Some((min, max)) = range {
        if !(min..=max).contains(&duration) {
            return Err(format!(
                "Audio duration {:.3}s out of range [{}, {}]s",
                duration, min, max
            ));
        }
    }
    if [
        validators::SEEDANCE_2_0_MODEL_VERSION,
        validators::WAN_MODEL_VERSION,
    ]
    .contains(&model_version)
        && total_duration > 15.0
    {
        return Err(format!(
            "Total audio duration {:.1}s exceeds 15s",
            total_duration
        ));
    }
    if model_version == validators::DRAMA_MODEL_VERSION && total_duration > 30.0 {
        return Err(format!(
            "Total audio duration {:.1}s exceeds 30s",
            total_duration
        ));
    }
    Ok(())
}

fn validate_local_reference_video_durations(
    model_version: &str,
    durations: &[f64],
) -> Result<(), String> {
    if model_version == validators::HAPPYWAN_MODEL_VERSION {
        let total_ms: f64 = durations
            .iter()
            .map(|duration| (duration * 1000.0).round())
            .sum();
        for &duration in durations {
            validate_happywan_reference_duration("video", duration, total_ms / 1000.0)?;
        }
        return Ok(());
    }
    if let Some(min_ms) = match model_version {
        validators::SEEDANCE_26_MODEL_VERSION | validators::SEEDANCE_26_FLASH_MODEL_VERSION => {
            Some(4_000.0)
        }
        validators::KLING4_MODEL_VERSION | validators::PIXVERSE_MODEL_VERSION => Some(3_000.0),
        validators::MAGI2_MODEL_VERSION => Some(2_000.0),
        _ => None,
    } {
        let mut total_ms = 0.0;
        for duration in durations {
            let ms = (duration * 1000.0).round();
            if !(min_ms..=30_000.0).contains(&ms) {
                return Err(format!(
                    "{model_version} reference video must be {}–30s per clip",
                    min_ms / 1000.0
                ));
            }
            total_ms += ms;
        }
        if total_ms > 30_000.0 {
            return Err(format!(
                "{model_version} reference videos must be at most 30s in total"
            ));
        }
        return Ok(());
    }
    if ![
        validators::SEEDANCE_2_0_MODEL_VERSION,
        validators::DRAMA_MODEL_VERSION,
        validators::WAN_MODEL_VERSION,
    ]
    .contains(&model_version)
    {
        return Ok(());
    }
    let durations: Vec<f64> = durations.iter().map(|duration| duration.round()).collect();
    let is_drama = model_version == validators::DRAMA_MODEL_VERSION;
    if [
        validators::SEEDANCE_2_0_MODEL_VERSION,
        validators::WAN_MODEL_VERSION,
    ]
    .contains(&model_version)
    {
        let min = if model_version == validators::SEEDANCE_2_0_MODEL_VERSION {
            2.0
        } else {
            1.0
        };
        if let Some(duration) = durations.iter().find(|d| !(min..=15.0).contains(*d)) {
            return Err(format!(
                "{} local video duration {:.3}s out of range [{}, 15]s",
                model_version, duration, min
            ));
        }
    }
    if is_drama {
        if let Some(duration) = durations.iter().find(|d| !(4.0..=30.0).contains(*d)) {
            return Err(format!(
                "Drama local video duration {:.3}s out of range [4, 30]s",
                duration
            ));
        }
    }
    let total: f64 = durations.iter().sum();
    let max_total = if is_drama { 30.0 } else { 15.0 };
    if total > max_total {
        let message = if is_drama {
            format!("Total local video duration {:.1}s exceeds 30s", total)
        } else {
            format!("Total video duration {:.1}s exceeds 15s", total)
        };
        return Err(message);
    }
    Ok(())
}

fn validate_happywan_reference_duration(
    kind: &str,
    duration: f64,
    total: f64,
) -> Result<(), String> {
    let min = validators::HAPPYWAN_MIN_DURATION;
    let max = validators::HAPPYWAN_MAX_DURATION;
    if !((min * 1000) as f64..=(max * 1000) as f64).contains(&(duration * 1000.0).round()) {
        return Err(format!(
            "HappyWan reference {kind} duration must be {min}–{max}s"
        ));
    }
    if (total * 1000.0).round() > (max * 1000) as f64 {
        return Err(format!(
            "HappyWan total reference {kind} duration must not exceed {max}s"
        ));
    }
    Ok(())
}

fn inspect_reference_videos(
    task_type: &str,
    model_version: &str,
    videos: &[String],
) -> Vec<Option<f64>> {
    let video_error =
        validators::validate_reference_video_count(task_type, model_version, videos.len());
    if !video_error.is_empty() {
        client::fail("client_error", &video_error, None, None, None);
    }
    let is_wan_model = [
        validators::WAN_MODEL_VERSION,
        validators::HAPPYWAN_MODEL_VERSION,
    ]
    .contains(&model_version);

    let durations: Vec<Option<f64>> = videos
        .iter()
        .map(|video_input| {
            if video_input.starts_with("ssupload:") {
                // The backend validates the complete metadata set for existing uploads.
                return None;
            }
            if video_input.starts_with("http://") || video_input.starts_with("https://") {
                client::fail("client_error", "HTTP/HTTPS URLs are not supported for video input. Use a local file path or ssupload:?id=...", None, None, None);
            }

            let new_video_model = validators::video_model_defaults(task_type, model_version).is_some();
            let err = if is_wan_model {
                validators::validate_wan_video_file(video_input, model_version)
            } else if new_video_model {
                validators::validate_model_reference_video_file(video_input, model_version)
            } else if [validators::SEEDANCE_2_0_MODEL_VERSION, validators::DRAMA_MODEL_VERSION].contains(&model_version) {
                validators::validate_seedance_video_file(video_input)
            } else {
                validators::validate_reference_video_file(video_input)
            };
            if !err.is_empty() {
                client::fail("client_error", &err, None, None, None);
            }
            let metadata = match read_local_video_metadata(video_input) {
                Ok(metadata) => metadata,
                Err(error) => client::fail(
                    "client_error",
                    &format_local_video_metadata_error(video_input, error),
                    None,
                    None,
                    None,
                ),
            };
            // Phase 19 specifies a pixel-count range only for Seedance 2.0 videos.
            // Existing upload references remain validated by the server.
            if model_version == validators::SEEDANCE_2_0_MODEL_VERSION {
                let (w, h) = metadata.dimensions.unwrap_or_else(|| client::fail(
                    "client_error", &format_local_video_dimensions_error(video_input), None, None, None));
                let pixels = u64::from(w) * u64::from(h);
                if !(407_696..=8_847_360).contains(&pixels) {
                    client::fail("client_error", &format!("Seedance 2.0 video dimensions {w}x{h} require 407696-8847360 pixels"), None, None, None);
                }
            }
            if is_wan_model {
                let (w, h) = metadata.dimensions.unwrap_or_else(|| client::fail(
                    "client_error", &format_local_video_dimensions_error(video_input), None, None, None));
                let dimensions = if model_version == validators::HAPPYWAN_MODEL_VERSION {
                    validators::validate_wan_media_dimensions(w, h, 4096, "HappyWan")
                } else {
                    validators::validate_wan_video_dimensions(w, h)
                };
                if let Err(error) = dimensions {
                    client::fail("client_error", &error, None, None, None);
                }
            }
            let duration = if new_video_model {
                read_video_container_duration(video_input).or(metadata.duration)
            } else {
                metadata.duration
            };
            if duration.is_none()
                && (new_video_model || is_wan_model || [validators::SEEDANCE_2_0_MODEL_VERSION, validators::DRAMA_MODEL_VERSION].contains(&model_version))
            {
                client::fail("client_error", &format_local_video_duration_error(video_input), None, None, None);
            }
            duration
        })
        .collect();
    let local_durations: Vec<f64> = durations.iter().filter_map(|duration| *duration).collect();
    if let Err(err) = validate_local_reference_video_durations(model_version, &local_durations) {
        client::fail("client_error", &err, None, None, None);
    }
    durations
}

/// Apply the 30s combined budget to known input durations, using upload metadata rounding.
fn validate_wan_video_output_duration(
    output_duration: i64,
    durations: &[Option<f64>],
) -> Result<(), String> {
    let total: f64 = durations
        .iter()
        .flatten()
        .map(|duration| duration.round())
        .sum();
    if total > 0.0 && total + output_duration as f64 > 30.0 {
        return Err("Wan 3 input video duration plus output duration must not exceed 30s".into());
    }
    Ok(())
}

// Keep the established CLI option mapping and shared call signature.
#[allow(clippy::too_many_arguments)]
pub fn submit(
    task_type: &str,
    prompt: Option<&str>,
    prompt_path: Option<&str>,
    images: &[String],
    materials: &[String],
    audios: &[String],
    videos: &[String],
    duration: Option<i64>,
    model_version: &str,
    aspect_ratio: Option<&str>,
    transition: Option<&str>,
    resolution: Option<&str>,
    sample_count: i64,
    codec: &str,
    movement_amplitude: &str,
    schedule_mode: Option<&str>,
    with_audio: Option<bool>,
    nopeak_accelerated: Option<bool>,
    image_output: &ImageOutputOptions,
) -> Value {
    let schedule_mode = schedule_mode.or(image_output.use_trial.then_some("normal"));
    validators::validate_output_audio(task_type, with_audio)
        .unwrap_or_else(|err| client::fail("client_error", &err, None, None, None));
    let optional_prompt = validators::video_prompt_is_optional(task_type, model_version);
    let prompt = resolve_prompt_inputs(prompt, prompt_path)
        .filter(|text| !optional_prompt || !text.trim().is_empty());
    if prompt.is_none() && !optional_prompt {
        client::fail(
            "client_error",
            "Either --prompt or --prompt-path is required",
            None,
            None,
            None,
        );
    }
    let settings = normalize_task_settings(
        task_type,
        model_version,
        duration,
        resolution,
        aspect_ratio,
        None,
    )
    .unwrap_or_else(|err| client::fail("client_error", &err, None, None, None));
    let preferred_schedule =
        validators::preferred_schedule_mode(Some(model_version), schedule_mode)
            .unwrap_or_else(|err| client::fail("client_error", &err, None, None, None));

    // Validate all model-specific options and reference counts before performing uploads.
    let preflight_prompts =
        generation_preflight_prompts(prompt.as_deref(), images, materials, audios, videos)
            .unwrap_or_else(|err| client::fail("client_error", &err, None, None, None));
    let preflight_body = build_submit_body(
        task_type,
        preflight_prompts,
        settings.duration,
        model_version,
        settings.aspect_ratio.as_deref(),
        transition,
        &settings.resolution,
        sample_count,
        codec,
        movement_amplitude,
        preferred_schedule.as_deref(),
        with_audio,
        image_output,
    );
    let preflight_error = validators::validate_task_body(&preflight_body);
    if !preflight_error.is_empty() {
        client::fail("client_error", &preflight_error, None, None, None);
    }

    let video_durations = inspect_reference_videos(task_type, model_version, videos);
    if model_version == validators::WAN_MODEL_VERSION {
        if let Err(error) = validate_wan_video_output_duration(settings.duration, &video_durations)
        {
            client::fail("client_error", &error, None, None, None);
        }
    }
    let audio_durations =
        reference_audio_durations(task_type, model_version, audios, !videos.is_empty());
    // Decode and prepare the complete image set before the first upload. HTTP
    // inputs go through the same format, size, and model checks as local files.
    let prepared_images: Vec<_> = images
        .iter()
        .map(|image| {
            prepare_generation_image_input(image, model_version)
                .unwrap_or_else(|err| client::fail("client_error", &err, None, None, None))
        })
        .collect();
    let schedule_mode = resolve_schedule_mode(schedule_mode, Some(model_version));
    let mut prompts: Vec<_> = prompt
        .into_iter()
        .map(|content| json!({"type": "text", "content": content}))
        .collect();

    // Process images (auto-upload local files / URLs)
    for image in prepared_images {
        let ssupload_uri = match image {
            PreparedImageInput::Uploaded(uri) => uri,
            PreparedImageInput::Local(image) => {
                crate::commands::upload::upload_prepared_image(image)
            }
        };
        prompts.push(json!({"type": "image", "content": ssupload_uri}));
    }

    for mat in materials {
        let parts: Vec<&str> = mat.split(':').collect();
        if parts.len() != 3 {
            client::fail(
                "client_error",
                &format!(
                    "Invalid material format '{}'. Expected 'name:id:version'",
                    mat
                ),
                None,
                None,
                None,
            );
        }
        prompts.push(json!({
            "type": "material",
            "name": parts[0],
            "material": {"id": parts[1], "version": parts[2]}
        }));
    }

    for (audio_input, duration) in audios.iter().zip(audio_durations) {
        let uri = if let Some(duration) = duration {
            let mut metadata = serde_json::Map::new();
            metadata.insert("duration".to_string(), json!(duration.to_string()));
            crate::commands::upload::upload_reference_media_with_metadata(
                audio_input,
                Some(metadata),
            )
        } else {
            audio_input.clone()
        };
        let name = Path::new(audio_input)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("audio");
        prompts.push(json!({"type": "audio", "content": uri, "name": name}));
    }

    // Process video inputs after validating every local clip. Existing ssupload
    // references remain untouched so the backend can validate their full set.
    for (video_input, duration) in videos.iter().zip(video_durations) {
        let uri = if video_input.starts_with("ssupload:") {
            video_input.clone()
        } else {
            let mut metadata = serde_json::Map::new();
            if let Some((width, height)) = read_mp4_dimensions(video_input) {
                // Files reads image-width/image-height for uploaded videos too.
                metadata.insert("image-width".to_string(), json!(width.to_string()));
                metadata.insert("image-height".to_string(), json!(height.to_string()));
            }
            if let Some(duration) = duration {
                metadata.insert("duration".to_string(), json!(duration.to_string()));
            }
            crate::commands::upload::upload_reference_media_with_metadata(
                video_input,
                Some(metadata),
            )
        };
        let name = Path::new(video_input)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("video");
        prompts.push(json!({"type": "video", "content": uri, "name": name}));
    }

    let mut body = build_submit_body(
        task_type,
        prompts,
        settings.duration,
        model_version,
        settings.aspect_ratio.as_deref(),
        transition,
        &settings.resolution,
        sample_count,
        codec,
        movement_amplitude,
        Some(&schedule_mode),
        with_audio,
        image_output,
    );

    let err = validators::validate_task_body(&body);
    if !err.is_empty() {
        client::fail("client_error", &err, None, None, None);
    }

    let nopeak_info = super::task_ops::prepare_nopeak(&mut body, nopeak_accelerated);
    let base = client::base_url();
    let data = client::request_json(
        "POST",
        &format!("{}/vidu/v1/tasks", base),
        None,
        Some(&body),
        None,
    );
    let task_id = data
        .get("id")
        .map(|v| match v {
            Value::String(s) => s.clone(),
            Value::Number(n) => n.to_string(),
            _ => String::new(),
        })
        .unwrap_or_default();
    if task_id.is_empty() {
        client::fail(
            "parse_error",
            &format!("No task id in response: {}", data),
            None,
            None,
            None,
        );
    }
    super::task_ops::attach_nopeak_cost(json!({"task_id": task_id}), nopeak_info)
}

pub fn get_result(task_id: &str, output: Option<&str>, details: bool) -> Value {
    let base = client::base_url();
    let data = client::request_json(
        "GET",
        &format!("{}/vidu/v1/tasks/{}", base, task_id),
        None,
        None,
        None,
    );
    task_result(task_id, &data, output, details)
}

/// Format a fetched task and optionally download its artifacts.
pub fn task_result(task_id: &str, data: &Value, output: Option<&str>, details: bool) -> Value {
    let state = data.get("state").and_then(|v| v.as_str()).unwrap_or("");
    let task_type = data.get("type").and_then(|v| v.as_str()).unwrap_or("");
    let model = data
        .get("input")
        .and_then(|v| v.get("model_name"))
        .and_then(|v| v.as_str())
        .unwrap_or("");

    let mut result = json!({
        "task_id": task_id,
        "state": state,
        "type": task_type,
        "model": model,
    });

    if details {
        result["input"] = data.get("input").cloned().unwrap_or(Value::Null);
        result["settings"] = data.get("settings").cloned().unwrap_or(Value::Null);
        result["creations"] = json!(data
            .get("creations")
            .and_then(Value::as_array)
            .map(|creations| creations.iter().map(normalize_creation).collect::<Vec<_>>())
            .unwrap_or_default());
    }

    if state == "failed" {
        result["err_code"] = json!(data.get("err_code").and_then(|v| v.as_str()).unwrap_or(""));
        result["err_msg"] = json!(data.get("err_msg").and_then(|v| v.as_str()).unwrap_or(""));
    }

    if let Some(output_path) = output {
        if state == "success" {
            let media_urls: Vec<&str> = data
                .get("creations")
                .and_then(|v| v.as_array())
                .map(|arr| arr.iter().filter_map(download_url_for_creation).collect())
                .unwrap_or_default();
            let subtitle_urls: Vec<&str> = data
                .get("creations")
                .and_then(|v| v.as_array())
                .map(|arr| arr.iter().filter_map(subtitle_url_for_creation).collect())
                .unwrap_or_default();

            let artifact_count = media_urls.len() + subtitle_urls.len();
            let output_target = resolve_download_output_target(output_path, artifact_count);

            let http_client = reqwest::blocking::Client::new();
            let mut downloaded: Vec<String> = Vec::new();
            let urls = media_urls
                .iter()
                .enumerate()
                .map(|(i, url)| (*url, None, i, false))
                .chain(
                    subtitle_urls
                        .iter()
                        .map(|url| (*url, Some(subtitle_download_filename(task_id)), 0, true)),
                );
            for (url, filename, file_index, is_subtitle) in urls {
                match http_client
                    .get(url)
                    .timeout(std::time::Duration::from_secs(60))
                    .send()
                {
                    Ok(resp) => {
                        let status = resp.status().as_u16();
                        if status >= 400 {
                            client::fail(
                                "http_error",
                                &format!("Download failed: HTTP {}", status),
                                Some(status),
                                None,
                                None,
                            );
                        }
                        let is_svg = resp
                            .headers()
                            .get(reqwest::header::CONTENT_TYPE)
                            .and_then(|value| value.to_str().ok())
                            .and_then(|value| value.split(';').next())
                            .is_some_and(|mime| mime.trim().eq_ignore_ascii_case("image/svg+xml"));
                        let bytes = resp.bytes().unwrap_or_else(|e| {
                            client::fail(
                                "client_error",
                                &format!(
                                    "Failed to read response bytes: {}",
                                    client::network_error_message(e, url)
                                ),
                                None,
                                None,
                                None,
                            );
                        });
                        let bytes = if is_subtitle {
                            preprocess_subtitle_json(&bytes)
                        } else {
                            bytes.to_vec()
                        };
                        let filepath = match filename {
                            Some(filename) => output_target.path_for_name(&filename),
                            None => {
                                let ext = if is_svg {
                                    "svg"
                                } else {
                                    ext_from_bytes(&bytes)
                                };
                                output_target.path_for(task_id, file_index, ext)
                            }
                        };
                        std::fs::write(&filepath, &bytes).unwrap_or_else(|e| {
                            client::fail(
                                "client_error",
                                &format!("Failed to write file {}: {}", filepath.display(), e),
                                None,
                                None,
                                None,
                            );
                        });
                        downloaded.push(filepath.to_string_lossy().to_string());
                    }
                    Err(e) => {
                        client::fail(
                            "network_error",
                            &format!(
                                "Failed to download: {}",
                                client::network_error_message(e, url)
                            ),
                            None,
                            None,
                            None,
                        );
                    }
                }
            }
            result["downloaded_files"] = json!(downloaded);
        } else {
            result["download_skipped"] = json!("task not ready");
        }
    }

    result
}

fn normalize_creation(creation: &Value) -> Value {
    let mut normalized = creation.clone();
    if let Some(fields) = normalized.as_object_mut() {
        let id = fields
            .get("creation_id")
            .filter(|id| id.is_string() || id.is_number())
            .or_else(|| {
                fields
                    .get("id")
                    .filter(|id| id.is_string() || id.is_number())
            })
            .cloned();
        if let Some(id) = id {
            fields.insert("creation_id".to_string(), id);
        }
    }
    normalized
}

enum DownloadOutputTarget {
    Directory(PathBuf),
    File(PathBuf),
}

impl DownloadOutputTarget {
    fn path_for(&self, task_id: &str, index: usize, ext: &str) -> PathBuf {
        match self {
            DownloadOutputTarget::Directory(dir) => {
                dir.join(format!("{}_{}.{}", task_id, index, ext))
            }
            DownloadOutputTarget::File(path) => path.clone(),
        }
    }

    fn path_for_name(&self, filename: &str) -> PathBuf {
        match self {
            DownloadOutputTarget::Directory(dir) => dir.join(filename),
            DownloadOutputTarget::File(path) => path.clone(),
        }
    }
}

fn resolve_download_output_target(output: &str, artifact_count: usize) -> DownloadOutputTarget {
    let path = Path::new(output);
    if path.exists() && path.is_dir() {
        std::fs::create_dir_all(path).unwrap_or_else(|e| {
            client::fail(
                "client_error",
                &format!("Failed to create output directory: {}", e),
                None,
                None,
                None,
            );
        });
        return DownloadOutputTarget::Directory(path.to_path_buf());
    }

    let looks_like_file = path
        .file_name()
        .and_then(|name| name.to_str())
        .map(|name| Path::new(name).extension().is_some())
        .unwrap_or(false);
    if looks_like_file {
        if artifact_count > 1 {
            client::fail(
                "client_error",
                "-o/--output as a file path is only supported for single-artifact tasks",
                None,
                None,
                None,
            );
        }
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent).unwrap_or_else(|e| {
                    client::fail(
                        "client_error",
                        &format!("Failed to create output parent directory: {}", e),
                        None,
                        None,
                        None,
                    );
                });
            }
        }
        return DownloadOutputTarget::File(path.to_path_buf());
    }

    std::fs::create_dir_all(path).unwrap_or_else(|e| {
        client::fail(
            "client_error",
            &format!("Failed to create output directory: {}", e),
            None,
            None,
            None,
        );
    });
    DownloadOutputTarget::Directory(path.to_path_buf())
}

fn download_url_for_creation(creation: &Value) -> Option<&str> {
    ["nomark_uri", "download_uri", "uri"]
        .iter()
        .filter_map(|field| creation.get(*field).and_then(|u| u.as_str()))
        .find(|uri| !uri.is_empty())
}

fn subtitle_url_for_creation(creation: &Value) -> Option<&str> {
    creation
        .get("subtitle_uri")
        .and_then(|u| u.as_str())
        .filter(|uri| !uri.is_empty())
}

fn subtitle_download_filename(task_id: &str) -> String {
    format!("{}_subtitle.json", task_id)
}

fn preprocess_subtitle_json(bytes: &[u8]) -> Vec<u8> {
    let value: Value = serde_json::from_slice(bytes).unwrap_or_else(|e| {
        client::fail(
            "client_error",
            &format!("Failed to parse subtitle JSON: {}", e),
            None,
            None,
            None,
        );
    });
    let items = value.as_array().unwrap_or_else(|| {
        client::fail(
            "client_error",
            "Subtitle JSON must be an array",
            None,
            None,
            None,
        );
    });
    let simplified: Vec<Value> = items
        .iter()
        .map(|item| {
            let obj = item.as_object().unwrap_or_else(|| {
                client::fail(
                    "client_error",
                    "Subtitle JSON item must be an object",
                    None,
                    None,
                    None,
                );
            });
            let mut out = Map::new();
            for field in ["text", "time_begin", "time_end"] {
                let value = obj.get(field).unwrap_or_else(|| {
                    client::fail(
                        "client_error",
                        &format!("Subtitle JSON item missing field: {}", field),
                        None,
                        None,
                        None,
                    );
                });
                out.insert(field.to_string(), value.clone());
            }
            Value::Object(out)
        })
        .collect();
    serde_json::to_vec_pretty(&simplified).unwrap_or_else(|e| {
        client::fail(
            "client_error",
            &format!("Failed to serialize subtitle JSON: {}", e),
            None,
            None,
            None,
        );
    })
}

fn normalize_tts_text_arg(text: &str) -> String {
    text.replace("\\n", "\n")
}

// Keep the established CLI option mapping and shared call signature.
#[allow(clippy::too_many_arguments)]
pub fn submit_lip_sync(
    video: &str,
    text: Option<&str>,
    audio: Option<&str>,
    voice_id: &str,
    speed: f64,
    volume: f64,
    enhance: bool,
    codec: &str,
    schedule_mode: Option<&str>,
    nopeak_accelerated: Option<bool>,
) -> Value {
    match (text, audio) {
        (Some(_), Some(_)) => client::fail(
            "client_error",
            "--text and --audio are mutually exclusive",
            None,
            None,
            None,
        ),
        (None, None) => client::fail(
            "client_error",
            "Either --text or --audio is required",
            None,
            None,
            None,
        ),
        _ => {}
    }

    let schedule_mode = resolve_schedule_mode(schedule_mode, None);
    let codec = if codec == "h265" && !crate::commands::upload::ffprobe_available() {
        "h264"
    } else {
        codec
    };

    let err = validators::validate_video_file(video);
    if !err.is_empty() {
        client::fail("client_error", &err, None, None, None);
    }

    let err = validators::validate_lip_sync_speed(speed);
    if !err.is_empty() {
        client::fail("client_error", &err, None, None, None);
    }

    if volume != 0.0 {
        let err = validators::validate_lip_sync_volume(volume);
        if !err.is_empty() {
            client::fail("client_error", &err, None, None, None);
        }
    }

    let video_uri = upload_media_file(video);
    let video_name = Path::new(video)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("video1");
    let video_prompt = json!({"type": "video", "content": video_uri, "name": video_name});

    let (prompts, settings) = if let Some(txt) = text {
        let err = validators::validate_lip_sync_text(txt);
        if !err.is_empty() {
            client::fail("client_error", &err, None, None, None);
        }
        let err = validators::validate_tts_voice_id(voice_id);
        if !err.is_empty() {
            client::fail("client_error", &err, None, None, None);
        }
        let duration = calculate_text_duration(txt);
        if duration < 2 {
            client::fail(
                "client_error",
                "Text is too short, duration must be at least 2 seconds",
                None,
                None,
                None,
            );
        }
        let prompts = vec![json!({"type": "text", "content": txt}), video_prompt];
        let mut settings = json!({"speed": speed, "voice_id": voice_id, "duration": duration, "codec": codec, "schedule_mode": schedule_mode});
        if volume != 0.0 {
            settings["volume"] = json!(volume);
        }
        (prompts, settings)
    } else {
        let audio_path = audio.unwrap();
        let err = validators::validate_audio_file(audio_path);
        if !err.is_empty() {
            client::fail("client_error", &err, None, None, None);
        }
        let duration_f64 = read_audio_duration_f64(audio_path);
        let duration = round_media_duration(duration_f64);

        let mut metadata = serde_json::Map::new();
        metadata.insert("duration".to_string(), json!(duration_f64.to_string()));
        let audio_uri = crate::commands::upload::upload_media_and_get_uri_with_metadata(
            audio_path,
            Some(metadata),
        );

        let audio_name = Path::new(audio_path)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("audio1");
        let prompts = vec![
            video_prompt,
            json!({"type": "audio", "content": audio_uri, "name": audio_name}),
        ];
        let settings =
            json!({"codec": codec, "duration": duration, "schedule_mode": schedule_mode});
        (prompts, settings)
    };

    let mut body = json!({
        "type": "lip_sync",
        "input": {"prompts": prompts, "enhance": enhance},
        "settings": settings,
    });

    let nopeak_info = super::task_ops::prepare_nopeak(&mut body, nopeak_accelerated);
    let base = client::base_url();
    let data = client::request_json(
        "POST",
        &format!("{}/vidu/v1/tasks/tool", base),
        None,
        Some(&body),
        None,
    );
    let task_id = data
        .get("id")
        .map(|v| match v {
            Value::String(s) => s.clone(),
            Value::Number(n) => n.to_string(),
            _ => String::new(),
        })
        .unwrap_or_default();
    if task_id.is_empty() {
        client::fail(
            "parse_error",
            &format!("No task id in response: {}", data),
            None,
            None,
            None,
        );
    }
    super::task_ops::attach_nopeak_cost(json!({"task_id": task_id}), nopeak_info)
}

fn calculate_text_duration(text: &str) -> i64 {
    let has_cjk = text.chars().any(|c| {
        ('\u{4E00}'..='\u{9FFF}').contains(&c)
            || ('\u{3400}'..='\u{4DBF}').contains(&c)
            || ('\u{F900}'..='\u{FAFF}').contains(&c)
    });
    let char_count = text.chars().count() as i64;
    if has_cjk {
        (char_count + 4) / 5
    } else {
        (char_count + 9) / 10
    }
}

fn round_media_duration(duration: f64) -> i64 {
    duration.round() as i64
}

fn read_audio_duration_f64(path: &str) -> f64 {
    match lofty::read_from_path(path) {
        Ok(tagged_file) => {
            let secs = tagged_file.properties().duration().as_secs_f64();
            secs.max(0.1)
        }
        Err(e) => client::fail(
            "client_error",
            &format!("Cannot read audio duration: {}", e),
            None,
            None,
            None,
        ),
    }
}

fn upload_media_file(path: &str) -> String {
    if !Path::new(path).exists() {
        client::fail(
            "client_error",
            &format!("File not found: {}", path),
            None,
            None,
            None,
        );
    }
    let metadata = read_video_duration_f64(path).map(|dur| {
        let mut m = serde_json::Map::new();
        m.insert("duration".to_string(), json!(dur.to_string()));
        m
    });
    crate::commands::upload::upload_media_and_get_uri_with_metadata(path, metadata)
}

pub fn list_voices() {
    list_tts_voices();
}

// Keep the established CLI option mapping and shared call signature.
#[allow(clippy::too_many_arguments)]
pub fn submit_tts(
    prompt: Option<&str>,
    prompt_path: Option<&str>,
    texts: &[String],
    emotions: &[String],
    voice_id: &str,
    speed: f64,
    volume: i32,
    language_boost: Option<&str>,
    subtitle_enable: bool,
    schedule_mode: Option<&str>,
    nopeak_accelerated: Option<bool>,
) -> Value {
    // subtitle only supports single segment (--prompt or single --text)
    if subtitle_enable && texts.len() > 1 {
        client::fail(
            "client_error",
            "subtitle-enable currently supports only single --prompt or single --text",
            None,
            None,
            None,
        );
    }

    let schedule_mode = resolve_schedule_mode(schedule_mode, None);
    // 1. 构建 (content, Option<emotion>) 列表
    // --prompt wins over --prompt-path; the resolver yields an owned String so
    // the borrows in `segments` stay valid.
    let resolved_prompt: Option<String> = resolve_prompt_inputs(prompt, prompt_path);
    let raw_segments: Vec<(&str, Option<&str>)> = if let Some(p) = resolved_prompt.as_deref() {
        if p.trim().is_empty() {
            client::fail("client_error", "Prompt cannot be empty", None, None, None);
        }
        let emo = emotions
            .first()
            .map(|s| s.as_str())
            .filter(|s| !s.trim().is_empty());
        vec![(p, emo)]
    } else if !texts.is_empty() {
        if emotions.len() > texts.len() {
            client::fail("client_error",
                &format!("Too many --emotion values ({}): must not exceed number of --text segments ({})", emotions.len(), texts.len()),
                None, None, None);
        }
        texts
            .iter()
            .enumerate()
            .map(|(i, t)| {
                let emo = emotions
                    .get(i)
                    .map(|s| s.as_str())
                    .filter(|s| !s.trim().is_empty());
                (t.as_str(), emo)
            })
            .collect()
    } else {
        client::fail(
            "client_error",
            "Either --prompt, --prompt-path, or at least one --text is required",
            None,
            None,
            None,
        );
    };
    let segments: Vec<(String, Option<&str>)> = raw_segments
        .into_iter()
        .map(|(content, emo)| (normalize_tts_text_arg(content), emo))
        .collect();

    // 2. 校验段数
    if segments.len() > 20 {
        client::fail(
            "client_error",
            &format!("Too many segments ({}). Maximum: 20", segments.len()),
            None,
            None,
            None,
        );
    }

    // 3. 校验每段内容和 emotion
    for (i, (content, emo)) in segments.iter().enumerate() {
        if content.trim().is_empty() {
            client::fail(
                "client_error",
                &format!("Segment {} text cannot be empty", i + 1),
                None,
                None,
                None,
            );
        }
        let char_count = content.chars().count();
        if char_count > 2000 {
            client::fail(
                "client_error",
                &format!(
                    "Segment {} text too long ({} characters). Maximum: 2000",
                    i + 1,
                    char_count
                ),
                None,
                None,
                None,
            );
        }
        if let Some(e) = emo {
            let err = validators::validate_tts_emotion(e);
            if !err.is_empty() {
                client::fail(
                    "client_error",
                    &format!("Segment {}: {}", i + 1, err),
                    None,
                    None,
                    None,
                );
            }
        }
    }

    // 4. 校验公共参数
    let err = validators::validate_tts_voice_id(voice_id);
    if !err.is_empty() {
        client::fail("client_error", &err, None, None, None);
    }

    let err = validators::validate_tts_speed(speed);
    if !err.is_empty() {
        client::fail("client_error", &err, None, None, None);
    }

    let err = validators::validate_tts_volume(volume);
    if !err.is_empty() {
        client::fail("client_error", &err, None, None, None);
    }

    // 5. 构建 prompts 数组
    let prompts: Vec<serde_json::Value> = segments
        .iter()
        .map(|(content, emo)| {
            let mut p = json!({"type": "text", "content": content});
            if let Some(e) = emo {
                p["audio"] = json!({"emotion": e});
            }
            p
        })
        .collect();

    // 6. 构建 settings
    let mut settings = json!({
        "voice_id": voice_id,
        "speed": speed,
        "vol": volume,
        "subtitle_enable": subtitle_enable,
        "schedule_mode": schedule_mode,
    });

    if let Some(lb) = language_boost {
        let lb_trimmed = lb.trim();
        if !lb_trimmed.is_empty() {
            let err = validators::validate_tts_language_boost(lb_trimmed);
            if !err.is_empty() {
                client::fail("client_error", &err, None, None, None);
            }
            settings["language_boost"] = json!(lb_trimmed);
        }
    }

    let mut body = json!({
        "type": "tts",
        "input": {
            "prompts": prompts,
            "enhance": true
        },
        "settings": settings,
    });

    // 7. 发送请求
    let nopeak_info = super::task_ops::prepare_nopeak(&mut body, nopeak_accelerated);
    let base = client::base_url();
    let data = client::request_json(
        "POST",
        &format!("{}/vidu/v1/tasks", base),
        None,
        Some(&body),
        None,
    );

    let task_id = data
        .get("id")
        .map(|v| match v {
            Value::String(s) => s.clone(),
            Value::Number(n) => n.to_string(),
            _ => String::new(),
        })
        .unwrap_or_default();

    if task_id.is_empty() {
        client::fail(
            "parse_error",
            &format!("No task id in response: {}", data),
            None,
            None,
            None,
        );
    }

    super::task_ops::attach_nopeak_cost(json!({"task_id": task_id}), nopeak_info)
}

pub fn list_tts_voices() {
    let grouped = validators::tts_voices_grouped();
    let total: usize = grouped.iter().map(|(_, v)| v.len()).sum();
    let languages: Vec<serde_json::Value> = grouped
        .into_iter()
        .map(|(lang, voices)| {
            json!({
                "language": lang,
                "count": voices.len(),
                "voice_ids": voices,
            })
        })
        .collect();
    client::ok(json!({
        "total": total,
        "languages": languages,
    }));
}

// --- Compose (视频合成) ---

pub fn compose(
    timeline_input: &str,
    width: Option<i32>,
    height: Option<i32>,
    schedule_mode: Option<&str>,
) -> Value {
    let schedule_mode = resolve_schedule_mode(schedule_mode, None);
    let mut timeline = parse_timeline(timeline_input);
    validate_timeline_clips(&timeline);
    normalize_timeline_urls(&mut timeline);
    validate_track_limits(&timeline);

    let mut output_media_config = serde_json::Map::new();
    if let Some(w) = width {
        output_media_config.insert("width".into(), json!(w));
    }
    if let Some(h) = height {
        output_media_config.insert("height".into(), json!(h));
    }

    let mut body = json!({ "timeline": timeline, "schedule_mode": schedule_mode });
    if !output_media_config.is_empty() {
        body["output_media_config"] = Value::Object(output_media_config);
    }

    let base = client::base_url();
    let data = client::request_json(
        "POST",
        &format!("{}/vidu/v1/clip/compose", base),
        None,
        Some(&body),
        None,
    );

    let task_id = data
        .get("job")
        .and_then(|j| j.get("task_id"))
        .map(|v| match v {
            Value::String(s) => s.clone(),
            Value::Number(n) => n.to_string(),
            _ => String::new(),
        })
        .unwrap_or_default();

    if task_id.is_empty() {
        client::fail(
            "parse_error",
            &format!("No task_id in response: {}", data),
            None,
            None,
            None,
        );
    }
    json!({"task_id": task_id})
}

fn parse_timeline(input: &str) -> Value {
    let looks_like_path = input.ends_with(".json")
        || input.contains('/')
        || input.contains('\\')
        || (Path::new(input).extension().is_some() && !input.starts_with('{'));

    if looks_like_path {
        if !Path::new(input).exists() {
            client::fail(
                "client_error",
                &format!("Timeline file not found: {}", input),
                None,
                None,
                None,
            );
        }
        let content = match std::fs::read_to_string(input) {
            Ok(c) => c,
            Err(e) => client::fail(
                "client_error",
                &format!("Failed to read timeline file: {}", e),
                None,
                None,
                None,
            ),
        };
        match serde_json::from_str(&content) {
            Ok(v) => return v,
            Err(e) => client::fail(
                "client_error",
                &format!("Invalid JSON in timeline file: {}", e),
                None,
                None,
                None,
            ),
        }
    }
    match serde_json::from_str(input) {
        Ok(v) => v,
        Err(e) => client::fail(
            "client_error",
            &format!("Invalid timeline JSON: {}", e),
            None,
            None,
            None,
        ),
    }
}
fn normalize_timeline_urls(timeline: &mut Value) {
    let track_clip_pairs = [
        ("video_tracks", "video_track_clips", "media_url"),
        ("audio_tracks", "audio_track_clips", "media_url"),
        ("subtitle_tracks", "subtitle_track_clips", "file_url"),
    ];

    for (track_key, clip_key, url_key) in &track_clip_pairs {
        if let Some(tracks) = timeline.get_mut(*track_key).and_then(|v| v.as_array_mut()) {
            for track in tracks.iter_mut() {
                if let Some(clips) = track.get_mut(*clip_key).and_then(|v| v.as_array_mut()) {
                    for clip in clips.iter_mut() {
                        if *url_key == "media_url" {
                            if let Some(map) = clip.as_object_mut() {
                                if let Some(Value::String(url)) = map.get_mut("media_url") {
                                    *url = normalize_media_url(url);
                                }
                                let is_ssupload = map
                                    .get("media_url")
                                    .and_then(|v| v.as_str())
                                    .map(|s| s.starts_with("ssupload:"))
                                    .unwrap_or(false);
                                if is_ssupload {
                                    if let Some(val) = map.remove("media_url") {
                                        map.insert("media_id".to_string(), val);
                                    }
                                }
                            }
                        } else if let Some(Value::String(url)) = clip.get_mut(*url_key) {
                            *url = normalize_file_url(url);
                        }
                    }
                }
            }
        }
    }
}

const MAX_TRACKS_PER_TYPE: usize = 100;

fn validate_track_limits(timeline: &Value) {
    let checks = [
        ("video_tracks", "Video"),
        ("audio_tracks", "Audio"),
        ("subtitle_tracks", "Subtitle"),
        ("effect_tracks", "Effect"),
    ];
    for (key, label) in &checks {
        let count = timeline
            .get(key)
            .and_then(|v| v.as_array())
            .map(|a| a.len())
            .unwrap_or(0);
        if count > MAX_TRACKS_PER_TYPE {
            client::fail(
                "client_error",
                &format!(
                    "{} track count ({}) exceeds maximum of {}.",
                    label, count, MAX_TRACKS_PER_TYPE
                ),
                None,
                None,
                None,
            );
        }
    }
}

fn validate_timeline_clips(timeline: &Value) {
    let err = validators::validate_timeline_clips(timeline);
    if !err.is_empty() {
        client::fail("client_error", &err, None, None, None);
    }
}

fn normalize_media_url(url: &str) -> String {
    if url.starts_with("ssupload:") {
        return url.to_string();
    }
    if url.starts_with("http://") || url.starts_with("https://") {
        return url.to_string();
    }
    if Path::new(url).exists() {
        return upload_local_media(url);
    }
    client::fail(
        "client_error",
        &format!(
            "Cannot resolve media_url: '{}'. Expected ssupload:?id=, URL, or local file path.",
            url
        ),
        None,
        None,
        None,
    );
}

fn normalize_file_url(url: &str) -> String {
    if url.starts_with("ssupload:") {
        return url.to_string();
    }
    if url.starts_with("http://") || url.starts_with("https://") {
        return url.to_string();
    }
    if Path::new(url).exists() {
        return upload_local_subtitle(url);
    }
    client::fail(
        "client_error",
        &format!(
            "Cannot resolve file_url: '{}'. Expected ssupload:?id=, URL, or local file path.",
            url
        ),
        None,
        None,
        None,
    );
}

fn upload_local_subtitle(path: &str) -> String {
    if !Path::new(path).exists() {
        client::fail(
            "client_error",
            &format!("Subtitle file not found: {}", path),
            None,
            None,
            None,
        );
    }
    crate::commands::upload::upload_media_and_get_uri(path)
}

const COMPOSE_MAX_IMAGE_SIZE: u64 = 50 * 1024 * 1024;
const COMPOSE_MAX_VIDEO_SIZE: u64 = 500 * 1024 * 1024;

fn validate_compose_media(path: &str) -> Option<(u32, u32)> {
    let file_size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);

    let ext = Path::new(path)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let is_image = matches!(ext.as_str(), "jpg" | "jpeg" | "png" | "bmp" | "webp");
    let is_video = matches!(ext.as_str(), "mp4" | "mov");

    if is_image && file_size > COMPOSE_MAX_IMAGE_SIZE {
        client::fail(
            "client_error",
            &format!(
                "Image too large: {} ({:.1}MB). Maximum: 50MB.",
                path,
                file_size as f64 / 1024.0 / 1024.0
            ),
            None,
            None,
            None,
        );
    }
    if is_video && file_size > COMPOSE_MAX_VIDEO_SIZE {
        client::fail(
            "client_error",
            &format!(
                "Video too large: {} ({:.1}MB). Maximum: 500MB.",
                path,
                file_size as f64 / 1024.0 / 1024.0
            ),
            None,
            None,
            None,
        );
    }

    let dims = if is_image || is_video {
        get_media_dimensions(path, &ext)
    } else {
        None
    };

    if let Some((w, h)) = dims {
        let short = w.min(h);
        if w < 128 || h < 128 {
            client::fail(
                "client_error",
                &format!("Media dimensions too small: {}x{}. Minimum: 128x128.", w, h),
                None,
                None,
                None,
            );
        }
        if w > 4096 || h > 4096 {
            client::fail(
                "client_error",
                &format!(
                    "Media dimensions too large: {}x{}. Maximum: 4096x4096.",
                    w, h
                ),
                None,
                None,
                None,
            );
        }
        if short > 2160 {
            client::fail(
                "client_error",
                &format!(
                    "Short side too large: {}x{} (short side {}). Maximum short side: 2160.",
                    w, h, short
                ),
                None,
                None,
                None,
            );
        }
    }

    dims
}

fn get_media_dimensions(path: &str, ext: &str) -> Option<(u32, u32)> {
    match ext {
        "jpg" | "jpeg" | "png" | "bmp" | "webp" => image::image_dimensions(path).ok(),
        "mp4" | "mov" => read_mp4_dimensions(path),
        _ => None,
    }
}

fn video_track_dimensions(track: &mp4parse::Track) -> Option<(u32, u32)> {
    if track.track_type != mp4parse::TrackType::Video {
        return None;
    }

    let sample_entry_dimensions = track
        .stsd
        .as_ref()
        .and_then(|stsd| stsd.descriptions.first())
        .and_then(|desc| match desc {
            mp4parse::SampleEntry::Video(video) => {
                Some((u32::from(video.width), u32::from(video.height)))
            }
            _ => None,
        })
        .filter(|(width, height)| *width > 0 && *height > 0);
    if sample_entry_dimensions.is_some() {
        return sample_entry_dimensions;
    }

    // The sample entry has no dimensions for codecs such as HEVC. tkhd stores
    // the track dimensions as 16.16 fixed-point values; keep its declared
    // width/height, matching the coded dimensions returned above.
    let header = track.tkhd.as_ref()?;
    let dimensions = (header.width >> 16, header.height >> 16);
    (dimensions.0 > 0 && dimensions.1 > 0).then_some(dimensions)
}

#[derive(Debug, Default)]
struct LocalVideoMetadata {
    dimensions: Option<(u32, u32)>,
    duration: Option<f64>,
}

#[derive(Debug)]
enum LocalVideoMetadataReadError {
    FileOpen(std::io::Error),
    Parse(mp4parse::Error),
    NoVideoTrack,
}

fn local_video_metadata_from_context(
    context: &mp4parse::MediaContext,
) -> Result<LocalVideoMetadata, LocalVideoMetadataReadError> {
    let first_video_track = context
        .tracks
        .iter()
        .find(|track| track.track_type == mp4parse::TrackType::Video)
        .ok_or(LocalVideoMetadataReadError::NoVideoTrack)?;

    Ok(LocalVideoMetadata {
        // Preserve the existing semantics: dimensions use the first video
        // track that has readable dimensions; duration uses the first video track.
        dimensions: context.tracks.iter().find_map(video_track_dimensions),
        duration: video_track_duration_f64(first_video_track),
    })
}

fn read_local_video_metadata(
    path: &str,
) -> Result<LocalVideoMetadata, LocalVideoMetadataReadError> {
    read_local_video_metadata_with_probe(path, "ffprobe")
}

fn read_local_video_metadata_with_probe(
    path: &str,
    probe: &str,
) -> Result<LocalVideoMetadata, LocalVideoMetadataReadError> {
    let file = std::fs::File::open(path).map_err(LocalVideoMetadataReadError::FileOpen)?;
    let mut reader = std::io::BufReader::new(file);
    let parsed = mp4parse::read_mp4(&mut reader)
        .map_err(LocalVideoMetadataReadError::Parse)
        .and_then(|context| local_video_metadata_from_context(&context));
    probe_missing_video_metadata(path, probe, parsed)
}

fn probe_missing_video_metadata(
    path: &str,
    probe: &str,
    parsed: Result<LocalVideoMetadata, LocalVideoMetadataReadError>,
) -> Result<LocalVideoMetadata, LocalVideoMetadataReadError> {
    if parsed
        .as_ref()
        .is_ok_and(|metadata| metadata.dimensions.is_some() && metadata.duration.is_some())
    {
        return parsed;
    }
    // MP4/MOV parsing is built in. Other containers can use the user's existing
    // ffprobe without narrowing the backend's video/* input contract.
    let probed = std::process::Command::new(probe)
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=codec_type,width,height,duration:format=duration",
            "-of",
            "json",
            "-i",
            path,
        ])
        .output()
        .ok()
        .filter(|output| output.status.success())
        .and_then(|output| serde_json::from_slice::<Value>(&output.stdout).ok())
        .and_then(|value| local_video_metadata_from_probe(&value));
    match (parsed, probed) {
        (Ok(native), Some(probed)) => Ok(supplement_local_video_metadata(native, probed)),
        (Ok(native), None) => Ok(native),
        (Err(_), Some(probed)) => Ok(probed),
        (Err(error), None) => Err(error),
    }
}

fn supplement_local_video_metadata(
    native: LocalVideoMetadata,
    probed: LocalVideoMetadata,
) -> LocalVideoMetadata {
    LocalVideoMetadata {
        dimensions: native.dimensions.or(probed.dimensions),
        duration: native.duration.or(probed.duration),
    }
}

fn local_video_metadata_from_probe(value: &Value) -> Option<LocalVideoMetadata> {
    let stream = value
        .get("streams")?
        .as_array()?
        .iter()
        .find(|stream| stream["codec_type"].as_str() == Some("video"))?;
    let dimensions = stream
        .get("width")
        .and_then(Value::as_u64)
        .zip(stream.get("height").and_then(Value::as_u64))
        .and_then(|(width, height)| Some((u32::try_from(width).ok()?, u32::try_from(height).ok()?)))
        .filter(|(width, height)| *width > 0 && *height > 0);
    let duration = |value: &Value| {
        value
            .as_f64()
            .or_else(|| value.as_str()?.parse::<f64>().ok())
            .filter(|duration| duration.is_finite() && *duration > 0.0)
    };
    Some(LocalVideoMetadata {
        dimensions,
        duration: stream
            .get("duration")
            .and_then(duration)
            .or_else(|| value.get("format")?.get("duration").and_then(duration)),
    })
}

fn format_local_video_metadata_error(path: &str, error: LocalVideoMetadataReadError) -> String {
    match error {
        LocalVideoMetadataReadError::FileOpen(error) => format!(
            "Cannot open reference video '{}': {}. Check the file path and permissions.",
            path, error
        ),
        LocalVideoMetadataReadError::Parse(error) => format!(
            "Cannot inspect video metadata for '{}': built-in MP4/MOV parser failed ({}) and ffprobe could not read it. Install ffprobe or re-export as MP4/MOV.",
            path, error
        ),
        LocalVideoMetadataReadError::NoVideoTrack => {
            format!("No video track found in reference video '{}'.", path)
        }
    }
}

fn format_local_video_dimensions_error(path: &str) -> String {
    format!(
        "Video track in reference video '{}' has no readable dimensions; re-export as MP4/MOV and retry.",
        path
    )
}

fn format_local_video_duration_error(path: &str) -> String {
    format!(
        "Video track in reference video '{}' has no readable duration metadata; re-export as MP4/MOV and retry.",
        path
    )
}

fn video_track_duration_f64(track: &mp4parse::Track) -> Option<f64> {
    if track.track_type != mp4parse::TrackType::Video {
        return None;
    }
    let duration = track.duration?;
    let timescale = track.timescale?;
    (timescale.0 > 0).then_some(duration.0 as f64 / timescale.0 as f64)
}

fn read_mp4_dimensions(path: &str) -> Option<(u32, u32)> {
    read_local_video_metadata(path).ok()?.dimensions
}

pub(super) fn read_video_duration_f64(path: &str) -> Option<f64> {
    read_local_video_metadata(path).ok()?.duration
}

fn read_video_container_duration(path: &str) -> Option<f64> {
    let output = std::process::Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            "format=duration",
            "-of",
            "default=nw=1:nk=1",
            "-i",
            path,
        ])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let duration = std::str::from_utf8(&output.stdout)
        .ok()?
        .trim()
        .parse::<f64>()
        .ok()?;
    (duration.is_finite() && duration > 0.0).then_some(duration)
}

pub(super) fn video_upload_metadata(path: &str) -> Result<Map<String, Value>, String> {
    // The upload is model-independent. The highest supported video limit is Kling 4.0's.
    let error = validators::validate_video_upload_file(path, validators::MAX_VIDEO_UPLOAD_BYTES);
    if !error.is_empty() {
        return Err(error);
    }
    let metadata = read_local_video_metadata(path)
        .map_err(|error| format_local_video_metadata_error(path, error))?;
    let (width, height) = metadata
        .dimensions
        .ok_or_else(|| format_local_video_dimensions_error(path))?;
    let duration = read_video_container_duration(path)
        .or(metadata.duration)
        .filter(|duration| *duration > 0.0)
        .ok_or_else(|| format_local_video_duration_error(path))?;
    Ok(Map::from_iter([
        ("image-width".to_string(), json!(width.to_string())),
        ("image-height".to_string(), json!(height.to_string())),
        ("duration".to_string(), json!(duration.to_string())),
    ]))
}

fn upload_local_media(path: &str) -> String {
    if !Path::new(path).exists() {
        client::fail(
            "client_error",
            &format!("Media file not found: {}", path),
            None,
            None,
            None,
        );
    }
    let dims = validate_compose_media(path);
    upload_compose_media(path, dims)
}

fn upload_compose_media(path: &str, dims: Option<(u32, u32)>) -> String {
    let mut metadata = dims.map(|(w, h)| {
        let mut m = serde_json::Map::new();
        m.insert("image-width".into(), json!(w.to_string()));
        m.insert("image-height".into(), json!(h.to_string()));
        m
    });
    if let Some(dur) = read_video_duration_f64(path) {
        let m = metadata.get_or_insert_with(serde_json::Map::new);
        m.insert("duration".to_string(), json!(dur.to_string()));
    }
    crate::commands::upload::upload_media_and_get_uri_with_metadata(path, metadata)
}

// Keep the established CLI option mapping and shared call signature.
#[allow(clippy::too_many_arguments)]
pub fn query_credits(
    task_type: &str,
    model_version: &str,
    duration: Option<i64>,
    resolution: Option<&str>,
    aspect_ratio: Option<&str>,
    transition: Option<&str>,
    sample_count: i64,
    codec: &str,
    schedule_mode: Option<&str>,
    with_audio: Option<bool>,
    nopeak_accelerated: Option<bool>,
    reference_video_duration_ms: Option<i64>,
    videos: &[String],
    image_output: &ImageOutputOptions,
) {
    if reference_video_duration_ms.is_some() && model_version != validators::HAPPYWAN_MODEL_VERSION
    {
        client::fail(
            "client_error",
            "--reference-video-duration-ms is only supported for HappyWan quotes",
            None,
            None,
            None,
        );
    }
    if !videos.is_empty() {
        if !validators::is_seedance26(model_version)
            && !matches!(
                model_version,
                validators::KLING4_MODEL_VERSION | validators::PIXVERSE_MODEL_VERSION
            )
        {
            client::fail(
                "client_error",
                "--video quotes are supported for Seedance 2.6, Seedance 2.6 Flash, Kling 4.0, and PixVerse V7",
                None, None, None,
            );
        }
        let error =
            validators::validate_reference_video_count(task_type, model_version, videos.len());
        if !error.is_empty() {
            client::fail("client_error", &error, None, None, None);
        }
        if videos.iter().any(|uri| {
            uri.strip_prefix("ssupload:?id=")
                .or_else(|| uri.strip_prefix("ssupload://?id="))
                .and_then(|id| id.parse::<i64>().ok())
                .is_none_or(|id| id <= 0)
        }) {
            client::fail(
                "client_error",
                "task cost --video requires an uploaded video URI (ssupload:?id=...). Use vidu-cli upload <video> to obtain one.",
                None, None, None,
            );
        }
    }
    validators::validate_output_audio(task_type, with_audio)
        .unwrap_or_else(|err| client::fail("client_error", &err, None, None, None));
    let settings = normalize_task_settings(
        task_type,
        model_version,
        duration,
        resolution,
        aspect_ratio,
        Some("1080p"),
    )
    .unwrap_or_else(|err| client::fail("client_error", &err, None, None, None));
    let preferred_schedule =
        validators::preferred_schedule_mode(Some(model_version), schedule_mode)
            .unwrap_or_else(|err| client::fail("client_error", &err, None, None, None));
    let mut quote_body = build_submit_body(
        task_type,
        Vec::new(),
        settings.duration,
        model_version,
        settings.aspect_ratio.as_deref(),
        transition,
        &settings.resolution,
        sample_count,
        codec,
        "auto",
        preferred_schedule.as_deref(),
        with_audio,
        image_output,
    );
    let err = validators::validate_generation_settings(task_type, &quote_body["settings"]);
    if !err.is_empty() {
        client::fail("client_error", &err, None, None, None);
    }
    let schedule_mode = resolve_schedule_mode(schedule_mode, Some(model_version));
    quote_body["settings"]["schedule_mode"] = json!(schedule_mode);
    let mut params = build_credit_query_params(&quote_body);
    if let Some(duration_ms) = reference_video_duration_ms {
        params.insert(
            "reference_video_duration_ms".into(),
            duration_ms.to_string(),
        );
        params.insert("has_reference_video".into(), "true".into());
    }

    super::task_ops::apply_nopeak_quote_mode(&mut params, nopeak_accelerated);
    let base = client::base_url();
    let endpoint = format!("{}/vidu/v1/tasks/credits", base.trim_end_matches('/'));
    let endpoint = if videos.is_empty() {
        endpoint
    } else {
        let mut url = reqwest::Url::parse(&endpoint).unwrap_or_else(|_| {
            client::fail("client_error", "Invalid Vidu base URL", None, None, None)
        });
        url.query_pairs_mut()
            .extend_pairs(videos.iter().map(|uri| ("reference_video_uris", uri)));
        url.into()
    };
    let data = client::request_json("GET", &endpoint, None, None, Some(&params));
    output_credits_result(&data);
}

pub fn query_tts_credits(
    text: &str,
    voice_id: &str,
    speed: f64,
    pitch: i32,
    volume: i32,
    schedule_mode: Option<&str>,
    nopeak_accelerated: Option<bool>,
) {
    let schedule_mode = resolve_schedule_mode(schedule_mode, None);

    let mut params = std::collections::HashMap::new();
    params.insert("type".to_string(), "tts".to_string());
    params.insert("settings.voice_id".to_string(), voice_id.to_string());
    params.insert("settings.speed".to_string(), speed.to_string());
    params.insert("settings.pitch".to_string(), pitch.to_string());
    params.insert("settings.volume".to_string(), volume.to_string());
    params.insert(
        "settings.schedule_mode".to_string(),
        schedule_mode.to_string(),
    );
    params.insert("text".to_string(), text.to_string());

    super::task_ops::apply_nopeak_quote_mode(&mut params, nopeak_accelerated);
    let base = client::base_url();
    let data = client::request_json(
        "GET",
        &format!("{}/vidu/v1/tasks/credits", base),
        None,
        None,
        Some(&params),
    );
    output_credits_result(&data);
}

pub fn query_lip_sync_credits(
    duration: i64,
    voice_id: &str,
    speed: f64,
    volume: f64,
    codec: &str,
    schedule_mode: Option<&str>,
    nopeak_accelerated: Option<bool>,
) {
    let schedule_mode = resolve_schedule_mode(schedule_mode, None);

    let mut params = std::collections::HashMap::new();
    params.insert("type".to_string(), "lip_sync".to_string());
    params.insert("settings.duration".to_string(), duration.to_string());
    params.insert("settings.voice_id".to_string(), voice_id.to_string());
    params.insert("settings.speed".to_string(), speed.to_string());
    params.insert("settings.codec".to_string(), codec.to_string());
    params.insert(
        "settings.schedule_mode".to_string(),
        schedule_mode.to_string(),
    );
    if volume != 0.0 {
        params.insert("settings.volume".to_string(), volume.to_string());
    }

    super::task_ops::apply_nopeak_quote_mode(&mut params, nopeak_accelerated);
    let base = client::base_url();
    let data = client::request_json(
        "GET",
        &format!("{}/vidu/v1/tasks/credits", base),
        None,
        None,
        Some(&params),
    );
    output_credits_result(&data);
}

pub(super) fn output_credits_result(data: &serde_json::Value) {
    let mut result = json!({
        "cost_credits": data.get("cost_credits").and_then(|v| v.as_i64()).unwrap_or(0),
        "can_submit": data.get("can_submit").and_then(|v| v.as_bool()).unwrap_or(false),
        "current_credits": data.get("current_credits").and_then(|v| v.as_i64()).unwrap_or(0),
        "original_cost_credits": data.get("original_cost_credits").and_then(|v| v.as_i64()).unwrap_or(0),
    });

    if let Some(claw) = data.get("claw_pass_quota") {
        result["claw_pass_quota"] = crate::commands::quota::format_claw_pass_json(claw);
    }
    if let Some(quote) = data.get("claw_pass_quote") {
        result["claw_pass_quote"] = quote.clone();
    }

    client::ok(result);
}

fn ext_from_bytes(bytes: &[u8]) -> &'static str {
    if bytes.len() < 4 {
        return "mp4";
    }
    // JPEG
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return "jpg";
    }
    // PNG
    if bytes.starts_with(&[0x89, 0x50, 0x4E, 0x47]) {
        return "png";
    }
    // GIF
    if bytes.starts_with(b"GIF8") {
        return "gif";
    }
    // RIFF-based: WebP or WAV
    if bytes.starts_with(b"RIFF") && bytes.len() >= 12 {
        if &bytes[8..12] == b"WEBP" {
            return "webp";
        }
        if &bytes[8..12] == b"WAVE" {
            return "wav";
        }
    }
    // MP3 (ID3 tag or sync bytes)
    if bytes.starts_with(b"ID3") || bytes[0] == 0xFF && (bytes[1] & 0xE0 == 0xE0) {
        return "mp3";
    }
    // AAC (ADTS)
    if bytes[0] == 0xFF && bytes[1] == 0xF1 {
        return "aac";
    }
    // MP4 / MOV (ftyp box at offset 4)
    if bytes.len() >= 8 && &bytes[4..8] == b"ftyp" {
        return "mp4";
    }
    "mp4"
}

#[cfg(test)]
mod tests {
    #[test]
    fn task_result_default_preserves_existing_summary() {
        let data = json!({
            "state": "success", "type": "text2video",
            "input": {"model_name": "Vidu Q4", "prompts": []},
            "settings": {"duration": 5},
            "creations": [{"id": 123, "uri": "https://example.com/video.mp4"}]
        });
        assert_eq!(
            task_result("task_1", &data, None, false),
            json!({
                "task_id": "task_1", "state": "success", "type": "text2video", "model": "Vidu Q4"
            })
        );
    }

    #[test]
    fn task_result_details_preserves_fields_and_backend_creation_ids() {
        let data = json!({
            "state": "success", "input": {"prompts": []}, "settings": {"duration": 5},
            "creations": [
                {"id": 123, "uri": "media", "extra": {"width": 1920}},
                {"creation_id": "creation_2", "id": "legacy", "nomark_uri": "clean"},
                {"id": "creation_3"},
                {"uri": "no-id"}
            ]
        });
        let result = task_result("task_1", &data, None, true);
        assert_eq!(result["input"], data["input"]);
        assert_eq!(result["settings"], data["settings"]);
        assert_eq!(
            result["creations"][0],
            json!({"id": 123, "creation_id": 123, "uri": "media", "extra": {"width": 1920}})
        );
        assert_eq!(result["creations"][1]["creation_id"], "creation_2");
        assert_eq!(result["creations"][2]["creation_id"], "creation_3");
        assert!(result["creations"][3].get("creation_id").is_none());
    }

    #[test]
    fn task_result_no_creations_does_not_invent_ids() {
        for data in [
            json!({}),
            json!({"creations": null}),
            json!({"creations": []}),
        ] {
            assert_eq!(
                task_result("task_1", &data, None, true)["creations"],
                json!([])
            );
        }
    }

    #[test]
    fn task_result_pending_skips_download_and_preserves_failure_details() {
        let pending = task_result(
            "task_1",
            &json!({"state": "queueing"}),
            Some("unused"),
            false,
        );
        assert_eq!(pending["download_skipped"], "task not ready");
        let failed = task_result(
            "task_1",
            &json!({"state": "failed", "err_code": "denied", "err_msg": "rejected"}),
            None,
            false,
        );
        assert_eq!(failed["err_code"], "denied");
        assert_eq!(failed["err_msg"], "rejected");
    }

    #[test]
    fn single_subtitle_artifact_can_target_file() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("nested/subtitle.json");
        let target = resolve_download_output_target(file.to_str().unwrap(), 1);
        assert_eq!(target.path_for_name("task_1_subtitle.json"), file);
        assert!(dir.path().join("nested").is_dir());
    }

    #[test]
    fn existing_directory_with_extension_keeps_artifact_filenames() {
        let dir = tempfile::tempdir().unwrap();
        let output = dir.path().join("results.v1");
        std::fs::create_dir(&output).unwrap();
        let target = resolve_download_output_target(output.to_str().unwrap(), 2);
        assert_eq!(
            target.path_for("task_1", 0, "mp4"),
            output.join("task_1_0.mp4")
        );
        assert_eq!(
            target.path_for_name("task_1_subtitle.json"),
            output.join("task_1_subtitle.json")
        );
    }
    use super::*;

    #[test]
    fn generation_normalization_matches_submit_quote_and_rerun_defaults() {
        let mut q4 = json!({"model_version":"3.4", "transition":"legacy", "sample_count":0});
        normalize_generation_settings("character2video", &mut q4);
        assert_eq!(q4["transition"], "legacy");
        assert_eq!(q4["sample_count"], 1);
        let mut q1 = json!({"model_version":"3.0", "transition":""});
        normalize_generation_settings("img2video", &mut q1);
        assert_eq!(q1["transition"], "stable");
        let mut q1_headtail = json!({"model_version":"3.0", "transition":"unspecified"});
        normalize_generation_settings("headtailimg2video", &mut q1_headtail);
        assert!(q1_headtail.get("transition").is_none());
        let mut q1_text = json!({"model_version":"3.0"});
        normalize_generation_settings("text2video", &mut q1_text);
        assert_eq!(q1_text["style"], "general");
        for model in [
            validators::DRAMA_MODEL_VERSION,
            validators::WAN_MODEL_VERSION,
        ] {
            let mut settings =
                json!({"model_version":model,"duration":0,"resolution":"","aspect_ratio":""});
            normalize_generation_settings("text2video", &mut settings);
            assert_eq!(settings["duration"], 5);
            assert_eq!(settings["resolution"], "720p");
            assert_eq!(settings["aspect_ratio"], "16:9");
        }
        let mut image = json!({"model_version":"3.2_image_2", "duration":5});
        normalize_generation_settings("text2image", &mut image);
        assert_eq!(image["duration"], 0);
    }

    #[test]
    fn q4_submit_and_quote_preserve_transition_for_backend_policy() {
        let body = build_submit_body(
            "character2video",
            vec![],
            5,
            "3.4",
            Some("16:9"),
            Some("pro"),
            "720p",
            0,
            "h264",
            "auto",
            Some("normal"),
            None,
            &ImageOutputOptions::default(),
        );
        assert_eq!(body["settings"]["transition"], "pro");
        assert_eq!(body["settings"]["sample_count"], 1);
        let params = build_credit_query_params(&body);
        assert_eq!(params["settings.transition"], "pro");
        assert_eq!(params["settings.sample_count"], "1");
        // Quotes validate settings alone; reference media are unnecessary.
        assert_eq!(
            validators::validate_generation_settings("character2video", &body["settings"]),
            ""
        );
        let mut invalid = body["settings"].clone();
        invalid["sample_count"] = json!(-1);
        assert!(!validators::validate_generation_settings("character2video", &invalid).is_empty());
    }

    #[test]
    fn generation_preflight_checks_real_prompt_and_material_values() {
        let images = vec!["not-uploaded-yet.png".into()];
        for (prompt, valid) in [(" ".into(), false), ("中".repeat(20_001), true)] {
            let prompts =
                generation_preflight_prompts(Some(&prompt), &images, &[], &[], &[]).unwrap();
            assert_eq!(prompts[0]["content"], prompt);
            let body = build_submit_body(
                "character2video",
                prompts,
                5,
                "3.4",
                Some("16:9"),
                None,
                "720p",
                1,
                "h264",
                "auto",
                Some("normal"),
                None,
                &ImageOutputOptions::default(),
            );
            assert_eq!(validators::validate_task_body(&body).is_empty(), valid);
        }
        let prompts =
            generation_preflight_prompts(Some("scene"), &images, &["hero:0:1".into()], &[], &[])
                .unwrap();
        let body = build_submit_body(
            "character2video",
            prompts,
            5,
            "3.4",
            Some("16:9"),
            None,
            "720p",
            1,
            "h264",
            "auto",
            Some("normal"),
            None,
            &ImageOutputOptions::default(),
        );
        assert!(!validators::validate_task_body(&body).is_empty());
        assert!(
            generation_preflight_prompts(Some("scene"), &[], &["broken".into()], &[], &[]).is_err()
        );
    }

    #[test]
    fn pro_accepts_low_frame_rate_reference_without_geometry_rules() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/hevc_640x360_rotated.mp4"
        )
        .to_string();
        // The fixture is 640x360 at 1 FPS; the legacy Pro route has no FPS constraint.
        assert_eq!(
            inspect_reference_videos("character2video", "3.1_pro", std::slice::from_ref(&path))
                .len(),
            1
        );
    }

    #[test]
    fn prepared_reference_image_rules_are_model_specific() {
        let mut image = crate::commands::upload::PreparedImage {
            bytes: vec![0; 512],
            width: 240,
            height: 240,
            mime: "image/bmp".into(),
        };
        assert!(validate_prepared_generation_image(&image, validators::WAN_MODEL_VERSION).is_ok());
        assert!(
            validate_prepared_generation_image(&image, validators::DRAMA_MODEL_VERSION).is_err()
        );
        image.mime = "image/png".into();
        image.width = 239;
        assert!(validate_prepared_generation_image(&image, validators::WAN_MODEL_VERSION).is_err());
        assert!(
            validate_prepared_generation_image(&image, validators::DRAMA_MODEL_VERSION).is_err()
        );
        assert!(validate_prepared_generation_image(&image, "3.4").is_ok());
    }

    #[test]
    fn video_probe_metadata_accepts_backend_geometry_and_fractional_duration() {
        let metadata = local_video_metadata_from_probe(&json!({
            "streams":[{"codec_type":"video","width":320,"height":180,"duration":"3.6"}],
            "format":{"duration":"4.0"}
        }))
        .unwrap();
        assert_eq!(metadata.dimensions, Some((320, 180)));
        assert_eq!(metadata.duration, Some(3.6));
        assert!(local_video_metadata_from_probe(&json!({"streams":[]})).is_none());
        assert!(local_video_metadata_from_probe(&json!({
            "streams":[{"codec_type":"audio"}], "format":{"duration":"4.1"}
        }))
        .is_none());
        let metadata = local_video_metadata_from_probe(&json!({
            "streams":[{"codec_type":"video","width":320,"height":180}],"format":{"duration":"4.1"}
        }))
        .unwrap();
        assert_eq!(metadata.duration, Some(4.1));
        let native = LocalVideoMetadata {
            dimensions: Some((640, 360)),
            duration: None,
        };
        let merged = supplement_local_video_metadata(native, metadata);
        assert_eq!(merged.dimensions, Some((640, 360)));
        assert_eq!(merged.duration, Some(4.1));
    }

    #[test]
    #[cfg(unix)]
    fn non_mp4_container_uses_existing_probe_without_a_model_format_rejection() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("reference.webm");
        std::fs::write(&path, b"container parsed by the isolated probe").unwrap();
        let probe = dir.path().join("probe");
        std::fs::write(&probe, "#!/bin/sh\nprintf '%s' '{\"streams\":[{\"codec_type\":\"video\",\"width\":320,\"height\":180}],\"format\":{\"duration\":\"4.1\"}}'\n").unwrap();
        std::fs::set_permissions(&probe, std::fs::Permissions::from_mode(0o700)).unwrap();
        let metadata =
            read_local_video_metadata_with_probe(path.to_str().unwrap(), probe.to_str().unwrap())
                .unwrap();
        assert_eq!(metadata.dimensions, Some((320, 180)));
        assert_eq!(metadata.duration, Some(4.1));
        let partial = LocalVideoMetadata {
            dimensions: Some((640, 360)),
            duration: None,
        };
        let metadata = probe_missing_video_metadata(
            path.to_str().unwrap(),
            probe.to_str().unwrap(),
            Ok(partial),
        )
        .unwrap();
        assert_eq!(metadata.dimensions, Some((640, 360)));
        assert_eq!(metadata.duration, Some(4.1));
    }

    #[test]
    fn local_video_metadata_reader_distinguishes_open_and_parse_errors() {
        let temp_dir = tempfile::tempdir().unwrap();
        let missing = temp_dir.path().join("missing.mp4");
        let open_error = read_local_video_metadata(missing.to_str().unwrap()).unwrap_err();
        let open_message = format_local_video_metadata_error(missing.to_str().unwrap(), open_error);
        assert!(open_message.contains("Cannot open reference video"));
        assert!(open_message.contains(missing.to_str().unwrap()));
        assert!(open_message.contains("permissions"));

        let damaged = temp_dir.path().join("damaged.mp4");
        std::fs::write(&damaged, b"not a valid MP4").unwrap();
        let parse_error = read_local_video_metadata(damaged.to_str().unwrap()).unwrap_err();
        let parse_message =
            format_local_video_metadata_error(damaged.to_str().unwrap(), parse_error);
        assert!(parse_message.contains("Cannot inspect video metadata"));
        assert!(parse_message.contains(damaged.to_str().unwrap()));
        assert!(parse_message.contains("Install ffprobe or re-export as MP4/MOV"));
    }

    #[test]
    fn local_video_metadata_reader_rejects_audio_only_tracks_and_keeps_fields_independent() {
        let mut audio_only = mp4parse::MediaContext::default();
        audio_only
            .tracks
            .push(mp4parse::Track {
                track_type: mp4parse::TrackType::Audio,
                ..Default::default()
            })
            .unwrap();
        assert!(matches!(
            local_video_metadata_from_context(&audio_only),
            Err(LocalVideoMetadataReadError::NoVideoTrack)
        ));

        let mut context = mp4parse::MediaContext::default();
        let video_track = mp4parse::Track {
            track_type: mp4parse::TrackType::Video,
            duration: Some(mp4parse::TrackScaledTime(4, 1)),
            timescale: Some(mp4parse::TrackTimeScale(1, 1)),
            ..Default::default()
        };
        context.tracks.push(video_track).unwrap();
        let metadata = local_video_metadata_from_context(&context).unwrap();
        assert_eq!(metadata.dimensions, None);
        assert_eq!(metadata.duration, Some(4.0));
        assert!(format_local_video_dimensions_error("audio-only.mp4")
            .contains("has no readable dimensions"));
    }

    #[test]
    fn read_mp4_dimensions_uses_tkhd_for_hevc_and_keeps_coded_size_for_rotated_track() {
        let temp_dir = tempfile::tempdir().unwrap();
        let path = temp_dir.path().join("hevc-rotated.mp4");
        std::fs::write(
            &path,
            include_bytes!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/tests/fixtures/hevc_640x360_rotated.mp4"
            )),
        )
        .unwrap();

        assert_eq!(
            read_mp4_dimensions(path.to_str().unwrap()),
            Some((640, 360))
        );
        let file = std::fs::File::open(&path).unwrap();
        let mut reader = std::io::BufReader::new(file);
        let context = mp4parse::read_mp4(&mut reader).unwrap();
        let mut track = context.tracks.into_iter().next().unwrap();
        assert_eq!(track.track_type, mp4parse::TrackType::Video);
        assert!(matches!(
            track
                .stsd
                .as_ref()
                .and_then(|stsd| stsd.descriptions.first()),
            Some(mp4parse::SampleEntry::Unknown)
        ));
        let header = track.tkhd.as_ref().unwrap();
        assert_eq!(
            (
                header.matrix.a,
                header.matrix.b,
                header.matrix.c,
                header.matrix.d
            ),
            (0, -65536, 65536, 0)
        );
        assert_eq!(video_track_dimensions(&track), Some((640, 360)));

        track.track_type = mp4parse::TrackType::Audio;
        assert_eq!(video_track_dimensions(&track), None);
        track.track_type = mp4parse::TrackType::Video;
        let header = track.tkhd.as_mut().unwrap();
        header.width = 0;
        header.height = 0;
        assert_eq!(video_track_dimensions(&track), None);
    }

    #[test]
    fn wan_defaults_and_local_media_duration_limits_match_submit_and_cost() {
        let submit = normalize_task_settings(
            "text2video",
            validators::WAN_MODEL_VERSION,
            None,
            None,
            None,
            None,
        )
        .unwrap();
        let cost = normalize_task_settings(
            "text2video",
            validators::WAN_MODEL_VERSION,
            None,
            None,
            None,
            Some("1080p"),
        )
        .unwrap();
        assert_eq!(submit, cost);
        assert_eq!(submit.duration, 5);
        assert_eq!(submit.resolution, "720p");
        assert_eq!(submit.aspect_ratio.as_deref(), Some("16:9"));
        assert!(validate_local_reference_video_durations(
            validators::WAN_MODEL_VERSION,
            &[1.0, 14.0]
        )
        .is_ok());
        for durations in [&[0.49][..], &[15.5][..], &[8.0, 8.0][..]] {
            assert!(validate_local_reference_video_durations(
                validators::WAN_MODEL_VERSION,
                durations
            )
            .is_err());
        }
        for (duration, total) in [(15.5, 16.0), (8.0, 16.0)] {
            assert!(validate_reference_audio_duration(
                validators::WAN_MODEL_VERSION,
                duration,
                total,
                false
            )
            .is_err());
        }
        assert!(
            validate_reference_audio_duration(validators::WAN_MODEL_VERSION, 1.0, 15.0, false)
                .is_ok()
        );
        assert!(validate_wan_video_output_duration(15, &[Some(15.0)]).is_ok());
        assert!(validate_wan_video_output_duration(2, &[Some(15.0)]).is_ok());
        assert!(validate_wan_video_output_duration(2, &[Some(2.0)]).is_ok());
        assert!(validate_wan_video_output_duration(28, &[Some(2.0)]).is_ok());
        assert!(validate_wan_video_output_duration(29, &[Some(2.0)]).is_err());
        assert!(validate_wan_video_output_duration(16, &[Some(15.0), None]).is_err());
        assert!(validate_wan_video_output_duration(30, &[None]).is_ok());
    }

    #[test]
    fn drama_submit_and_cost_build_the_same_default_settings() {
        let submit = normalize_task_settings(
            "text2video",
            validators::DRAMA_MODEL_VERSION,
            None,
            None,
            None,
            None,
        )
        .unwrap();
        let cost = normalize_task_settings(
            "text2video",
            validators::DRAMA_MODEL_VERSION,
            None,
            None,
            None,
            Some("1080p"),
        )
        .unwrap();
        assert_eq!(submit, cost);
        assert_eq!(submit.duration, 5);
        assert_eq!(submit.resolution, "720p");
        assert_eq!(submit.aspect_ratio.as_deref(), Some("16:9"));
        assert_eq!(
            validators::preferred_schedule_mode(Some(validators::DRAMA_MODEL_VERSION), None),
            Ok(Some("normal".into()))
        );

        let body = build_submit_body(
            "text2video",
            vec![json!({"type": "text", "content": "story"})],
            submit.duration,
            validators::DRAMA_MODEL_VERSION,
            submit.aspect_ratio.as_deref(),
            None,
            &submit.resolution,
            1,
            "h264",
            "auto",
            Some("normal"),
            None,
            &ImageOutputOptions::default(),
        );
        assert_eq!(body["settings"]["duration"], 5);
        assert_eq!(body["settings"]["resolution"], "720p");
        assert_eq!(body["settings"]["aspect_ratio"], "16:9");

        let params = build_credit_query_params(&body);
        assert_eq!(params["settings.duration"], "5");
        assert_eq!(params["settings.resolution"], "720p");
        assert_eq!(params["settings.aspect_ratio"], "16:9");
    }

    #[test]
    fn drama_audio_only_body_is_rejected_without_visual_reference() {
        let prompts = vec![
            json!({"type": "text", "content": "spoken scene"}),
            json!({
                "type": "audio",
                "content": "ssupload:?id=voice",
                "name": "voice.wav"
            }),
        ];
        let body = build_submit_body(
            "character2video",
            prompts,
            5,
            validators::DRAMA_MODEL_VERSION,
            Some("16:9"),
            None,
            "720p",
            1,
            "h265",
            "auto",
            Some("normal"),
            None,
            &ImageOutputOptions::default(),
        );

        assert_eq!(body["input"]["prompts"].as_array().unwrap().len(), 2);
        assert_eq!(body["input"]["prompts"][1]["type"], "audio");
        assert_eq!(body["input"]["prompts"][1]["content"], "ssupload:?id=voice");
        assert!(!validators::validate_task_body(&body).is_empty());
    }

    #[test]
    fn reference_audio_limits_use_per_file_backend_rounding() {
        for has_video in [false, true] {
            assert!(validate_reference_audio_duration(
                validators::DRAMA_MODEL_VERSION,
                3.5,
                4.0,
                has_video
            )
            .is_ok());
            assert!(validate_reference_audio_duration(
                validators::DRAMA_MODEL_VERSION,
                3.49,
                3.0,
                has_video
            )
            .is_err());
            assert!(validate_reference_audio_duration(
                validators::DRAMA_MODEL_VERSION,
                30.49,
                30.0,
                has_video
            )
            .is_ok());
            assert!(validate_reference_audio_duration(
                validators::DRAMA_MODEL_VERSION,
                30.5,
                31.0,
                has_video
            )
            .is_err());
            assert!(validate_reference_audio_duration(
                validators::DRAMA_MODEL_VERSION,
                15.2,
                30.0,
                has_video
            )
            .is_ok());
            assert!(validate_reference_audio_duration(
                validators::DRAMA_MODEL_VERSION,
                15.5,
                31.0,
                has_video
            )
            .is_err());
        }
        assert!(validate_reference_audio_duration("3.4", 0.5, 1.0, false).is_ok());
        assert!(validate_reference_audio_duration("3.4", 0.49, 0.0, false).is_err());
        assert!(validate_reference_audio_duration("3.4", 16.49, 48.0, false).is_ok());
        assert!(validate_reference_audio_duration("3.4", 16.5, 17.0, false).is_err());
        assert!(validate_reference_audio_duration(
            validators::SEEDANCE_2_0_MODEL_VERSION,
            60.0,
            180.0,
            false
        )
        .is_err());
        // Sub-second Wan audio must not inherit the video's one-second minimum.
        for duration in [0.1, 0.49, 0.5, 0.99] {
            assert!(validate_reference_audio_duration(
                validators::WAN_MODEL_VERSION,
                duration,
                duration.round(),
                false
            )
            .is_ok());
        }
        assert!(validate_reference_audio_duration(
            validators::WAN_MODEL_VERSION,
            15.49,
            15.0,
            false
        )
        .is_ok());
        assert!(validate_reference_audio_duration(
            validators::WAN_MODEL_VERSION,
            15.5,
            16.0,
            false
        )
        .is_err());
    }

    #[test]
    fn legacy_resolution_and_duration_rules_remain_unchanged() {
        assert!(
            normalize_task_settings("text2video", "3.2", None, None, None, None)
                .unwrap_err()
                .contains("duration is required")
        );
        assert!(
            normalize_task_settings("text2video", "3.2", Some(5), None, None, None)
                .unwrap_err()
                .contains("resolution is required")
        );

        let cost = normalize_task_settings("text2video", "3.2", Some(5), None, None, Some("1080p"))
            .unwrap();
        assert_eq!(cost.duration, 5);
        assert_eq!(cost.resolution, "1080p");
        assert_eq!(cost.aspect_ratio, None);
    }

    #[test]
    fn happywan_checks_millisecond_reference_duration_boundaries() {
        let model = validators::HAPPYWAN_MODEL_VERSION;
        assert!(validate_local_reference_video_durations(model, &[2.001, 42.999]).is_ok());
        assert!(validate_local_reference_video_durations(model, &[2.001, 43.0]).is_err());
        assert!(validate_local_reference_video_durations(model, &[1.999]).is_err());
        assert!(validate_reference_audio_duration(model, 2.0, 45.0, true).is_ok());
        assert!(validate_reference_audio_duration(model, 1.999, 42.0, false).is_err());
        assert!(validate_reference_audio_duration(model, 2.0, 45.001, false).is_err());
    }

    #[test]
    fn reference_video_duration_rules_match_rounded_backend_metadata() {
        assert!(validate_local_reference_video_durations(
            validators::DRAMA_MODEL_VERSION,
            &[3.5, 26.49]
        )
        .is_ok());
        assert!(
            validate_local_reference_video_durations(validators::DRAMA_MODEL_VERSION, &[3.49])
                .is_err()
        );
        assert!(validate_local_reference_video_durations(
            validators::DRAMA_MODEL_VERSION,
            &[15.2, 15.2]
        )
        .is_ok());
        assert!(validate_local_reference_video_durations(
            validators::DRAMA_MODEL_VERSION,
            &[15.5, 15.0]
        )
        .is_err());
        assert!(validate_local_reference_video_durations(
            validators::WAN_MODEL_VERSION,
            &[0.5, 14.49]
        )
        .is_ok());
        assert!(
            validate_local_reference_video_durations(validators::WAN_MODEL_VERSION, &[0.49])
                .is_err()
        );
        assert!(validate_local_reference_video_durations(
            validators::WAN_MODEL_VERSION,
            &[7.5, 7.5]
        )
        .is_err());
        assert!(validate_local_reference_video_durations("3.1_pro", &[30.0, 30.0]).is_ok());
        assert!(validate_local_reference_video_durations(
            validators::SEEDANCE_2_0_MODEL_VERSION,
            &[2.0, 13.0]
        )
        .is_ok());
        assert!(validate_local_reference_video_durations(
            validators::SEEDANCE_2_0_MODEL_VERSION,
            &[1.49]
        )
        .is_err());
        assert!(validate_local_reference_video_durations(
            validators::SEEDANCE_2_0_MODEL_VERSION,
            &[8.0, 8.0]
        )
        .is_err());
        assert!(validate_wan_video_output_duration(15, &[Some(15.49)]).is_ok());
        assert!(validate_wan_video_output_duration(15, &[Some(15.5)]).is_err());
    }

    #[test]
    fn ext_from_bytes_jpeg() {
        assert_eq!(ext_from_bytes(&[0xFF, 0xD8, 0xFF, 0xE0]), "jpg");
    }

    #[test]
    fn ext_from_bytes_png() {
        assert_eq!(ext_from_bytes(&[0x89, 0x50, 0x4E, 0x47]), "png");
    }

    #[test]
    fn ext_from_bytes_gif() {
        assert_eq!(ext_from_bytes(b"GIF89a"), "gif");
    }

    #[test]
    fn ext_from_bytes_webp() {
        assert_eq!(ext_from_bytes(b"RIFF\x00\x00\x00\x00WEBP"), "webp");
    }

    #[test]
    fn ext_from_bytes_wav() {
        assert_eq!(ext_from_bytes(b"RIFF\x00\x00\x00\x00WAVE"), "wav");
    }

    #[test]
    fn ext_from_bytes_mp3_id3() {
        assert_eq!(ext_from_bytes(b"ID3\x04"), "mp3");
    }

    #[test]
    fn ext_from_bytes_mp3_sync() {
        assert_eq!(ext_from_bytes(&[0xFF, 0xFB, 0x90, 0x00]), "mp3");
    }

    #[test]
    fn ext_from_bytes_aac_adts() {
        // Note: 0xFF 0xF1 matches MP3 sync check first (0xF1 & 0xE0 == 0xE0)
        // AAC ADTS detection is shadowed by MP3 detection for these bytes
        assert_eq!(ext_from_bytes(&[0xFF, 0xF1, 0x00, 0x00]), "mp3");
    }

    #[test]
    fn ext_from_bytes_mp4_ftyp() {
        assert_eq!(ext_from_bytes(b"\x00\x00\x00\x1cftypisom"), "mp4");
    }

    #[test]
    fn ext_from_bytes_short_input() {
        assert_eq!(ext_from_bytes(&[0x00, 0x01]), "mp4");
    }

    #[test]
    fn ext_from_bytes_unknown() {
        assert_eq!(
            ext_from_bytes(&[0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00]),
            "mp4"
        );
    }

    #[test]
    fn download_url_prefers_nomark_uri() {
        let creation = json!({
            "nomark_uri": "https://example.com/no-watermark.mp4",
            "download_uri": "https://example.com/watermarked-download.mp4",
            "uri": "https://example.com/watermarked.mp4",
        });

        assert_eq!(
            download_url_for_creation(&creation),
            Some("https://example.com/no-watermark.mp4")
        );
    }

    #[test]
    fn download_url_falls_back_when_nomark_uri_empty() {
        let creation = json!({
            "nomark_uri": "",
            "download_uri": "https://example.com/watermarked-download.mp4",
            "uri": "https://example.com/watermarked.mp4",
        });

        assert_eq!(
            download_url_for_creation(&creation),
            Some("https://example.com/watermarked-download.mp4")
        );
    }

    #[test]
    fn download_url_ignores_subtitle_uri_for_primary_media() {
        let creation = json!({
            "subtitle_uri": "https://example.com/subtitle.json",
            "uri": "https://example.com/watermarked.mp4",
        });

        assert_eq!(
            download_url_for_creation(&creation),
            Some("https://example.com/watermarked.mp4")
        );
    }

    #[test]
    fn subtitle_url_returns_subtitle_uri() {
        let creation = json!({
            "subtitle_uri": "https://example.com/subtitle.json",
        });

        assert_eq!(
            subtitle_url_for_creation(&creation),
            Some("https://example.com/subtitle.json")
        );
    }

    #[test]
    fn subtitle_url_ignores_empty_subtitle_uri() {
        let creation = json!({
            "subtitle_uri": "",
        });

        assert_eq!(subtitle_url_for_creation(&creation), None);
    }

    #[test]
    fn subtitle_download_filename_uses_json_extension() {
        assert_eq!(
            subtitle_download_filename("task_123"),
            "task_123_subtitle.json".to_string()
        );
    }

    #[test]
    fn preprocess_subtitle_json_keeps_only_public_fields() {
        let input = r#"[
            {
                "text": "Vidu是生数科技推出的旗舰AI视频生成模型，",
                "pronounce_text": "Vidu是生数科技推出的旗舰AI视频生成模型，",
                "time_begin": 0,
                "time_end": 3777.732426303855,
                "text_begin": 0,
                "text_end": 23
            }
        ]"#;

        let output = preprocess_subtitle_json(input.as_bytes());
        let value: Value = serde_json::from_slice(&output).expect("valid json");
        assert_eq!(
            value,
            json!([
                {
                    "text": "Vidu是生数科技推出的旗舰AI视频生成模型，",
                    "time_begin": 0,
                    "time_end": 3777.732426303855
                }
            ])
        );
    }

    #[test]
    fn normalize_tts_text_arg_converts_escaped_newline() {
        assert_eq!(
            normalize_tts_text_arg("第一行\\n第二行"),
            "第一行\n第二行".to_string()
        );
    }

    #[test]
    fn normalize_tts_text_arg_keeps_real_newline() {
        assert_eq!(
            normalize_tts_text_arg("第一行\n第二行"),
            "第一行\n第二行".to_string()
        );
    }

    #[test]
    fn calculate_text_duration_english() {
        assert_eq!(calculate_text_duration("hello"), 1);
        assert_eq!(calculate_text_duration("hello world test"), 2);
    }

    #[test]
    fn calculate_text_duration_chinese() {
        // (6 + 4) / 5 = 2, (2 + 4) / 5 = 1
        assert_eq!(calculate_text_duration("你好世界测试"), 2);
        assert_eq!(calculate_text_duration("你好"), 1);
    }

    #[test]
    fn calculate_text_duration_empty() {
        // (0 + 9) / 10 = 0
        assert_eq!(calculate_text_duration(""), 0);
    }

    #[test]
    fn round_media_duration_matches_upload_metadata() {
        assert_eq!(round_media_duration(4.1), 4);
        assert_eq!(round_media_duration(4.5), 5);
        assert_eq!(round_media_duration(4.6), 5);
    }

    // --- resolve_prompt_inputs ---

    fn write_tmp(name: &str, contents: &[u8]) -> std::path::PathBuf {
        let dir = tempfile::tempdir().unwrap().keep();
        let path = dir.join(name);
        std::fs::write(&path, contents).unwrap();
        path
    }

    #[test]
    fn resolve_prompt_inputs_uses_prompt_when_only_prompt_given() {
        let out = resolve_prompt_inputs(Some("inline text"), None);
        assert_eq!(out.as_deref(), Some("inline text"));
    }

    #[test]
    fn resolve_prompt_inputs_reads_file_when_only_path_given() {
        let path = write_tmp("only_path.txt", b"from file\n");
        let out = resolve_prompt_inputs(None, Some(path.to_str().unwrap()));
        assert_eq!(out.as_deref(), Some("from file"));
    }

    #[test]
    fn resolve_prompt_inputs_prompt_wins_over_path() {
        // Even an unreadable path must be ignored when --prompt is provided,
        // proving the precedence is short-circuit and the file is never read.
        let out =
            resolve_prompt_inputs(Some("inline wins"), Some("/definitely/does/not/exist.txt"));
        assert_eq!(out.as_deref(), Some("inline wins"));
    }

    #[test]
    fn resolve_prompt_inputs_returns_none_when_neither_given() {
        assert!(resolve_prompt_inputs(None, None).is_none());
    }
}
