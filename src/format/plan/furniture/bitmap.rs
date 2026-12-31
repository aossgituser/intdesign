//! A mapped symbol uses a white base in the reader. Bake the editor's
//! multiplier into the PNG in linear light, keeping the original alpha.
use super::*;

pub fn pixels(texture: &CpuTexture) -> Result<image::RgbaImage> {
    let bytes = match &texture.data {
        TextureData::RgbaU8(v) => v.as_flattened().to_vec(),
        TextureData::RgbU8(v) => v.iter().flat_map(|&[r, g, b]| [r, g, b, 255]).collect(),
        TextureData::RgU8(v) => v.iter().flat_map(|&[r, g]| [r, g, 0, 255]).collect(),
        TextureData::RU8(v) => v.iter().flat_map(|&r| [r, r, r, 255]).collect(),
        _ => anyhow::bail!("Unsupported furniture texture format"),
    };
    image::RgbaImage::from_raw(texture.width, texture.height, bytes)
        .context("Invalid furniture texture")
}

fn linear(c: u8) -> f32 {
    let v = f32::from(c) / 255.;
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

fn srgb(v: f32) -> u8 {
    let c = if v <= 0.0031308 {
        v * 12.92
    } else {
        1.055 * v.powf(1. / 2.4) - 0.055
    };
    (255. * c).round() as u8
}

pub fn encode(mut image: image::RgbaImage, color: [u8; 3]) -> Result<(blake3::Hash, Vec<u8>)> {
    ensure!(
        image.width() > 0 && image.height() > 0 && image.width() <= 4096 && image.height() <= 4096,
        "Invalid furniture image dimensions"
    );
    if color != [255; 3] {
        let tables =
            color.map(|c| std::array::from_fn::<_, 256, _>(|i| srgb(linear(i as u8) * linear(c))));
        for p in image.pixels_mut() {
            for (value, row) in p.0.iter_mut().zip(&tables) {
                *value = row[*value as usize];
            }
        }
    }
    let mut cursor = std::io::Cursor::new(Vec::new());
    image.write_to(&mut cursor, image::ImageFormat::Png)?;
    let bytes = cursor.into_inner();
    ensure!(
        bytes.len() <= 32 * 1024 * 1024,
        "Furniture image exceeds the native reader limit"
    );
    Ok((blake3::hash(&bytes), bytes))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn baking_preserves_alpha_and_uses_linear_light() -> Result<()> {
        let image = image::RgbaImage::from_pixel(2, 1, image::Rgba([255, 128, 76, 40]));
        let (_, bytes) = encode(image, [128, 128, 255])?;
        assert_eq!(
            image::load_from_memory(&bytes)?.into_rgba8()[(1, 0)].0,
            [128, 61, 76, 40]
        );
        Ok(())
    }
}
