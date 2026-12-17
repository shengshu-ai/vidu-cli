//! Prepare ordered subject components through the platform asset upload service.
//! Existing asset IDs are reused directly. New material uploads are promoted to
//! assets by the subject service when it saves the components; upload IDs never
//! become asset IDs on the client.
use super::upload;
use crate::client;
use clap::Args;
use serde_json::{json, Value};
use std::io::Read;

const MAX_VIDEO_BYTES: u64 = 50 * 1024 * 1024;

#[derive(Args)]
pub struct MediaArgs {
    /// Ordered images (1-3 for regular elements, 1-20 for products).
    /// The first image is the main image. Updates replace all media.
    #[arg(long = "image", action = clap::ArgAction::Append, conflicts_with = "asset_ids")]
    pub images: Vec<String>,
    /// Existing image asset IDs (1-3 for regular elements, 1-20 for products).
    /// Updates replace all media on a second-generation element.
    #[arg(long = "asset-id", visible_alias = "asset_id", action = clap::ArgAction::Append, conflicts_with = "images")]
    pub asset_ids: Vec<String>,
    /// Product video (MP4, MOV, WebM), HTTP(S) URL or material upload URI. Repeat for multiple videos.
    /// Supply --image or --asset-id for the main image. Updates replace all media.
    #[arg(long = "video", value_name = "VIDEO")]
    pub videos: Vec<String>,
}

impl MediaArgs {
    fn image_count(&self) -> usize {
        self.images.len() + self.asset_ids.len()
    }

    pub fn has_files(&self) -> bool {
        self.image_count() > 0 || !self.videos.is_empty()
    }

    /// Validate before side effects. Ownership and asset readability are checked
    /// by the service; the CLI does not assign an owner or guess asset metadata.
    pub fn validate(&self) -> Result<(), String> {
        // Enforcing the 3-image limit for regular elements would require a lookup for numeric --tag values.
        if !(1..=20).contains(&self.image_count()) {
            return Err(
                "Use --image or --asset-id to provide 1-3 images for regular elements or 1-20 for products".into(),
            );
        }
        for (flag, files) in [("--image", &self.images), ("--video", &self.videos)] {
            for file in files {
                if file.trim().is_empty() {
                    return Err(format!("{flag} must not be empty"));
                }
                if file.starts_with("ssupload:") && !upload::valid_material_uri(file) {
                    return Err(format!("{flag} requires a valid Tools material upload URI"));
                }
            }
        }
        for input in &self.videos {
            if !input.starts_with("ssupload:") && !is_http(input) {
                video_name(video_mime(input))?;
                let file =
                    std::fs::metadata(input).map_err(|e| format!("Cannot open video: {e}"))?;
                if !file.is_file() {
                    return Err("--video requires a regular file".into());
                }
                validate_video_size(file.len())?;
            }
        }
        if self
            .asset_ids
            .iter()
            .any(|id| id.parse::<i64>().map_or(true, |id| id <= 0))
        {
            return Err("--asset-id requires a positive platform asset ID".into());
        }
        Ok(())
    }

    /// Create and update both take the complete ordered list of media.
    pub fn prepare_components(&self) -> Value {
        let inputs = if self.asset_ids.is_empty() {
            &self.images
        } else {
            &self.asset_ids
        };
        let mut components = Vec::with_capacity(inputs.len() + self.videos.len());
        for (index, input) in inputs.iter().enumerate() {
            let role = if index == 0 { "main" } else { "auxiliary" };
            let mut component = json!({"type":role,"content_type":"image"});
            if self.asset_ids.is_empty() {
                let uri = upload_image(input);
                component["content"] = json!(uri);
                component["src_img"] = component["content"].clone();
            } else {
                component["asset_id"] = json!(input);
            }
            components.push(component);
        }
        for video in &self.videos {
            let uri = upload_video(video)
                .unwrap_or_else(|e| client::fail("client_error", &e, None, None, None));
            components.push(json!({"type":"product_video","content_type":"video","content":uri}));
        }
        Value::Array(components)
    }
}

fn is_http(input: &str) -> bool {
    input.starts_with("https://") || input.starts_with("http://")
}

fn download(input: &str, step: &str) -> Option<reqwest::blocking::Response> {
    if !is_http(input) {
        return None;
    }
    Some(
        reqwest::blocking::get(input)
            .and_then(|response| response.error_for_status())
            .unwrap_or_else(|error| {
                client::fail(
                    "network_error",
                    &client::network_error_message(error, input),
                    None,
                    None,
                    Some(step),
                )
            }),
    )
}

fn upload_image(input: &str) -> String {
    if input.starts_with("ssupload:") {
        return input.into();
    }
    if let Some(mut response) = download(input, "download_element_image") {
        let mut file = tempfile::NamedTempFile::new().unwrap_or_else(|error| {
            client::fail("client_error", &error.to_string(), None, None, None)
        });
        std::io::copy(&mut response, &mut file).unwrap_or_else(|error| {
            client::fail("client_error", &error.to_string(), None, None, None)
        });
        return upload::upload_asset_image(file.path().to_str().unwrap());
    }
    upload::upload_asset_image(input)
}

fn video_mime(path: &str) -> &'static str {
    mime_guess::from_path(path).first_raw().unwrap_or_default()
}

fn video_name(mime: &str) -> Result<&'static str, String> {
    match mime {
        "video/mp4" => Ok("video.mp4"),
        "video/quicktime" => Ok("video.mov"),
        "video/webm" => Ok("video.webm"),
        _ => Err("Unsupported --video format. Use MP4, MOV or WebM".into()),
    }
}

fn validate_video_size(bytes: u64) -> Result<(), String> {
    if bytes == 0 || bytes > MAX_VIDEO_BYTES {
        return Err("--video must be nonempty and at most 50 MiB".into());
    }
    Ok(())
}

fn upload_video(input: &str) -> Result<String, String> {
    if input.starts_with("ssupload:") {
        return Ok(input.into());
    }
    if let Some(response) = download(input, "download_element_video") {
        let mime = response
            .headers()
            .get("content-type")
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.split(';').next())
            .filter(|value| value.starts_with("video/"))
            .unwrap_or_else(|| video_mime(response.url().path()))
            .to_owned();
        return upload_video_stream(response, mime);
    }
    let file = std::fs::File::open(input).map_err(|e| format!("Cannot open video: {e}"))?;
    upload_video_stream(file, video_mime(input).into())
}

fn upload_video_stream(source: impl Read, mime: String) -> Result<String, String> {
    let name = video_name(&mime)?;
    let mut bytes = Vec::new();
    source
        .take(MAX_VIDEO_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("Cannot read video: {e}"))?;
    validate_video_size(bytes.len() as u64)?;
    Ok(upload::upload_material_asset(
        name,
        mime,
        bytes,
        "put_asset_video",
    ))
}
