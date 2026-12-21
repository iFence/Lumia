use std::{
    io::{BufRead, Seek},
    path::{Path, PathBuf},
};

use uuid::Uuid;

use super::metadata::read_exif_metadata;

use super::{
    is_supported_image_extension, probe_animation_format, requires_plugin_preview_extension,
    ColorDescription, ExifMetadata, ImageDocument, ImageFileMetadata, ImageLoadError,
    ImageMetadata, ImageProbe, ImageSource, PixelFormat, TransferFunction,
};

impl ImageDocument {
    pub fn from_path(path: impl Into<PathBuf>) -> Self {
        Self {
            id: Uuid::now_v7(),
            source: ImageSource::LocalPath(path.into()),
            metadata: None,
            heif_bytes: None,
        }
    }

    pub fn load_from_path(path: impl AsRef<Path>) -> Result<Self, ImageLoadError> {
        Self::probe_from_path(path).map(|probe| probe.document)
    }

    pub fn probe_from_path(path: impl AsRef<Path>) -> Result<ImageProbe, ImageLoadError> {
        let path = path.as_ref();
        let mut probe = Self::probe_layout_from_path(path)?;
        if let Some(metadata) = probe.document.metadata.as_mut() {
            metadata.exif = Self::read_exif_metadata(path);
        }
        Ok(probe)
    }

    /// Probe only the information needed to choose a decode path. EXIF is
    /// intentionally left empty because reading it can scan a substantial
    /// amount of the source file and should not delay the first decoded frame.
    pub fn probe_layout_from_path(path: impl AsRef<Path>) -> Result<ImageProbe, ImageLoadError> {
        let path = path.as_ref();
        let file_metadata = std::fs::metadata(path).map_err(|source| {
            if source.kind() == std::io::ErrorKind::NotFound {
                ImageLoadError::NotFound(path.to_path_buf())
            } else {
                ImageLoadError::Io {
                    path: path.to_path_buf(),
                    source,
                }
            }
        })?;
        if !file_metadata.is_file() {
            return Err(ImageLoadError::NotAFile(path.to_path_buf()));
        }

        let extension = path
            .extension()
            .and_then(|extension| extension.to_str())
            .ok_or_else(|| ImageLoadError::MissingExtension(path.to_path_buf()))?;
        if !is_supported_image_extension(extension) {
            return Err(ImageLoadError::UnsupportedExtension(extension.to_owned()));
        }

        let (metadata, heif_bytes) = if extension.eq_ignore_ascii_case("svg")
            || requires_plugin_preview_extension(extension)
        {
            (None, None)
        } else if extension.eq_ignore_ascii_case("heic") || extension.eq_ignore_ascii_case("heif") {
            let file_bytes = std::fs::read(path).map_err(|source| ImageLoadError::Io {
                path: path.to_path_buf(),
                source,
            })?;
            let info = heic::ImageInfo::from_bytes(&file_bytes).map_err(|error| {
                ImageLoadError::HeifMetadata {
                    path: path.to_path_buf(),
                    message: error.to_string(),
                }
            })?;

            (
                Some(ImageMetadata {
                    width: info.width,
                    height: info.height,
                    color: ColorDescription {
                        pixel_format: PixelFormat::Unknown,
                        transfer: TransferFunction::Unknown,
                        has_alpha: info.has_alpha,
                    },
                    format_name: Some("heif".into()),
                    exif: ExifMetadata::default(),
                }),
                Some(file_bytes),
            )
        } else {
            let reader = image::ImageReader::open(path).map_err(|source| ImageLoadError::Io {
                path: path.to_path_buf(),
                source,
            })?;
            let reader = reader
                .with_guessed_format()
                .map_err(|source| ImageLoadError::Io {
                    path: path.to_path_buf(),
                    source,
                })?;
            let format_name = reader
                .format()
                .map(|format| format!("{format:?}").to_lowercase());
            let (width, height) =
                raster_dimensions(reader).map_err(|source| ImageLoadError::Metadata {
                    path: path.to_path_buf(),
                    source,
                })?;

            (
                Some(ImageMetadata {
                    width,
                    height,
                    color: ColorDescription {
                        pixel_format: PixelFormat::Unknown,
                        transfer: TransferFunction::Unknown,
                        has_alpha: false,
                    },
                    format_name,
                    exif: ExifMetadata::default(),
                }),
                None,
            )
        };

        let animation = probe_animation_format(path)?;

        Ok(ImageProbe {
            document: Self {
                id: Uuid::now_v7(),
                source: ImageSource::LocalPath(path.to_path_buf()),
                metadata,
                heif_bytes,
            },
            file: ImageFileMetadata {
                size_bytes: file_metadata.len(),
                modified: file_metadata.modified().ok(),
            },
            animation,
        })
    }

    pub fn read_exif_metadata(path: impl AsRef<Path>) -> ExifMetadata {
        read_exif_metadata(path.as_ref())
    }
}

fn raster_dimensions(
    reader: image::ImageReader<impl BufRead + Seek>,
) -> image::ImageResult<(u32, u32)> {
    if reader.format() != Some(image::ImageFormat::Jpeg) {
        return reader.into_dimensions();
    }

    // image's JPEG decoder reads the entire compressed file even for
    // into_dimensions(). Stop at the frame header for navigation probes.
    let mut stream = reader.into_inner();
    let mut decoder = jpeg_decoder::Decoder::new(&mut stream);
    if decoder.read_info().is_ok() {
        if let Some(info) = decoder.info() {
            return Ok((u32::from(info.width), u32::from(info.height)));
        }
    }
    // Preserve compatibility with JPEG variants only the full decoder accepts.
    stream.rewind()?;
    image::ImageReader::with_format(stream, image::ImageFormat::Jpeg).into_dimensions()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn jpeg_probe_does_not_consume_the_compressed_payload() {
        let mut bytes = Vec::new();
        image::codecs::jpeg::JpegEncoder::new(&mut bytes)
            .encode(&[42; 16 * 8 * 3], 16, 8, image::ExtendedColorType::Rgb8)
            .unwrap();
        let scan = bytes
            .windows(2)
            .position(|pair| pair == [0xff, 0xda])
            .unwrap();
        let mut stream = Cursor::new(bytes);
        let reader = image::ImageReader::new(&mut stream)
            .with_guessed_format()
            .unwrap();
        assert_eq!(raster_dimensions(reader).unwrap(), (16, 8));
        assert!(stream.position() <= scan as u64);
    }
}
