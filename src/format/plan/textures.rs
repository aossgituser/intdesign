//! The plan links material records to the asset table by a 16-byte identifier.
//! Read only matching ZIP members or local project assets. The absolute authoring paths are never opened.
use super::*;
mod glass;
pub(super) use glass::Pane;
use std::collections::{BTreeMap, HashMap};
use std::io::{Cursor, Read};

pub(super) struct Finish {
    pub id: usize,
    file: String,
    opacity: Option<String>,
    pub tile: Vec2,
    ground_cover: bool,
    stain: Option<[u8; 3]>,
}

// Walk the declared reference directory. A document link has an extra
// byte before the path and a second 16-byte field after its terminator.
pub(super) fn assets(links: Data<'_>) -> Option<HashMap<&[u8], String>> {
    let mut files = HashMap::new();
    let mut tail = links.get(4..)?;
    for _ in 0..u(links, 0) {
        let id = tail.get(..16)?;
        let external = match tail.get(39)? {
            0 => true,
            1 => false,
            _ => return None,
        };
        let field = tail.get(if external { 41.. } else { 40.. })?;
        let (path, rest) = field.get(4..)?.split_at_checked(u(field, 0))?;
        let (0, rest) = rest.split_first()? else {
            return None;
        };
        tail = rest.get(if external { 20.. } else { 4.. })?;
        if external {
            continue;
        }
        if let Ok(path) = std::str::from_utf8(path)
            && let Some((_, name)) = path.rsplit_once("/Assets/")
            && !name.is_empty()
            && name.len() < 512
            && !name.contains(['/', '\\', '\0'])
        {
            files.insert(id, format!("Assets/{name}"));
        }
    }
    tail.is_empty().then_some(files)
}

pub(super) fn finishes(plan: Data, links: Data, version: Revision) -> Vec<Finish> {
    let Some(files) = assets(links) else {
        return vec![];
    };
    records(plan)
        .filter(|(tag, _)| *tag == 57)
        .filter_map(|(_, d)| {
            let paint = material::read(d, version)?;
            let map = paint.map?;
            let file = files.get(&map[..16])?.clone();
            let tile = point(map, 17);
            if !(0.1..=4096.).contains(&tile.x) || !(0.1..=4096.).contains(&tile.y) {
                return None;
            }
            let opacity = material::opacity(d, version).and_then(|id| files.get(id).cloned());
            Some(Finish {
                stain: (paint.blend && opacity.is_none()).then_some(paint.rgb),
                opacity,
                id: paint.id,
                file,
                tile: tile * 0.0254,
                ground_cover: paint.ground_cover,
            })
        })
        .collect()
}

impl Assets<'_> {
    pub(crate) fn bytes(&mut self, name: &str) -> Option<Vec<u8>> {
        const LIMIT: u64 = 32 * 1024 * 1024;
        let mut data = Vec::new();
        match self {
            Assets::Archive(zip) => {
                let file = zip.by_name(name).ok()?;
                if file.size() > LIMIT {
                    return None;
                }
                file.take(LIMIT + 1).read_to_end(&mut data).ok()?;
            }
            Assets::Directory(dir) => {
                let leaf = name.strip_prefix("Assets/")?;
                if leaf.is_empty() || leaf.contains(['/', '\\', ':']) || matches!(leaf, "." | "..")
                {
                    return None;
                }
                let path = dir.join(leaf);
                if !dir.symlink_metadata().ok()?.is_dir()
                    || !path.symlink_metadata().ok()?.is_file()
                {
                    return None;
                }
                std::fs::File::open(path)
                    .ok()?
                    .take(LIMIT + 1)
                    .read_to_end(&mut data)
                    .ok()?;
            }
        }
        (data.len() as u64 <= LIMIT).then_some(data)
    }
}

fn bitmap(archive: &mut Assets<'_>, name: &str, max: u32) -> Option<image::DynamicImage> {
    let data = archive.bytes(name)?;
    let mut reader = image::ImageReader::new(Cursor::new(data))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(128 * 1024 * 1024);
    reader.limits(limits);
    let im = reader.decode().ok()?;
    let im = if im.width().max(im.height()) > max {
        im.thumbnail(max, max)
    } else {
        im
    };
    Some(im)
}

const PREVIEW: u32 = 96;

fn thumbnail(tex: &CpuTexture) -> Option<image::RgbaImage> {
    let (w, h) = (tex.width, tex.height);
    let source = match &tex.data {
        TextureData::RgbU8(p) => image::DynamicImage::ImageRgb8(image::RgbImage::from_raw(
            w,
            h,
            p.as_flattened().to_vec(),
        )?),
        TextureData::RgbaU8(p) => image::DynamicImage::ImageRgba8(image::RgbaImage::from_raw(
            w,
            h,
            p.as_flattened().to_vec(),
        )?),
        _ => return None,
    };
    Some(
        if w.max(h) > PREVIEW {
            source.thumbnail(PREVIEW, PREVIEW)
        } else {
            source
        }
        .into_rgba8(),
    )
}

pub(super) fn previews(
    d: Data,
    links: Data,
    version: Revision,
    archive: &mut Assets<'_>,
    materials: &[CpuMaterial],
    interior: &mut crate::interior::Interior,
) {
    use std::sync::Arc;
    // The material index also distinguishes two stains of the same bitmap.
    let mut decoded = HashMap::new();
    for (&id, m) in &interior.palette {
        if let Some(i) = m.preview
            && let Some(tex) = materials.get(i).and_then(|m| m.albedo_texture.as_ref())
            && let Some(im) = decoded
                .entry(i)
                .or_insert_with(|| thumbnail(tex).map(Arc::new))
        {
            interior.previews.insert(id, im.clone());
        }
    }
    // A recognised image link can supply a read-only swatch even when
    // its repeat dimensions are missing. Never invent UVs or palette entries.
    let Some(files) = assets(links) else { return };
    let used: std::collections::BTreeSet<_> = interior
        .fields
        .values()
        .flat_map(|v| v.values().copied())
        .collect();
    let mut extra = HashMap::new();
    for m in records(d)
        .filter(|(k, _)| *k == 57)
        .filter_map(|(_, r)| material::read(r, version))
    {
        if !used.contains(&m.id)
            || !interior.material_names.contains_key(&m.id)
            || interior.palette.contains_key(&m.id)
        {
            continue;
        }
        let Some(file) = m.map.and_then(|map| files.get(&map[..16])) else {
            continue;
        };
        if extra.len() >= 32 && !extra.contains_key(file) {
            continue;
        }
        if let Some(im) = extra
            .entry(file)
            .or_insert_with(|| bitmap(archive, file, PREVIEW).map(|im| Arc::new(im.into_rgba8())))
        {
            interior.previews.insert(m.id, im.clone());
        }
    }
}

fn decode_color_map(archive: &mut Assets<'_>, finish: &Finish, max: u32) -> Option<CpuTexture> {
    let im = bitmap(archive, &finish.file, max)?;
    let mask = finish
        .opacity
        .as_deref()
        .and_then(|path| bitmap(archive, path, max));
    Some(texture(&finish.file, im, mask))
}

fn decode(archive: &mut Assets<'_>, finish: &Finish, max: u32) -> Option<CpuTexture> {
    let mut tex = decode_color_map(archive, finish, max)?;
    if let (Some(paint), TextureData::RgbU8(rgb)) = (finish.stain, &mut tex.data) {
        stain(rgb, paint);
    }
    Some(tex)
}

// Blend the saved paint with the light and dark grain of the map. A
// multiplicative vertex tint alone cannot lighten a dark source channel.
fn stain(rgb: &mut [[u8; 3]], paint: [u8; 3]) {
    if rgb.is_empty() {
        return;
    }
    let light = |[r, g, b]: [u8; 3]| {
        (54 * i32::from(r) + 183 * i32::from(g) + 19 * i32::from(b) + 128) / 256
    };
    let sum: i64 = rgb.iter().map(|&c| i64::from(light(c))).sum();
    let mean = (sum / rgb.len() as i64) as i32;
    for c in rgb {
        let contrast = light(*c) - mean;
        *c = paint.map(|v| (i32::from(v) + contrast).clamp(0, 255) as u8);
    }
}

// Some floor swatches are consistently darker than the linked bitmap.
// Keep the source map and palette intact. Estimate a multiplicative
// vertex tint only when all three linear channels agree on darkening.
fn floor_tint(data: &TextureData, paint: Srgba) -> Option<Srgba> {
    let TextureData::RgbU8(pixels) = data else {
        return None;
    };
    if pixels.is_empty() || paint.a != 255 {
        return None;
    }
    let mut sum = [0u64; 3];
    for pixel in pixels {
        for c in 0..3 {
            sum[c] += u64::from(pixel[c]);
        }
    }
    let avg = sum.map(|v| (v / pixels.len() as u64) as u8);
    let source = Srgba::from(avg).to_linear_srgb();
    let target = paint.to_linear_srgb();
    let mut tint = [0; 3];
    for c in 0..3 {
        let scale = target[c] / source[c];
        if !(0.25..=0.9).contains(&scale) {
            return None;
        }
        tint[c] = ((1.055 * scale.powf(1. / 2.4) - 0.055) * 255.).round() as u8;
    }
    Some(Srgba::from(tint))
}

fn texture(name: &str, im: image::DynamicImage, mask: Option<image::DynamicImage>) -> CpuTexture {
    let (width, height) = (im.width(), im.height());
    let mut rgba = im.into_rgba8();
    if let Some(mask) = mask {
        let alpha = mask
            .resize_exact(width, height, image::imageops::FilterType::Triangle)
            .into_luma8();
        for (p, a) in rgba.pixels_mut().zip(alpha.pixels()) {
            p[3] = ((p[3] as u16 * a[0] as u16 + 127) / 255) as u8;
        }
    }
    let data = if rgba.pixels().any(|p| p[3] < 255) {
        let mut pixels: Vec<_> = rgba.pixels().map(|p| p.0).collect();
        extend_edges(&mut pixels, width as usize);
        TextureData::RgbaU8(pixels)
    } else {
        TextureData::RgbU8(rgba.pixels().map(|p| [p[0], p[1], p[2]]).collect())
    };
    CpuTexture {
        name: name.into(),
        width,
        height,
        data,
        ..Default::default()
    }
}

// Mipmap generation averages RGB even where alpha is zero. Extend the
// visible colors across the transparent background to avoid black or white
// fringes. Multi-source breadth-first search keeps work linear in image size.
fn extend_edges(pixels: &mut [[u8; 4]], width: usize) {
    let mut queue = std::collections::VecDeque::new();
    let mut filled: Vec<_> = pixels
        .iter()
        .enumerate()
        .map(|(i, p)| {
            // The outer antialiasing fringe can itself contain a black
            // or white matte. Seed from the interior of the silhouette.
            if p[3] >= 128 {
                queue.push_back(i);
                true
            } else {
                false
            }
        })
        .collect();
    while let Some(i) = queue.pop_front() {
        let rgb = pixels[i];
        let len = pixels.len();
        let mut fill = |j: usize| {
            if !filled[j] {
                filled[j] = true;
                pixels[j][..3].copy_from_slice(&rgb[..3]);
                queue.push_back(j);
            }
        };
        if i >= width {
            fill(i - width);
        }
        if i + width < len {
            fill(i + width);
        }
        if !i.is_multiple_of(width) {
            fill(i - 1);
        }
        if !(i + 1).is_multiple_of(width) {
            fill(i + 1);
        }
    }
}

// Mip filtering averages away isolated blades and needles at a distance.
// A small lower bound still rejects fully transparent background texels.
fn cutout(data: &TextureData) -> Option<f32> {
    let TextureData::RgbaU8(pixels) = data else {
        return None;
    };
    if pixels.is_empty() {
        return None;
    }
    let sum: u64 = pixels.iter().map(|p| u64::from(p[3])).sum();
    let coverage = sum as f32 / (255. * pixels.len() as f32);
    Some((coverage * 1.35).clamp(0.06, 0.38))
}

fn projection([a, b, c]: [Vec3; 3], tile: Vec2) -> [Vec2; 3] {
    let n = (b - a).cross(c - a);
    // Keep the horizontal axis parallel to a roof's eaves or a wall's baseline.
    let (u, v) = if n.y.abs() > 0.99 * n.magnitude() || n.magnitude2() < 1e-15 {
        (Vec3::unit_x(), Vec3::unit_z())
    } else {
        let u = Vec3::unit_y().cross(n).normalize();
        (u, u.cross(n.normalize()))
    };
    [a, b, c].map(|p| vec2(p.dot(u) / tile.x, p.dot(v) / tile.y))
}

#[derive(Eq, PartialEq, Hash)]
struct MapKey {
    file: String,
    mask: Option<String>,
    stain: Option<[u8; 3]>,
}

type SlotFields = BTreeMap<usize, usize>;
type MappedSymbol = (
    usize,
    Primitive,
    Option<ObjectId>,
    SlotFields,
    Vec<LeafSpan>,
    Vec<SymbolSpan>,
);
#[derive(Default)]
pub(super) struct Textures {
    cache: HashMap<MapKey, Option<usize>>,
    pub symbols: Vec<MappedSymbol>,
    pub fields: BTreeMap<usize, SlotFields>,
    pub owners: HashMap<usize, ObjectId>,
    pub door_spans: HashMap<usize, Vec<LeafSpan>>,
    pub symbol_spans: HashMap<usize, Vec<SymbolSpan>>,
    // Omitted wall triangles, grouped by their original finish for .pvproj compatibility.
    pub omitted: HashMap<usize, Vec<usize>>,
    pub corners: HashMap<ObjectId, Vec<wall_corners::Join>>,
    panes: BTreeMap<usize, Vec<Pane>>,
    pub glass_maps: std::collections::BTreeSet<usize>,
    pub mesh_baseline: BTreeMap<usize, (usize, AxisAlignedBoundingBox)>,
    pub soffit_moves: HashMap<String, Vec<(std::ops::Range<usize>, f32)>>,
    pub original_bounds: BTreeMap<usize, AxisAlignedBoundingBox>,
    pub wall_finishes: HashMap<usize, Vec<usize>>,
    pub room_surfaces: BTreeMap<usize, (usize, usize)>,
}
impl Textures {
    // Cabinet vertices are in emission order until material grouping.
    // Keep the pre-correction bounds used by saved document fingerprints.
    fn shift_soffit(
        &mut self,
        part: usize,
        vertices: &mut [Vec3],
        moves: &[(std::ops::Range<usize>, f32)],
    ) {
        self.original_bounds
            .insert(part, AxisAlignedBoundingBox::new_with_positions(vertices));
        for (range, rise) in moves {
            for v in &mut vertices[range.clone()] {
                v.y += rise;
            }
        }
    }

    pub fn shift_ungrouped(&mut self, model: &mut CpuModel) {
        for (part, primitive) in model.geometries.iter_mut().enumerate() {
            if let Some(moves) = self.soffit_moves.remove(&primitive.name)
                && let CpuGeometry::Triangles(mesh) = &mut primitive.geometry
                && let Positions::F32(vertices) = &mut mesh.positions
                && moves.iter().all(|(r, _)| r.end <= vertices.len())
            {
                self.shift_soffit(part, vertices, &moves);
            }
        }
    }

    /// Offer only unique, document-local references. Image materials must have
    /// a decoded map so the editor can show the actual texture before export.
    pub fn palette(
        &self,
        d: Data,
        version: Revision,
        lib: &symbols::Library,
        names: &mut BTreeMap<usize, String>,
    ) -> BTreeMap<usize, crate::interior::PlanMaterial> {
        let mut result = BTreeMap::new();
        let mut seen = std::collections::BTreeSet::new();
        for m in records(d)
            .filter(|(k, _)| *k == 57)
            .filter_map(|(_, r)| material::read(r, version))
        {
            let id = m.id;
            if !seen.insert(id) {
                result.remove(&id);
                names.remove(&id);
                continue;
            }
            if !(1..0x8000).contains(&id) || m.ground_cover {
                continue;
            }
            let Ok(name) = std::str::from_utf8(m.name) else {
                continue;
            };
            let name = name.trim();
            if name.is_empty() || name.len() > 256 || name.chars().any(char::is_control) {
                continue;
            }
            // Names are metadata. A renderable finish still needs the full
            // validation and texture checks below, including the cache hit.
            names.insert(id, name.to_owned());
            let (preview, tile) = if m.map.is_some() {
                let Some(f) = lib.finishes.get(&id) else {
                    continue;
                };
                if f.opacity.is_some() {
                    continue;
                }
                let key = MapKey {
                    file: f.file.clone(),
                    mask: None,
                    stain: f.stain,
                };
                let Some(&Some(idx)) = self.cache.get(&key) else {
                    continue;
                };
                (Some(idx), Some([f.tile.x, f.tile.y]))
            } else {
                (None, None)
            };
            result.insert(
                id,
                crate::interior::PlanMaterial {
                    name: name.into(),
                    rgb: m.rgb,
                    preview,
                    image: lib.finishes.get(&id).map(|f| f.file.clone()),
                    tile,
                },
            );
        }
        result
    }
    fn material(
        &mut self,
        archive: &mut Assets<'_>,
        model: &mut CpuModel,
        finish: &Finish,
    ) -> Option<usize> {
        // Keep a bounded number of decoded maps. Structural finishes are
        // loaded before decorative objects; share maps between both passes.
        // Smaller mip sources for the less prominent objects keep the
        // uncompressed image budget below 160 MiB even with all RGBA.
        const LIMIT: usize = 160;
        let key = MapKey {
            file: finish.file.clone(),
            mask: finish.opacity.clone(),
            stain: finish.stain,
        };
        if let Some(found) = self.cache.get(&key) {
            return *found;
        }
        if self.cache.len() >= LIMIT {
            return None;
        }
        let max = match self.cache.len() {
            0..48 => 768,
            48..96 => 384,
            _ => 256,
        };
        let index = decode(archive, finish, max).map(|texture| {
            let idx = model.materials.len();
            let alpha_cutout = cutout(&texture.data);
            report!("  Texture {}", finish.file);
            model.materials.push(CpuMaterial {
                albedo_texture: Some(texture),
                alpha_cutout,
                albedo: Srgba::WHITE,
                metallic: 0.,
                roughness: 0.83,
                ..Default::default()
            });
            idx
        });
        self.cache.insert(key, index);
        index
    }
    pub fn apply(
        &mut self,
        archive: &mut Assets<'_>,
        model: &mut CpuModel,
        face_ids: &HashMap<(usize, &str), Vec<usize>>,
        library: &symbols::Library,
        floors: &[Floor],
    ) {
        self.glass_textures(archive, model, library);
        let rooms: BTreeMap<_, _> = floors
            .iter()
            .map(|f| (f.index, room_surfaces::regions(f)))
            .collect();
        let by_id = &library.finishes;
        // For inherited terrain, only infer a bitmap if its library category
        // has a unique choice. An explicit ID is always authoritative.
        let mut ground = by_id.values().filter(|f| f.ground_cover);
        let ground_id = ground
            .next()
            .map(|f| f.id)
            .filter(|_| ground.next().is_none());
        let owners = std::mem::take(&mut self.owners);
        let mesh_baseline = std::mem::take(&mut self.mesh_baseline);
        let door_spans = std::mem::take(&mut self.door_spans);
        let symbol_spans = std::mem::take(&mut self.symbol_spans);
        let fields = std::mem::take(&mut self.fields);
        let omitted = std::mem::take(&mut self.omitted);
        let wall_finishes = std::mem::take(&mut self.wall_finishes);
        for (part, primitive) in std::mem::take(&mut model.geometries)
            .into_iter()
            .enumerate()
        {
            let push = |maps: &mut Self, model: &mut CpuModel, p: Primitive| {
                if let Some(spans) = symbol_spans.get(&part) {
                    maps.symbol_spans
                        .insert(model.geometries.len(), spans.clone());
                }
                if let Some(&baseline) = mesh_baseline.get(&part) {
                    maps.mesh_baseline.insert(model.geometries.len(), baseline);
                }
                if let Some(spans) = door_spans.get(&part) {
                    maps.door_spans
                        .insert(model.geometries.len(), spans.clone());
                }
                if let Some(&owner) = owners.get(&part) {
                    if let Some(slots) = fields.get(&part) {
                        maps.fields.insert(model.geometries.len(), slots.clone());
                    }
                    maps.owners.insert(model.geometries.len(), owner);
                }
                model.geometries.push(p);
            };
            let Some((floor, kind)) = primitive.name.split_once('/') else {
                push(self, model, primitive);
                continue;
            };
            if !matches!(
                kind,
                "terrain"
                    | "walls"
                    | "brep"
                    | "roof"
                    | "floor"
                    | "stairs"
                    | "cabinets"
                    | "fronts"
                    | "countertops"
            ) {
                push(self, model, primitive);
                continue;
            }
            let CpuGeometry::Triangles(ref mesh) = primitive.geometry else {
                unreachable!()
            };
            let Positions::F32(ref points) = mesh.positions else {
                unreachable!()
            };
            let fallback = primitive.material_index.unwrap();
            let ids = floor
                .parse::<usize>()
                .ok()
                .and_then(|i| face_ids.get(&(i, kind)))
                .or_else(|| wall_finishes.get(&part));
            let level = floor.parse::<usize>().ok();
            let regions = level.and_then(|f| rooms.get(&f)).filter(|r| !r.is_empty());
            let mut groups = BTreeMap::<(Option<usize>, Option<usize>), Batch>::new();
            let moves = self.soffit_moves.remove(&primitive.name);
            let mut shifts = BTreeMap::new();
            for (i, &tri) in points.as_chunks::<3>().0.iter().enumerate() {
                let color = mesh
                    .colors
                    .as_ref()
                    .map_or(model.materials[fallback].albedo, |c| c[i * 3]);
                let id = ids.and_then(|v| v.get(i)).copied().and_then(|id| match id {
                    terrain::DEFAULT_GROUND => ground_id,
                    INHERIT => None,
                    _ => Some(id),
                });
                let finish = id.filter(|id| by_id.contains_key(id));
                let color = id.and_then(|id| library.paint(id)).unwrap_or(color);
                let mut add = |face: [Vec3; 3], room| {
                    let group = groups.entry((finish, room)).or_default();
                    if let Some((_, rise)) = moves
                        .as_ref()
                        .and_then(|v| v.iter().find(|(r, _)| r.contains(&(3 * i))))
                    {
                        let start = group.0.len();
                        shifts
                            .entry((finish, room))
                            .or_insert_with(Vec::new)
                            .push((start..start + 3, *rise));
                    }
                    group.0.extend(face);
                    group.1.extend([color; 3]);
                };
                if let Some(regions) = regions
                    && (kind == "floor" || (kind == "walls" && i % 12 < 4))
                {
                    // A wall solid has two side quads followed by four caps.
                    room_surfaces::split(tri, kind == "walls", regions, add);
                } else {
                    add(tri, None);
                }
            }
            model.materials[fallback].albedo = Srgba::WHITE;
            for ((index, room), Batch(mut vertices, colors)) in groups {
                if let Some(ranges) = shifts.get(&(index, room)) {
                    self.shift_soffit(model.geometries.len(), &mut vertices, ranges);
                }
                if let Some(pair) = level.zip(room) {
                    self.room_surfaces.insert(model.geometries.len(), pair);
                }
                if kind == "walls"
                    && let Some(joins) = owners.get(&part).and_then(|owner| self.corners.get(owner))
                {
                    self.original_bounds.insert(
                        model.geometries.len(),
                        AxisAlignedBoundingBox::new_with_positions(&vertices),
                    );
                    for join in joins {
                        join.apply(&mut vertices);
                    }
                }
                if room.is_none()
                    && let Some(ids) = omitted.get(&part)
                {
                    let removed: Vec<_> = ids
                        .iter()
                        .copied()
                        .filter(|id| by_id.contains_key(id).then_some(*id) == index)
                        .collect();
                    if !removed.is_empty() {
                        self.omitted.insert(model.geometries.len(), removed);
                    }
                }
                let mut mesh = CpuMesh::default();
                let mut material = None;
                if let Some(index) = index {
                    let finish = &by_id[&index];
                    if let Some(idx) = self.material(archive, model, finish) {
                        material = Some(idx);
                        mesh.uvs = Some(
                            vertices
                                .as_chunks::<3>()
                                .0
                                .iter()
                                .flat_map(|&t| projection(t, finish.tile))
                                .collect(),
                        );
                        // Bypass stained maps and masks. Do not tint vertical
                        // edge trim, even when it shares the same material.
                        if kind == "floor"
                            && finish.stain.is_none()
                            && finish.opacity.is_none()
                            && let Some(paint) = library.paint(index)
                            && let Some(tex) = &model.materials[idx].albedo_texture
                            && let Some(tint) = floor_tint(&tex.data, paint)
                        {
                            mesh.colors = Some(
                                vertices
                                    .as_chunks::<3>()
                                    .0
                                    .iter()
                                    .flat_map(|[a, b, c]| {
                                        let horizontal = a.y == b.y && b.y == c.y;
                                        [if horizontal { tint } else { Srgba::WHITE }; 3]
                                    })
                                    .collect(),
                            );
                        }
                    }
                }
                if material.is_none() {
                    // Vertex colors already include the primitive fallback.
                    mesh.colors = Some(colors);
                    material = Some(fallback);
                }
                mesh.positions = Positions::F32(vertices);
                push(
                    self,
                    model,
                    Primitive {
                        name: primitive.name.clone(),
                        geometry: CpuGeometry::Triangles(mesh),
                        material_index: material,
                        transformation: Mat4::identity(),
                        animations: vec![],
                    },
                );
            }
        }
        // Symbol UVs come from face records. They are independent of world
        // placement and can have seams at otherwise shared vertices.
        let mut symbols = std::mem::take(&mut self.symbols);
        // Opaque fallback paint would fill the gaps in leaf cards.
        symbols.sort_by_key(|(_, p, ..)| {
            (
                !p.name.ends_with("/plants"),
                std::cmp::Reverse(match &p.geometry {
                    CpuGeometry::Triangles(m) => m.triangle_count(),
                    _ => 0,
                }),
            )
        });
        for (id, mut primitive, owner, slots, spans, placements) in symbols {
            if !placements.is_empty() {
                self.symbol_spans.insert(model.geometries.len(), placements);
            }
            if !spans.is_empty() {
                self.door_spans.insert(model.geometries.len(), spans);
            }
            if let Some(idx) = self.material(archive, model, &by_id[&id]) {
                primitive.material_index = Some(idx);
                if let CpuGeometry::Triangles(mesh) = &mut primitive.geometry {
                    // Linked symbol textures are full color. The fallback paint
                    // can even be black on image-mapped objects.
                    mesh.colors = None;
                }
            }
            if let Some(owner) = owner {
                if !slots.is_empty() {
                    self.fields.insert(model.geometries.len(), slots);
                }
                self.owners.insert(model.geometries.len(), owner);
            }
            model.geometries.push(primitive);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn floor_tint_matches_a_darker_swatch_without_altering_the_source() {
        let pixels = vec![[140, 100, 60], [180, 140, 100]];
        let data = TextureData::RgbU8(pixels.clone());
        let mean = Srgba::new_opaque(160, 120, 80);
        let swatch = Srgba::new_opaque(120, 86, 55);
        let tint = floor_tint(&data, swatch).unwrap().to_linear_srgb();
        for i in 0..3 {
            assert!(
                (tint[i] * mean.to_linear_srgb()[i] - swatch.to_linear_srgb()[i]).abs() < 0.003
            );
        }
        for color in [
            mean,
            Srgba::BLACK,
            Srgba::WHITE,
            Srgba::new_opaque(110, 130, 70),
            Srgba::new(120, 86, 55, 80),
        ] {
            assert_eq!(floor_tint(&data, color), None);
        }
        assert!(floor_tint(&TextureData::RgbU8(vec![]), swatch).is_none());
        assert!(floor_tint(&TextureData::RgbaU8(vec![[160, 120, 80, 128]]), swatch).is_none());
        assert!(matches!(data,TextureData::RgbU8(p) if p==pixels));
    }

    #[test]
    fn stain_preserves_grain_and_can_brighten_blue() {
        let mut wood = [[160, 110, 40], [180, 130, 60], [200, 150, 80]];
        stain(&mut wood, [187, 180, 168]);
        assert_eq!(wood, [[167, 160, 148], [187, 180, 168], [207, 200, 188]]);
        let mut extremes = [[0; 3], [255; 3]];
        stain(&mut extremes, [0, 128, 255]);
        assert_eq!(extremes[0][0], 0);
        assert_eq!(extremes[1][2], 255);
    }

    #[test]
    fn edge_extension_preserves_alpha_and_stays_inside_rows() {
        let left = [41, 72, 28, 252];
        let right = [151, 22, 85, 192];
        let mut pixels = [
            [0; 4],
            [0, 0, 0, 3],
            left,
            [255, 255, 255, 0],
            [255, 255, 255, 42],
            right,
        ];
        extend_edges(&mut pixels, 3);
        assert_eq!(
            pixels,
            [
                [41, 72, 28, 0],
                [41, 72, 28, 3],
                left,
                [151, 22, 85, 0],
                [151, 22, 85, 42],
                right
            ]
        );
    }

    #[test]
    fn sparse_masks_retain_thin_features_when_minified() {
        let mut pixels = vec![[0; 4]; 32];
        pixels[0] = [255; 4];
        let threshold = cutout(&TextureData::RgbaU8(pixels)).unwrap();
        assert!(threshold > 0. && threshold < 1. / 16.);
        assert_eq!(cutout(&TextureData::RgbU8(vec![[0; 3]])), None);
    }

    #[test]
    fn combines_embedded_and_separate_opacity() {
        let color = image::RgbaImage::from_pixel(2, 1, image::Rgba([45, 80, 72, 128]));
        let mask = image::GrayImage::from_raw(2, 1, vec![255, 0]).unwrap();
        let tex = texture("test", color.into(), Some(mask.into()));
        let TextureData::RgbaU8(pixels) = tex.data else {
            panic!("lost alpha channel")
        };
        assert_eq!(pixels, [[45, 80, 72, 128], [45, 80, 72, 0]]);
    }

    #[test]
    fn material_links_survive_renaming_and_reordered_assets() {
        for (id, filename) in [(43u32, "one.png"), (917, "unrelated-name.jpg")] {
            // Three assets, same paint, opposite order from the materials.
            // The file reference, paint and material ID are independent.
            let mut links = 4u32.to_le_bytes().to_vec();
            links.extend([0; 41]);
            links.extend(6u32.to_le_bytes());
            links.extend(b"x.plan\0");
            links.extend([0; 20]);
            for (guid, name) in [(2, "decoy.png"), (3, "arbitrary.png"), (1, filename)] {
                let path = format!("folder/Assets/{name}");
                links.extend([guid; 16]);
                links.extend([0; 23]);
                links.push(1);
                links.extend((path.len() as u32).to_le_bytes());
                links.extend(path.bytes());
                links.push(0);
                links.extend(3u32.to_le_bytes());
            }
            for end in 0..links.len() {
                assert!(assets(&links[..end]).is_none());
            }
            let mut plan = vec![];
            for (guid, material) in [(1, id), (2, id + 1)] {
                let x18 = id == 43;
                let tail = if x18 { 69 } else { 79 };
                let mut entry = vec![0; 160 + tail];
                entry[..4].copy_from_slice(b"\xcd\xab\x39\0");
                entry[4..8].copy_from_slice(&((156 + tail) as u32).to_le_bytes());
                entry[60] = 1;
                entry[66..70].copy_from_slice(&material.to_le_bytes());
                entry[68] = 1;
                entry[70..74].copy_from_slice(&[95, 80, 74, 255]);
                let map = if x18 {
                    entry[135] = 255;
                    entry[136..144].copy_from_slice(&1f64.to_le_bytes());
                    entry[74..78].copy_from_slice(&5000u32.to_le_bytes());
                    91
                } else {
                    entry[138..144].copy_from_slice(&[0, 255, 255, 255, 255, 2]);
                    entry[177] = 1;
                    86
                };
                entry[144..152].copy_from_slice(&0.5f64.to_le_bytes());
                entry[159] = u8::from(guid == 1);
                entry[160..176].fill(3);
                entry[map - 1] = 1;
                entry[map..map + 16].fill(guid);
                entry[map + 17..map + 25].copy_from_slice(&48f64.to_le_bytes());
                entry[map + 25..map + 33].copy_from_slice(&24f64.to_le_bytes());
                plan.extend(entry);
            }
            let maps = finishes(
                &plan,
                &links,
                if id == 43 {
                    Revision::X18
                } else {
                    Revision::X17
                },
            );
            assert_eq!(maps.len(), 2);
            let selected = maps.iter().find(|m| m.id == id as usize).unwrap();
            assert_eq!(selected.file, format!("Assets/{filename}"));
            assert_eq!(selected.stain, None);
            assert_eq!(
                maps.iter().find(|m| m.id != id as usize).unwrap().stain,
                Some([95, 80, 74])
            );
            assert_eq!(selected.opacity.as_deref(), Some("Assets/arbitrary.png"));
            assert!(
                maps.iter()
                    .find(|m| m.id != id as usize)
                    .unwrap()
                    .opacity
                    .is_none()
            );
            assert_eq!(selected.tile, vec2(48., 24.) * 0.0254);
            // Resolution of the linked bitmap is independent of the repeat.
            let dir = tempfile::tempdir().unwrap();
            let file = dir.path().join(filename);
            image::RgbImage::from_pixel(8, 4, image::Rgb([11, 22, 33]))
                .save(&file)
                .unwrap();
            let mut archive = Assets::Directory(dir.path().to_owned());
            let id = id as usize;
            let revision = if id == 43 {
                Revision::X18
            } else {
                Revision::X17
            };
            let at = if id == 43 { 91 } else { 86 };
            plan[at + 17..at + 33].fill(0);
            let mut meta = crate::interior::Interior::default();
            meta.material_names.insert(id, "Satin".into());
            meta.fields.entry(32).or_default().insert(750, id);
            previews(&plan, &links, revision, &mut archive, &[], &mut meta);
            assert_eq!(meta.previews[&id].dimensions(), (8, 4));
            assert!(meta.palette.is_empty());
            assert!(!finishes(&plan, &links, revision).iter().any(|f| f.id == id));
        }
    }

    #[test]
    fn thumbnails_keep_aspect_and_alpha() {
        let im = image::RgbaImage::from_pixel(256, 128, image::Rgba([33, 66, 99, 128]));
        let tex = texture("map.png", im.into(), None);
        let small = thumbnail(&tex).unwrap();
        assert_eq!(small.dimensions(), (96, 48));
        assert_eq!(small.get_pixel(12, 15).0, [33, 66, 99, 128]);
    }

    #[test]
    fn wall_mapping_keeps_scale_and_height() {
        let uv = projection(
            [vec3(1., 0., 0.), vec3(3., 0., 0.), vec3(3., 3., 0.)],
            vec2(2., 1.5),
        );
        assert_eq!(uv[1] - uv[0], vec2(1., 0.));
        assert_eq!(uv[2] - uv[1], vec2(0., -2.));
    }
}
