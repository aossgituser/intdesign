//! Keep one transparent batch per wall, including any door lites that share
//! it. Address decorative images by pane so neighbouring glass stays clear.
use super::*;
use std::ops::Range;

pub(in crate::plan) struct Pane {
    pub vertices: Range<usize>,
    pub id: usize,
    pub color: Srgba,
    pub axis: Vec3,
}

const CLEAR: [u8; 4] = [129, 183, 209, 75];

impl Textures {
    pub(in crate::plan) fn finish_glass(
        &mut self,
        model: &mut CpuModel,
        floor: usize,
        mut glass: Batch,
        panes: Vec<Pane>,
    ) {
        if panes.is_empty() {
            glass.finish(model, floor, "glass", CLEAR);
            return;
        }
        glass.1.resize(glass.0.len(), Srgba::from(CLEAR));
        for pane in &panes {
            glass.1[pane.vertices.clone()].fill(pane.color);
        }
        self.panes.insert(model.geometries.len(), panes);
        // The desktop renderer selects blending from material alpha, then
        // multiplies the material by each vertex's actual colour and alpha.
        glass.finish(model, floor, "glass", [255, 255, 255, 254]);
    }

    pub(super) fn glass_textures(
        &mut self,
        archive: &mut Assets,
        model: &mut CpuModel,
        library: &symbols::Library,
    ) {
        // Independent of the ordinary map cache to keep prior material
        // indices and the saved-design fingerprint stable.
        let mut budget = 8 * 1024 * 1024; // RGBA pixels
        for (part, panes) in std::mem::take(&mut self.panes) {
            let primitive = &mut model.geometries[part];
            let (Some(index), CpuGeometry::Triangles(mesh)) =
                (primitive.material_index, &mut primitive.geometry)
            else {
                continue;
            };
            let Some(atlas) = atlas(archive, &library.finishes, &panes, mesh, &mut budget) else {
                continue;
            };
            model.materials[index].albedo_texture = Some(atlas);
            self.glass_maps.insert(index);
        }
    }
}

fn atlas(
    archive: &mut Assets,
    finishes: &BTreeMap<usize, Finish>,
    panes: &[Pane],
    mesh: &mut CpuMesh,
    budget: &mut usize,
) -> Option<CpuTexture> {
    let Positions::F32(points) = &mesh.positions else {
        return None;
    };
    let colors = mesh.colors.as_mut()?;
    let mut slots = BTreeMap::new();
    for pane in panes {
        if slots.len() < 16 && finishes.contains_key(&pane.id) {
            let next = slots.len();
            slots.entry(pane.id).or_insert(next);
        }
    }
    if slots.is_empty() {
        return None;
    }
    let columns = slots.len().isqrt().max(1);
    let rows = slots.len().div_ceil(columns);
    let cell = 1024 / rows.max(columns).max(2);
    let width = columns * cell;
    let height = rows * cell + 8;
    if *budget < width * height {
        return None;
    }
    let mut image =
        image::RgbaImage::from_pixel(width as u32, height as u32, image::Rgba([255; 4]));
    let mut offsets = BTreeMap::new();
    for (id, slot) in slots {
        let finish = &finishes[&id];
        let side = (cell - 4) as u32;
        // A wood-grain stain would destroy the distinct colours of the artwork.
        let Some(tex) = decode_color_map(archive, finish, side) else {
            continue;
        };
        let pixels =
            match tex.data {
                TextureData::RgbU8(p) => image::DynamicImage::ImageRgb8(image::RgbImage::from_raw(
                    tex.width,
                    tex.height,
                    p.into_flattened(),
                )?),
                TextureData::RgbaU8(p) => image::DynamicImage::ImageRgba8(
                    image::RgbaImage::from_raw(tex.width, tex.height, p.into_flattened())?,
                ),
                _ => continue,
            };
        let x = (slot % columns) * cell + 2;
        let y = (slot / columns) * cell + 2;
        let pixels = pixels.resize_exact(side, side, image::imageops::FilterType::Triangle);
        image::imageops::replace(&mut image, &pixels, x as i64, y as i64);
        offsets.insert(id, vec2(x as f32 + 0.5, y as f32 + 0.5));
    }
    if offsets.is_empty() {
        return None;
    }
    // The white margin is reserved for clear glass, flat tints and failed
    // image lookups. Each pane uses the same projection on both faces.
    let size = vec2(width as f32, height as f32);
    let mut uvs = vec![vec2(0.5, 1. - 4. / size.y); points.len()];
    for pane in panes {
        let Some(&origin) = offsets.get(&pane.id) else {
            continue;
        };
        let project = |p: Vec3| vec2(p.dot(pane.axis), -p.y);
        let mut min = vec2(f32::MAX, f32::MAX);
        let mut max = -min;
        for &p in &points[pane.vertices.clone()] {
            let v = project(p);
            min = vec2(min.x.min(v.x), min.y.min(v.y));
            max = vec2(max.x.max(v.x), max.y.max(v.y));
        }
        let extent = max - min;
        if extent.x < 0.001 || extent.y < 0.001 {
            continue;
        }
        for i in pane.vertices.clone() {
            let pos = project(points[i]) - min;
            let sample = origin + vec2(pos.x / extent.x, pos.y / extent.y) * (cell - 5) as f32;
            uvs[i] = vec2(sample.x / size.x, sample.y / size.y);
            colors[i] = Srgba::new(255, 255, 255, pane.color.a);
        }
    }
    *budget -= width * height;
    mesh.uvs = Some(uvs);
    Some(CpuTexture {
        name: format!("window-glass-{}", blake3::hash(image.as_raw()).to_hex()),
        width: width as u32,
        height: height as u32,
        data: TextureData::RgbaU8(image.pixels().map(|p| p.0).collect()),
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decorative_pixels_follow_both_faces_and_leave_clear_and_missing_neighbours_alone() {
        let dir = tempfile::tempdir().unwrap();
        let mut archive = Assets::Directory(dir.path().to_owned());
        let mut image = image::RgbaImage::new(2, 2);
        let pixels = [
            [244, 33, 10, 255],
            [45, 65, 200, 255],
            [18, 87, 30, 160],
            [230, 171, 65, 255],
        ];
        for (dst, color) in image.pixels_mut().zip(pixels) {
            *dst = image::Rgba(color);
        }
        image.save(dir.path().join("pattern.png")).unwrap();
        let finish = |id, file: &str| Finish {
            id,
            file: format!("Assets/{file}"),
            opacity: None,
            tile: vec2(1., 1.),
            ground_cover: false,
            stain: Some([32, 32, 32]),
        };
        let finishes = BTreeMap::from([
            (81, finish(81, "pattern.png")),
            (8, finish(8, "missing.png")),
        ]);
        let pane = |vertices, id| Pane {
            vertices,
            id,
            axis: Vec3::unit_z(),
            color: Srgba::new(90, 54, 29, 215),
        };
        let panes = [pane(0..6, 81), pane(9..12, 8), pane(12..15, 81)];
        let points = [vec3(2., 5., 7.), vec3(2., 5., 8.), vec3(2., 3., 7.)];
        let mut mesh = CpuMesh {
            positions: Positions::F32(points.repeat(5)),
            colors: Some(vec![Srgba::from(CLEAR); 15]),
            ..Default::default()
        };
        mesh.colors.as_mut().unwrap()[9..12].fill(panes[1].color);
        assert!(atlas(&mut archive, &finishes, &panes, &mut mesh, &mut 0).is_none());
        assert!(mesh.uvs.is_none());
        let mut budget = 1024 * 1024;
        let map = atlas(&mut archive, &finishes, &panes, &mut mesh, &mut budget).unwrap();
        let uv = mesh.uvs.as_ref().unwrap();
        let colors = mesh.colors.unwrap();
        assert_eq!(uv.len(), 15);
        assert_eq!(uv[..3], uv[3..6]);
        assert_eq!(uv[..3], uv[12..]);
        let TextureData::RgbaU8(data) = map.data else {
            panic!()
        };
        let sample = |i: usize| {
            data[(uv[i].y * map.height as f32) as usize * map.width as usize
                + (uv[i].x * map.width as f32) as usize]
        };
        for i in [0, 1, 2] {
            assert_eq!(sample(i), pixels[i]);
            assert_eq!(colors[i], Srgba::new(255, 255, 255, 215));
        }
        for (i, color) in colors.iter().enumerate().take(12).skip(6) {
            assert_eq!(sample(i), [255; 4]);
            assert_eq!(
                *color,
                if i < 9 {
                    Srgba::from(CLEAR)
                } else {
                    panes[1].color
                }
            );
        }
    }
}
