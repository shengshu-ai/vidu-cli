use crate::{client, validators};
use image::GenericImageView;
use serde_json::json;
use std::collections::HashMap;
use std::fs;
use std::io::Cursor;
use std::path::Path;

const MAX_SIZE_MB: u64 = 10;
const MIN_IMAGE_BYTES: usize = 512;

pub(super) struct PreparedImage {
    pub(super) bytes: Vec<u8>,
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) mime: String,
}

fn validate_prepared_image_size(size: usize) -> Result<(), String> {
    if size < MIN_IMAGE_BYTES {
        return Err("Image upload must contain at least 512 bytes".into());
    }
    if size as u64 > MAX_SIZE_MB * 1024 * 1024 {
        return Err("Image upload must not exceed 10 MiB after compression".into());
    }
    Ok(())
}

pub(super) fn prepare_image(image_path: &str) -> Result<PreparedImage, String> {
    let err = validators::validate_image_file(image_path);
    if !err.is_empty() {
        return Err(err);
    }
    let (bytes, width, height, mime) = compress_image_if_needed(image_path);
    validate_prepared_image_size(bytes.len())?;
    Ok(PreparedImage {
        bytes,
        width,
        height,
        mime,
    })
}

fn upload_headers(reply: &serde_json::Value, mime: String) -> HashMap<String, String> {
    let mut headers: HashMap<String, String> = match reply.get("headers") {
        None | Some(serde_json::Value::Null) => HashMap::new(),
        Some(value) => serde_json::from_value(value.clone()).unwrap_or_else(|error| {
            client::fail(
                "parse_error",
                &format!("Invalid upload headers: {error}"),
                None,
                None,
                Some("create_upload"),
            )
        }),
    };
    if !headers
        .keys()
        .any(|key| key.eq_ignore_ascii_case("content-type"))
    {
        headers.insert("Content-Type".into(), mime);
    }
    headers
}

fn decode_image_content(
    bytes: &[u8],
) -> image::ImageResult<(image::DynamicImage, image::ImageFormat)> {
    let format = image::guess_format(bytes)?;
    let image = image::load_from_memory_with_format(bytes, format)?;
    Ok((image, format))
}

fn compress_image_if_needed(path: &str) -> (Vec<u8>, u32, u32, String) {
    let bytes = fs::read(path).unwrap_or_else(|error| {
        client::fail(
            "client_error",
            &format!("Cannot read file: {}", error),
            None,
            None,
            None,
        )
    });
    let file_size = bytes.len() as u64;
    // Remote images use extensionless temporary paths; the content also determines MIME.
    let (img, format) = match decode_image_content(&bytes) {
        Ok(image) => image,
        Err(e) => client::fail(
            "client_error",
            &format!("Cannot read image: {}", e),
            None,
            None,
            None,
        ),
    };
    let (width, height) = img.dimensions();

    if file_size <= MAX_SIZE_MB * 1024 * 1024 {
        return (bytes, width, height, format.to_mime_type().to_string());
    }

    // Compress with progressive quality reduction
    let rgb_img = img.to_rgb8();
    let mut quality = 95u8;
    while quality >= 10 {
        let mut buf = Cursor::new(Vec::new());
        let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, quality);
        if rgb_img.write_with_encoder(encoder).is_ok() {
            let data = buf.into_inner();
            if (data.len() as u64) <= MAX_SIZE_MB * 1024 * 1024 {
                return (data, width, height, "image/jpeg".into());
            }
        }
        quality = quality.saturating_sub(5);
    }

    // Still too large, resize to 1920x1080
    let resized = img.resize(1920, 1080, image::imageops::FilterType::Lanczos3);
    let (rw, rh) = resized.dimensions();
    let rgb_resized = resized.to_rgb8();
    let mut buf = Cursor::new(Vec::new());
    let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, 85);
    if let Err(e) = rgb_resized.write_with_encoder(encoder) {
        client::fail(
            "client_error",
            &format!("Failed to compress image: {}", e),
            None,
            None,
            None,
        );
    }
    (buf.into_inner(), rw, rh, "image/jpeg".into())
}

pub fn run(path: &str) {
    let file = Path::new(path);
    let video_extension = file
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("mp4") || ext.eq_ignore_ascii_case("mov"));
    // Image uploads have always detected their format from the file contents.
    let is_image = video_extension
        && file.is_file()
        && image::ImageReader::open(file)
            .and_then(image::ImageReader::with_guessed_format)
            .is_ok_and(|reader| reader.format().is_some());
    let uri = if video_extension && !is_image {
        let metadata = super::tasks::video_upload_metadata(path)
            .unwrap_or_else(|err| client::fail("client_error", &err, None, None, None));
        upload_media_file(path, Some(metadata))
    } else {
        upload_and_get_uri(path)
    };
    let upload_id = uri.strip_prefix("ssupload:?id=").unwrap_or("");
    client::ok(json!({"upload_id": upload_id, "ssupload_uri": uri}));
}

pub fn upload_and_get_uri(image_path: &str) -> String {
    let image = prepare_image(image_path)
        .unwrap_or_else(|err| client::fail("client_error", &err, None, None, None));
    upload_prepared_image(image)
}

pub(super) fn upload_prepared_image(image: PreparedImage) -> String {
    let PreparedImage {
        bytes: image_bytes,
        width,
        height,
        mime,
    } = image;

    // Step 1: Create upload
    let body = json!({
        "metadata": {
            "image-width": width.to_string(),
            "image-height": height.to_string(),
        },
        "scene": "vidu",
    });
    let base = client::base_url();
    let data = client::request_json(
        "POST",
        &format!("{}/tools/v1/files/uploads", base),
        Some("create_upload"),
        Some(&body),
        None,
    );
    let upload_id_str = data
        .get("id")
        .map(|v| match v {
            serde_json::Value::String(s) => s.clone(),
            serde_json::Value::Number(n) => n.to_string(),
            _ => String::new(),
        })
        .unwrap_or_default();
    let put_url = data.get("put_url").and_then(|v| v.as_str()).unwrap_or("");
    if upload_id_str.is_empty() || put_url.is_empty() {
        client::fail(
            "parse_error",
            &format!("Unexpected create_upload response: {}", data),
            None,
            None,
            Some("create_upload"),
        );
    }

    // Step 2: PUT image bytes
    let put_headers = upload_headers(&data, mime);
    let (etag,) = client::put_raw(put_url, image_bytes, &put_headers, Some("put_image"));

    // Step 3: Finish upload
    let finish_body = json!({"etag": etag, "id": upload_id_str.clone()});
    client::request_json(
        "PUT",
        &format!("{}/tools/v1/files/uploads/{}/finish", base, upload_id_str),
        Some("finish_upload"),
        Some(&finish_body),
        None,
    );

    format!("ssupload:?id={}", upload_id_str)
}

pub(super) fn upload_asset_image(path: &str) -> String {
    let image = prepare_image(path)
        .unwrap_or_else(|error| client::fail("client_error", &error, None, None, None));
    // Compression may change the format, so use a filename matching the bytes.
    let extension = match image.mime.as_str() {
        "image/jpeg" => "jpg",
        "image/webp" => "webp",
        _ => "png",
    };
    upload_material_asset(
        &format!("image.{extension}"),
        image.mime,
        image.bytes,
        "put_asset_image",
    )
}

/// The subject service promotes the completed upload to an asset when it saves the element.
pub(super) fn upload_material_asset(
    name: &str,
    mime: String,
    bytes: Vec<u8>,
    step: &str,
) -> String {
    let base = client::base_url();
    let data = client::request_json(
        "POST",
        &format!("{base}/tools/v1/assets/uploads"),
        Some("create_asset_upload"),
        Some(&json!({"file_name":name,"content_type":mime,"scene":"material"})),
        None,
    );
    let token = data
        .get("upload_token")
        .and_then(serde_json::Value::as_str)
        .filter(|value| !value.is_empty());
    let url = data
        .get("put_url")
        .and_then(serde_json::Value::as_str)
        .filter(|value| !value.is_empty());
    let (Some(token), Some(url)) = (token, url) else {
        client::fail(
            "parse_error",
            "Asset upload response lacks upload_token or put_url",
            None,
            None,
            Some("create_asset_upload"),
        );
    };
    let headers = upload_headers(&data, mime);
    let (etag,) = client::put_raw(url, bytes, &headers, Some(step));
    let result = client::request_json(
        "PUT",
        &format!("{base}/tools/v1/assets/uploads/complete"),
        Some("complete_asset_upload"),
        Some(&json!({"upload_token":token,"etag":etag})),
        None,
    );
    let uri = result
        .get("upload_uri")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("");
    if !valid_material_uri(uri) {
        client::fail(
            "parse_error",
            "Material asset completion lacks a valid upload_uri; the upload may have succeeded",
            None,
            None,
            Some("complete_asset_upload"),
        );
    }
    uri.into()
}

pub(super) fn valid_material_uri(uri: &str) -> bool {
    uri.strip_prefix("ssupload:?id=")
        .and_then(|id| id.parse::<i64>().ok())
        .is_some_and(|id| id > 0)
}

pub fn ffprobe_available() -> bool {
    std::process::Command::new("ffprobe")
        .arg("-version")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn is_video_file(path: &str) -> bool {
    let ext = std::path::Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    matches!(ext.as_str(), "mp4" | "mov" | "avi")
}

// Returns Some(true) if has valid color metadata, Some(false) if missing, None if ffprobe unavailable.
fn check_color_metadata(path: &str) -> Option<bool> {
    let output = std::process::Command::new("ffprobe")
        .args(["-v", "quiet", "-show_streams", "-of", "json", path])
        .output()
        .ok()?;
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).ok()?;
    let has = json
        .get("streams")
        .and_then(|s| s.as_array())
        .map(|streams| {
            streams.iter().any(|s| {
                s.get("codec_type").and_then(|v| v.as_str()) == Some("video")
                    && matches!(
                        s.get("color_primaries").and_then(|v| v.as_str()),
                        Some(p) if p != "unknown"
                    )
            })
        })
        .unwrap_or(true);
    Some(has)
}

// Returns a NamedTempFile with bt709 metadata injected; caller must keep it alive until upload completes.
fn inject_color_metadata(path: &str) -> Option<tempfile::NamedTempFile> {
    let ext = std::path::Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("mp4")
        .to_lowercase();
    let tmp = tempfile::Builder::new()
        .suffix(&format!(".{}", ext))
        .tempfile()
        .ok()?;
    let status = std::process::Command::new("ffmpeg")
        .args([
            "-i",
            path,
            "-c",
            "copy",
            "-color_primaries",
            "bt709",
            "-color_trc",
            "bt709",
            "-colorspace",
            "bt709",
            "-y",
            tmp.path().to_str()?,
        ])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .ok()?;
    if status.success() {
        Some(tmp)
    } else {
        None
    }
}

pub fn upload_media_and_get_uri(path: &str) -> String {
    upload_media_and_get_uri_with_metadata(path, None)
}

/// Audio FinishUpload synchronously waits for moderation (at most 30 server polls).
/// A successful finish therefore precedes voice creation; ordinary media uploads
/// keep their existing timeout/retry behavior.
pub fn upload_voice_audio(path: &str, duration: f64, mime: &str) -> String {
    let bytes = fs::read(path).unwrap_or_else(|e| {
        client::fail(
            "client_error",
            &format!("Cannot read audio: {e}"),
            None,
            None,
            None,
        )
    });
    let base = client::base_url();
    let data = client::request_json(
        "POST",
        &format!("{base}/tools/v1/files/uploads"),
        Some("create_voice_upload"),
        Some(&json!({"scene":"vidu", "metadata":{"duration":duration.to_string()}})),
        None,
    );
    let id = match &data["id"] {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Number(n) => n.to_string(),
        _ => String::new(),
    };
    let put_url = data["put_url"].as_str().unwrap_or("");
    if id.is_empty() || !id.bytes().all(|c| c.is_ascii_digit()) || put_url.is_empty() {
        client::fail(
            "parse_error",
            "Invalid voice upload response",
            None,
            None,
            Some("create_voice_upload"),
        );
    }
    eprintln!("录音上传 ID: {id}；正在上传并等待审核");
    let step = format!("voice_upload:{id}");
    let (etag,) = client::put_raw_large(
        put_url,
        bytes,
        &upload_headers(&data, mime.to_string()),
        Some(&step),
    );
    // No retry: a transport timeout must not restart moderation or create a clone.
    let result = client::request_json_with_timeout_context(
        "PUT",
        &format!("{base}/tools/v1/files/uploads/{id}/finish"),
        Some(&step),
        Some(&json!({"id":id,"etag":etag})),
        None,
        std::time::Duration::from_secs(60),
        &json!({"upload_id":id}),
    );
    let expected = format!("ssupload:?id={id}");
    if result["uri"].as_str() != Some(expected.as_str()) {
        client::fail(
            "parse_error",
            &format!("Unexpected finish URI for upload {id}: {result}"),
            None,
            None,
            Some(&step),
        );
    }
    eprintln!("录音审核通过，上传 ID: {id}");
    expected
}

pub fn upload_media_and_get_uri_with_metadata(
    path: &str,
    metadata: Option<serde_json::Map<String, serde_json::Value>>,
) -> String {
    upload_media(path, metadata, true)
}

/// Ordinary generation has no color-metadata requirement. Keep the optional
/// local repair, but let the backend accept the original when ffmpeg is absent.
pub fn upload_reference_media_with_metadata(
    path: &str,
    metadata: Option<serde_json::Map<String, serde_json::Value>>,
) -> String {
    upload_media(path, metadata, false)
}

fn upload_media(
    path: &str,
    metadata: Option<serde_json::Map<String, serde_json::Value>>,
    require_color_repair: bool,
) -> String {
    let _color_tmp = if is_video_file(path) {
        match check_color_metadata(path) {
            Some(true) => None,
            Some(false) => {
                match inject_color_metadata(path) {
                    Some(tmp) => Some(tmp),
                    None if require_color_repair => client::fail("client_error", "Video is missing color metadata. Failed to inject it — ffmpeg may have encountered an error.", None, None, None),
                    None => None,
                }
            }
            None => None, // ffprobe unavailable, skip check — codec fallback handles this
        }
    } else {
        None
    };
    let path = _color_tmp
        .as_ref()
        .and_then(|t| t.path().to_str())
        .unwrap_or(path);
    upload_media_file(path, metadata)
}

fn upload_media_file(
    path: &str,
    metadata: Option<serde_json::Map<String, serde_json::Value>>,
) -> String {
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) => client::fail(
            "client_error",
            &format!("Cannot read file: {}", e),
            None,
            None,
            None,
        ),
    };

    let mime = mime_guess::from_path(path)
        .first_or_octet_stream()
        .to_string();

    // Step 1: Create upload
    let mut body = json!({"scene": "vidu"});
    if let Some(ref meta) = metadata {
        body["metadata"] = json!(meta);
    }
    let base = client::base_url();
    let data = client::request_json(
        "POST",
        &format!("{}/tools/v1/files/uploads", base),
        Some("create_upload"),
        Some(&body),
        None,
    );
    let upload_id_str = data
        .get("id")
        .map(|v| match v {
            serde_json::Value::String(s) => s.clone(),
            serde_json::Value::Number(n) => n.to_string(),
            _ => String::new(),
        })
        .unwrap_or_default();
    let put_url = data.get("put_url").and_then(|v| v.as_str()).unwrap_or("");
    if upload_id_str.is_empty() || put_url.is_empty() {
        client::fail(
            "parse_error",
            &format!("Unexpected create_upload response: {}", data),
            None,
            None,
            Some("create_upload"),
        );
    }

    // Step 2: PUT raw bytes (large file timeout)
    let put_headers = upload_headers(&data, mime);
    let (etag,) = client::put_raw_large(put_url, bytes, &put_headers, Some("put_media"));

    // Step 3: Finish upload
    let finish_body = json!({"etag": etag, "id": upload_id_str.clone()});
    client::request_json(
        "PUT",
        &format!("{}/tools/v1/files/uploads/{}/finish", base, upload_id_str),
        Some("finish_upload"),
        Some(&finish_body),
        None,
    );

    format!("ssupload:?id={}", upload_id_str)
}

#[cfg(test)]
mod tests {
    #[test]
    fn prepared_image_size_matches_upload_boundaries() {
        assert!(validate_prepared_image_size(511).is_err());
        assert!(validate_prepared_image_size(512).is_ok());
        assert!(validate_prepared_image_size(10 * 1024 * 1024).is_ok());
        assert!(validate_prepared_image_size(10 * 1024 * 1024 + 1).is_err());
    }

    #[test]
    fn prepare_image_rejects_a_decodable_image_below_upload_minimum() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tiny.png");
        let bytes = png_fixture();
        assert!(bytes.len() < MIN_IMAGE_BYTES);
        fs::write(&path, bytes).unwrap();
        assert!(prepare_image(path.to_str().unwrap())
            .err()
            .unwrap()
            .contains("512 bytes"));
    }

    fn png_fixture() -> Vec<u8> {
        let image = image::DynamicImage::new_rgb8(3, 2);
        let mut bytes = Cursor::new(Vec::new());
        image.write_to(&mut bytes, image::ImageFormat::Png).unwrap();
        bytes.into_inner()
    }

    #[test]
    fn extensionless_download_detects_image_and_mime_from_content() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("vidu_download");
        let original = png_fixture();
        fs::write(&path, &original).unwrap();

        let (bytes, width, height, mime) = compress_image_if_needed(path.to_str().unwrap());
        assert_eq!(bytes, original);
        assert_eq!((width, height), (3, 2));
        assert_eq!(mime, "image/png");
    }

    #[test]
    fn misleading_extension_does_not_override_image_content_or_mime() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("download.jpg");
        let original = png_fixture();
        fs::write(&path, &original).unwrap();

        let (bytes, width, height, mime) = compress_image_if_needed(path.to_str().unwrap());
        assert_eq!(bytes, original);
        assert_eq!((width, height), (3, 2));
        assert_eq!(mime, "image/png");
    }

    #[test]
    fn invalid_or_truncated_image_content_returns_decode_error() {
        assert!(decode_image_content(b"not an image").is_err());
        let png = png_fixture();
        assert!(decode_image_content(&png[..16]).is_err());
    }
    use super::*;

    #[test]
    fn upload_headers_preserve_provider_values_and_content_type_casing() {
        let headers = upload_headers(
            &json!({"headers": {"x-oss-meta-duration": "10", "content-type": "audio/x-wav"}}),
            "audio/wav".into(),
        );
        assert_eq!(headers["x-oss-meta-duration"], "10");
        assert_eq!(headers["content-type"], "audio/x-wav");
        assert_eq!(headers.len(), 2);
    }

    #[test]
    fn upload_headers_default_content_type_when_not_supplied() {
        for reply in [json!({}), json!({"headers": null}), json!({"headers": {}})] {
            assert_eq!(
                upload_headers(&reply, "audio/wav".into()),
                HashMap::from([("Content-Type".into(), "audio/wav".into())]),
            );
        }
    }
}
