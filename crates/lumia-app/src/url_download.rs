use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::Arc,
};

use anyhow::Context;
use futures::io::AsyncReadExt;
use http_client::{AsyncBody, HttpClient};
use uuid::Uuid;

pub(crate) fn effective_url_download_directory(configured: Option<&Path>) -> PathBuf {
    configured
        .map(Path::to_path_buf)
        .unwrap_or_else(std::env::temp_dir)
}

pub(crate) async fn download_image(
    client: &Arc<dyn HttpClient>,
    url: &str,
    configured_directory: Option<PathBuf>,
) -> anyhow::Result<PathBuf> {
    let response = client.get(url, AsyncBody::from(()), true).await?;
    if !response.status().is_success() {
        anyhow::bail!("http status {}", response.status());
    }
    let (_, mut body) = response.into_parts();
    let mut bytes = Vec::new();
    body.read_to_end(&mut bytes).await?;

    save_downloaded_image(&bytes, url, configured_directory.as_deref())
}

fn save_downloaded_image(
    bytes: &[u8],
    url: &str,
    configured_directory: Option<&Path>,
) -> anyhow::Result<PathBuf> {
    let directory = effective_url_download_directory(configured_directory);
    fs::create_dir_all(&directory)
        .with_context(|| format!("prepare download directory {}", directory.display()))?;
    let extension = extension_for_bytes(bytes)
        .unwrap_or_else(|| extension_from_url(url).unwrap_or_else(|| "png".into()));
    let destination = directory.join(format!("lumia-url-{}.{}", Uuid::now_v7(), extension));
    let mut file = fs::File::create(&destination)
        .with_context(|| format!("create image at {}", destination.display()))?;
    file.write_all(bytes)?;
    Ok(destination)
}

fn extension_from_url(url: &str) -> Option<String> {
    let path = url.split('?').next().unwrap_or(url);
    let name = path.rsplit('/').next()?;
    let extension = name.rsplit('.').next()?;
    if extension.is_empty() || extension == name {
        return None;
    }
    lumia_core::is_supported_image_extension(extension).then(|| extension.to_ascii_lowercase())
}

fn extension_for_bytes(bytes: &[u8]) -> Option<String> {
    match bytes {
        b if b.starts_with(b"\x89PNG") => Some("png".into()),
        b if b.len() >= 3 && b[0] == 0xFF && b[1] == 0xD8 && b[2] == 0xFF => Some("jpg".into()),
        b if b.starts_with(b"GIF87a") || b.starts_with(b"GIF89a") => Some("gif".into()),
        b if b.starts_with(b"RIFF") && b.len() >= 12 && &b[8..12] == b"WEBP" => Some("webp".into()),
        b if b.starts_with(b"BM") => Some("bmp".into()),
        b if b.starts_with(b"%PDF") => Some("pdf".into()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn configured_directory_overrides_the_system_temp_directory() {
        let configured = Path::new("custom-downloads");
        assert_eq!(
            effective_url_download_directory(Some(configured)),
            configured
        );
        assert_eq!(effective_url_download_directory(None), std::env::temp_dir());
    }

    #[test]
    fn image_extensions_come_from_content_before_the_url() {
        assert_eq!(
            extension_for_bytes(b"\x89PNG\r\n\x1a\n"),
            Some("png".into())
        );
        assert_eq!(extension_for_bytes(b"\xff\xd8\xff\xe0"), Some("jpg".into()));
        assert_eq!(
            extension_from_url("https://example.com/photo.webp?size=large"),
            Some("webp".into())
        );
        assert_eq!(
            extension_from_url("https://example.com/image?format=png"),
            None
        );
    }

    #[test]
    fn downloaded_image_is_saved_inside_the_configured_directory() {
        let root = tempfile::tempdir().unwrap();
        let directory = root.path().join("downloads");
        let bytes = b"\x89PNG\r\n\x1a\nimage-data";

        let destination =
            save_downloaded_image(bytes, "https://example.com/photo.jpg", Some(&directory))
                .unwrap();

        assert_eq!(destination.parent(), Some(directory.as_path()));
        assert_eq!(
            destination.extension().and_then(|value| value.to_str()),
            Some("png")
        );
        assert_eq!(fs::read(destination).unwrap(), bytes);
    }
}
