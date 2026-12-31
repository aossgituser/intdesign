//! Design-local image data. Never follow a path supplied by a saved swatch.
use anyhow::{Result, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use std::{
    io::{Cursor, Read},
    path::Path,
};
#[derive(Clone, Serialize, Deserialize)]
pub struct Swatch {
    pub name: String,
    pub(crate) data: String,
}
impl Swatch {
    /// Encode a generated material with the same size limits as file imports.
    pub fn from_rgb(name: &str, pixels: &image::RgbImage) -> Result<Self> {
        ensure!(
            (1..=4096).contains(&pixels.width()) && (1..=4096).contains(&pixels.height()),
            "Invalid swatch dimensions"
        );
        let mut bytes = Cursor::new(Vec::new());
        pixels.write_to(&mut bytes, image::ImageFormat::Png)?;
        ensure!(
            bytes.get_ref().len() <= 12 * 1024 * 1024,
            "Use an image smaller than 12 MiB"
        );
        Ok(Self {
            name: name.to_owned(),
            data: STANDARD.encode(bytes.into_inner()),
        })
    }

    pub fn from_encoded(name: &str, bytes: &[u8]) -> Result<Self> {
        ensure!(
            bytes.len() <= 12 * 1024 * 1024,
            "Use an image smaller than 12 MiB"
        );
        let swatch = Self {
            name: name.to_owned(),
            data: STANDARD.encode(bytes),
        };
        swatch.decode()?;
        Ok(swatch)
    }
    pub fn load(path: &Path) -> Result<Self> {
        let mut bytes = vec![];
        std::fs::File::open(path)?
            .take(12 * 1024 * 1024 + 1)
            .read_to_end(&mut bytes)?;
        Self::from_encoded(
            path.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .as_ref(),
            &bytes,
        )
    }
    pub fn decode(&self) -> Result<image::DynamicImage> {
        let bytes = STANDARD.decode(&self.data)?;
        let mut reader = image::ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
        ensure!(
            matches!(
                reader.format(),
                Some(image::ImageFormat::Jpeg | image::ImageFormat::Png)
            ),
            "Use a JPEG or PNG"
        );
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(4096);
        limits.max_image_height = Some(4096);
        limits.max_alloc = Some(128 * 1024 * 1024);
        reader.limits(limits);
        Ok(reader.decode()?)
    }
}
