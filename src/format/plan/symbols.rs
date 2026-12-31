//! Library meshes (116), their material slots and placements (114 inside 123).
mod cabinet;
pub(super) mod lights;
mod support;
mod worktop;
use super::*;
use std::collections::{BTreeMap, HashMap};

struct Part<'a> {
    vertices: Data<'a>,
    faces: Data<'a>,
    slot: usize,
}
struct Symbol<'a> {
    definition: blake3::Hash,
    parts: Vec<Part<'a>>,
    slots: Data<'a>,
    min: Vec3,
    size: Vec3,
}
fn xyz(d: Data) -> Vec3 {
    point(d, 0).extend(f(d, 16))
}
fn array<'a>(r: &mut Data<'a>, stride: usize) -> Option<Data<'a>> {
    let n = u(r, 0);
    let (data, tail) = r.get(4..)?.split_at_checked(n.checked_mul(stride)?)?;
    *r = tail;
    Some(data)
}
impl<'a> Symbol<'a> {
    fn parse(d: Data<'a>) -> Option<Self> {
        let count = u(d, 10);
        if !(1..=4096).contains(&count) {
            return None;
        }
        let mut r = d.get(14..)?;
        let mut parts = vec![];
        let mut min = vec3(f32::MAX, f32::MAX, f32::MAX);
        let mut max = -min;
        for _ in 0..count {
            let vertices = array(&mut r, 48)?;
            let faces = array(&mut r, 80)?;
            array(&mut r, 16)?;
            let slot = u(r, 7);
            r = r.get(11..)?;
            for v in vertices.as_chunks::<48>().0 {
                let p = xyz(v);
                if !p.magnitude().is_finite() {
                    return None;
                }
                for i in 0..3 {
                    min[i] = min[i].min(p[i]);
                    max[i] = max[i].max(p[i]);
                }
            }
            parts.push(Part {
                vertices,
                faces,
                slot,
            });
        }
        let size = max - min;
        if !size.magnitude().is_finite() {
            return None;
        }
        let mut tail = r.get(4..)?;
        for _ in 0..u(r, 0) {
            tail = tail.get(5 + u(tail, 0)..)?
        }
        Some(Self {
            // Hash the local type 116 mesh and slot table once, before
            // placement introduces world-coordinate rounding differences.
            definition: blake3::hash(&d[10..d.len() - tail.len()]),
            parts,
            slots: &r[..r.len() - tail.len()],
            min,
            size,
        })
    }
}

// Negative material references on library doors address one-based slots
// in the plan header. Only expose the verified assignments.
#[derive(Default)]
struct DoorPalette {
    exterior: Option<usize>,
    hardware: Option<usize>,
    glass: Option<usize>,
    interior: Option<usize>,
}

impl DoorPalette {
    fn read(plan: Data) -> Option<Self> {
        let prefix = &plan[..plan.len().min(128 * 1024)];
        let header = prefix.split_at(memmem::find(prefix, b"\xcd\xab\x09\0")?).0;
        memmem::find_iter(header, b"\x23\0\xff\xff\xff\xff").find_map(|offset| {
            let t = header.get(offset..offset + 74)?;
            let slot = |index: usize| {
                let id = u16::from_le_bytes(t[2 * index..2 * index + 2].try_into().unwrap());
                (id < 0x8000).then_some(id as usize)
            };
            if [29, 30, 33]
                .iter()
                .any(|i| t[2 * i..2 * i + 2] != [255, 255])
            {
                return None;
            }
            Some(Self {
                exterior: slot(5),
                hardware: slot(6),
                glass: slot(22),
                interior: slot(36),
            })
        })
    }

    fn resolve(&self, id: usize, panel: doors::Panel) -> usize {
        match id as i32 {
            -5 => self.exterior.unwrap_or(panel.outside),
            -22 => self.glass.unwrap_or(id),
            -36 => self.interior.unwrap_or(panel.inside),
            _ => id,
        }
    }
}

pub(super) struct Library<'a> {
    meshes: BTreeMap<usize, Symbol<'a>>,
    mesh_key_distance: Option<usize>,
    colors: HashMap<usize, Srgba>,
    pub window_default: windows::Defaults,
    pub door_defaults: Vec<doors::Style<'a>>,
    glazing: HashMap<usize, u8>,
    palette: DoorPalette,
    pub finishes: BTreeMap<usize, textures::Finish>,
}
impl<'a> Library<'a> {
    pub fn paint(&self, id: usize) -> Option<Srgba> {
        self.colors.get(&id).copied()
    }
    pub(super) fn hardware_color(&self, id: usize) -> Srgba {
        self.paint(id)
            .or_else(|| self.paint(self.palette.hardware?))
            .unwrap_or(Srgba::new_opaque(76, 73, 68))
    }

    fn descriptor<'s>(
        &self,
        spec: Data<'s>,
        kind: Instance,
    ) -> Option<(&Symbol<'a>, Data<'s>, Data<'s>)> {
        let plant = matches!(kind, Instance::Plant);
        // D follows the half-inch scalar. The preceding key selects the mesh
        // even when multiple definitions have the same bounds and slot names.
        memmem::find_iter(spec, &0.5f64.to_le_bytes()).find_map(|i| {
            let t = spec.get(i + 8..)?;
            let size = xyz(t);
            if let Instance::Panel(panel) = kind
                && (size.z < if panel.section { 10. } else { 45. } || size.x < 10.)
            {
                return None;
            }
            if !size.magnitude().is_finite() {
                return None;
            }
            let mut r = t.get(123..)?;
            let materials = array(&mut r, 4)?;
            if materials.is_empty() || u(r, 0) != materials.len() / 4 {
                return None;
            }
            if let Some(distance) = self.mesh_key_distance {
                let offset = (i + 8).checked_sub(distance)?;
                let mesh = self.meshes.get(&u(spec, offset))?;
                if (mesh.size - size).magnitude() >= 0.06
                    || ((plant || matches!(kind, Instance::Blind(_))) && !r.starts_with(mesh.slots))
                {
                    return None;
                }
                return Some((mesh, materials, t));
            }
            if matches!(kind, Instance::Hardware) {
                return None;
            }
            // Legacy and unrecognized tables retain the bounds/slot fallback.
            let mut candidates = self
                .meshes
                .values()
                .filter(|m| (m.size - size).magnitude() < 0.06);
            let first = candidates.next()?;
            let mesh = if r.starts_with(first.slots) {
                first
            } else {
                match candidates.next() {
                    None if plant || matches!(kind, Instance::Blind(_)) => return None,
                    None => first,
                    Some(second) => std::iter::once(second)
                        .chain(candidates)
                        .find(|m| r.starts_with(m.slots))?,
                }
            };
            Some((mesh, materials, t))
        })
    }

    // Door hardware uses the same keyed descriptors as panels, but keeps
    // its native inch dimensions. Never guess a match by size alone.
    pub(super) fn handle(
        &self,
        spec: Data,
        batch: &mut Batch,
        finish: Srgba,
        place: impl Fn(Vec3) -> Vec3,
    ) -> Option<()> {
        let (model, paints, _) = self.descriptor(spec, Instance::Hardware)?;
        let size = model.size;
        let max = model.min + size;
        let faces = model
            .parts
            .iter()
            .map(|p| p.faces.len() / 80)
            .sum::<usize>();
        if !(1..=12_000).contains(&faces)
            || !(0.05..=14.).contains(&size.x)
            || !(0.02..=10.).contains(&size.y)
            || !(0.1..=30.).contains(&size.z)
            || model.min.magnitude() > 60.
        {
            return None;
        }
        // Pulls can be authored from either end. A lockset spanning the
        // origin has its spindle there, even with a long escutcheon below.
        let mut origin = model.min + size * 0.5;
        origin.y = max.y;
        if model.min.z < -0.1 && max.z > 0.1 {
            origin.z = 0.;
        }
        let mut staged = Batch::default();
        for part in &model.parts {
            if part.slot >= paints.len() / 4 {
                return None;
            }
            let id = u(paints, part.slot * 4);
            let color = self.paint(id).unwrap_or(finish);
            let vertices = part.vertices.as_chunks::<48>().0;
            for face in part.faces.as_chunks::<80>().0 {
                for pos in [0, 4, 8] {
                    let local = xyz(vertices.get(u(face, pos))?) - origin;
                    staged.0.push(place(local));
                    staged.1.push(color);
                }
            }
        }
        batch.0.extend(staged.0);
        batch.1.extend(staged.1);
        Some(())
    }
    pub(super) fn window_glass(&self, explicit: Option<usize>) -> Option<(usize, Srgba)> {
        let id = explicit.or(self.palette.glass)?;
        let mut paint = self.paint(id)?;
        let mapped = self.finishes.contains_key(&id);
        let alpha = self.glazing.get(&id).copied().unwrap_or(75);
        if !mapped && paint == Srgba::WHITE && alpha == 75 {
            return None; // ordinary clear glazing keeps the existing blue-grey
        }
        paint.a = if mapped {
            215
        } else if alpha == 75 {
            135
        } else {
            alpha
        };
        Some((id, paint))
    }

    pub fn color(&self, id: usize) -> Srgba {
        self.colors
            .get(&id)
            .copied()
            .unwrap_or(Srgba::new_opaque(202, 198, 187))
    }
    pub fn read(plan: Data<'a>, references: Option<Data>, version: Revision) -> Self {
        let entries = |pat: &'static [u8]| {
            memmem::find_iter(plan, pat).filter_map(|i| plan.get(i..i + 4 + u(plan, i + 4)))
        };
        let indexed = indexed_records(plan, 116);
        let mesh_key_distance = indexed.as_ref().and(match version {
            Revision::X17 => Some(119),
            Revision::X18 => Some(191),
            Revision::Legacy => None,
        });
        let meshes = indexed
            .unwrap_or_else(|| entries(b"\xcd\xab\x74\0").enumerate().collect())
            .into_iter()
            .filter_map(|(id, record)| Some((id, Symbol::parse(record)?)))
            .collect();
        let mut glazing = HashMap::new();
        let colors = entries(b"\xcd\xab\x39\0")
            .filter_map(|d| {
                let material::Material {
                    id,
                    name,
                    rgb: [r, g, b],
                    ..
                } = material::read(d, version)?;
                if name
                    .split(|b| !b.is_ascii_alphabetic())
                    .any(|s| s.eq_ignore_ascii_case(b"glass"))
                {
                    let translucent = [
                        b"frosted".as_slice(),
                        b"milk",
                        b"textured",
                        b"privacy",
                        b"stained",
                        b"leaded",
                    ]
                    .iter()
                    .any(|word| {
                        name.windows(word.len())
                            .any(|s| s.eq_ignore_ascii_case(word))
                    });
                    glazing.insert(id, if translucent { 220 } else { 75 });
                }
                Some((id, Srgba::new_opaque(r, g, b)))
            })
            .collect();
        let finishes = if let Some(links) = references {
            textures::finishes(plan, links, version)
                .into_iter()
                .map(|f| (f.id, f))
                .collect()
        } else {
            BTreeMap::new()
        };
        Self {
            meshes,
            mesh_key_distance,
            colors,
            glazing,
            palette: DoorPalette::read(plan).unwrap_or_default(),
            window_default: windows::Defaults::read(plan, version),
            door_defaults: records(plan)
                .filter(|(k, _)| *k == 9)
                .filter_map(|(_, d)| doors::Style::read(d))
                .collect(),
            finishes,
        }
    }
}

#[derive(Default)]
struct MeshBatch {
    original_bounds: Option<AxisAlignedBoundingBox>,
    door_spans: Vec<LeafSpan>,
    symbol_spans: Vec<SymbolSpan>,
    last_placement: Option<usize>,
    fields: BTreeMap<usize, usize>,
    positions: Vec<Vec3>,
    indices: Vec<u32>,
    colors: Vec<Srgba>,
    uvs: Vec<Vec2>,
}

fn corners(face: Data, tile: Vec2) -> Option<[Vec2; 3]> {
    // Face data has three vertex indices, three neighboring face indices,
    // then three UV pairs in inches. three-d flips V during upload.
    let uv = [24, 40, 56].map(|offset| {
        let p = point(face, offset) * 0.0254;
        vec2(p.x / tile.x, p.y / tile.y)
    });
    uv.iter().all(|p| p.magnitude().is_finite()).then_some(uv)
}

impl MeshBatch {
    fn append(
        &mut self,
        part: &Part,
        tile: Option<Vec2>,
        color: Srgba,
        transform: impl Fn(Vec3) -> Vec3,
    ) {
        let vs = part.vertices.as_chunks::<48>().0;
        let Some(tile) = tile else {
            // No texture seams. Reuse the library's original index buffer.
            let start = self.positions.len();
            self.positions.extend(vs.iter().map(|v| transform(xyz(v))));
            self.colors.resize(self.positions.len(), color);
            for face in part.faces.as_chunks::<80>().0 {
                let triangle = [u(face, 0), u(face, 4), u(face, 8)];
                if triangle.iter().all(|&v| v < vs.len()) {
                    self.indices.extend(triangle.map(|v| (start + v) as u32));
                }
            }
            return;
        };
        let mut remap = HashMap::new();
        for face in part.faces.as_chunks::<80>().0 {
            let indices = [u(face, 0), u(face, 4), u(face, 8)];
            if indices.iter().any(|&v| v >= vs.len()) {
                continue;
            }
            let uv = corners(face, tile).unwrap_or([Vec2::zero(); 3]);
            for (v, p) in indices.into_iter().zip(uv) {
                let key = (v, p.x.to_bits(), p.y.to_bits());
                let id = *remap.entry(key).or_insert_with(|| {
                    let id = self.positions.len() as u32;
                    self.positions.push(transform(xyz(&vs[v])));
                    self.colors.push(color);
                    self.uvs.push(p);
                    id
                });
                self.indices.push(id);
            }
        }
    }
}

// Owner, plant layer, texture ID and optional independent material slot.
type BatchKey = (Option<ObjectId>, bool, Option<usize>, Option<usize>);

#[derive(Default)]
pub(super) struct Interior {
    file_start: Option<usize>,
    panel_paints: BTreeMap<usize, usize>,
    pub owner: Option<ObjectId>,
    pub separate_slots: bool,
    pub definitions: BTreeMap<ObjectId, blake3::Hash>,
    pub stretch: BTreeMap<ObjectId, crate::interior::Stretch>,
    pub slot_names: BTreeMap<usize, String>,
    batches: BTreeMap<BatchKey, MeshBatch>,
    glass: BTreeMap<(Option<ObjectId>, u8), MeshBatch>,
    vertices: usize,
    indices: usize,
    cases: Batch,
    hardware: Batch,
    pub case_ids: Vec<usize>,
    pub front_ids: Vec<usize>,
    pub top_ids: Vec<usize>,
    fronts: Batch,
    tops: Batch,
    worktops: Vec<worktop::Worktop>,
    placed: usize,
    seen: usize,
    plants: usize,
    foliage: Batch,
    grown: usize,
    botanical_meshes: usize,
}
const PLACEMENT_MARKER: &[u8] = b"\x01\0\x06\0\0\0\0\0\0\x30\x40\0\0\0\0\0\0\x18\x40";
// The 114 spec begins with a 16-byte identifier followed by two
// counted strings. Only the second one is the display name.
pub(super) fn symbol_name(d: Data<'_>) -> Option<&str> {
    let mut hits = memmem::find_iter(d, b"\xcd\xab\x72\0");
    let start = hits.next()? + 4;
    if hits.next().is_some() {
        return None;
    }
    let raw = d.get(start..)?;
    descriptor_name(raw.get(20..u(raw, 0))?)
}

fn descriptor_name(mut fields: Data<'_>) -> Option<&str> {
    let mut text = || {
        let value = array(&mut fields, 1)?;
        fields = fields.strip_prefix(&[0])?;
        Some(value)
    };
    text()?;
    let name = text()?;
    if name.len() > 256 {
        return None;
    }
    let name = std::str::from_utf8(name).ok()?.trim();
    (!name.is_empty() && !name.chars().any(char::is_control)).then_some(name)
}

fn placement_data(d: Data) -> Option<Data> {
    after(d, PLACEMENT_MARKER)?.get(16..)
}
/// Only accept a complete placement with one unambiguous marker for writing.
pub(super) fn unique_placement(d: Data) -> Option<Data> {
    let mut hits = memmem::find_iter(d, PLACEMENT_MARKER);
    let start = hits.next()? + PLACEMENT_MARKER.len() + 16;
    if hits.next().is_some() {
        return None;
    }
    d.get(start..start + 76)
}
pub(super) fn base_height(d: Data) -> Option<f32> {
    Some(f(placement_data(d)?, 68))
}
fn placement(d: Data) -> Option<(Line, f32, f32, f32)> {
    dimensions(placement_data(d)?)
}
fn dimensions(t: Data) -> Option<(Line, f32, f32, f32)> {
    let axis = Line::read(t)?;
    let (w, h, z) = (f(t, 40), f(t, 48), f(t, 56) + f(t, 68));
    (axis.len < 2000.
        && (0.001..2000.).contains(&w)
        && (0.001..2000.).contains(&h)
        && z.abs() < 3000.)
        .then_some((axis, w, h, z))
}
#[derive(Clone, Copy)]
enum Instance {
    Object,
    BuiltIn,
    Panel(doors::Panel),
    Hardware,
    Blind(BlindFit),
    Plant,
}

#[derive(Clone, Copy)]
pub(super) struct BlindFit {
    pub rail: f32,
    pub reveal: f32,
}

impl Symbol<'_> {
    // The front of a folded shade can extend beyond the headrail. Locate
    // the hardware relative to the back of the entire definition.
    fn hardware_fraction(&self) -> Option<f32> {
        let mut names = self.slots.get(4..)?;
        let mut front = f32::INFINITY;
        for slot in 0..u(self.slots, 0) {
            let name = array(&mut names, 1)?;
            names = names.get(1..)?;
            if !name.eq_ignore_ascii_case(b"hardware") {
                continue;
            }
            for part in self.parts.iter().filter(|p| p.slot == slot) {
                for v in part.vertices.as_chunks::<48>().0 {
                    front = front.min(f(v, 8));
                }
            }
        }
        let fraction = 1. - (front - self.min.y) / self.size.y;
        (0.0..=1.).contains(&fraction).then_some(fraction)
    }
}

// The mounting axis starts on the room face and spans the casing projection.
// Retain the relative pull and fold positions by scaling the entire mesh.
fn mount_blind(
    axis: Line,
    opening: Vec2,
    top: f32,
    fit: BlindFit,
    native: Vec3,
    hardware: Option<f32>,
    d: Data,
) -> Option<(Line, f32, f32, f32)> {
    let size = xyz(d);
    let scale = xyz(d.get(24..)?);
    let fitted = vec3(size.x * scale.x, size.y * scale.y, size.z * scale.z);
    let plausible = |span: f32, full: f32| (full * 0.5..=full + 24.).contains(&span);
    let (w, depth, h) = if plausible(fitted.x, opening.x)
        && plausible(fitted.z, opening.y)
        && (0.05..=12.).contains(&fitted.y)
    {
        (fitted.x, fitted.y, fitted.z)
    } else if (0.05..=12.).contains(&native.y) {
        (
            opening.x - 2. * fit.rail,
            native.y,
            opening.y - 2. * fit.rail,
        )
    } else {
        return None;
    };
    let inset = (opening.y - h) * 0.5;
    let over_trim = w >= opening.x || inset <= 0.;
    let clearance = 1. / 16.;
    let gap = if over_trim {
        axis.len + clearance
    } else {
        // Flush hardware, limited by the actual room between sash and wall.
        (clearance - fit.reveal).max(-depth * hardware.unwrap_or(1.))
    };
    let line = Line {
        origin: axis.at(gap, 0.),
        len: depth,
        ..axis
    };
    Some((line, w, h, top - inset))
}

// The instance supplies its own slot labels in material-reference order.
// Discard a malformed table without losing the geometry or renumbering fields.
fn slot_labels(mut data: Data<'_>, count: usize) -> Option<Vec<&str>> {
    if count > 4096 || u(data, 0) != count {
        return None;
    }
    data = data.get(4..)?;
    (0..count)
        .map(|_| {
            let bytes = array(&mut data, 1)?;
            data = data.strip_prefix(&[0])?;
            if bytes.len() > 256 {
                return None;
            }
            let name = std::str::from_utf8(bytes).ok()?.trim();
            (!name.is_empty() && !name.chars().any(char::is_control)).then_some(name)
        })
        .collect()
}

impl Interior {
    pub(super) fn begin_plan(&mut self, start: usize) {
        self.file_start = Some(start);
    }
    // Use a repeated majority finish on ordinary door panels as a
    // visual estimate for nearby woodwork. Ignore blinds and glazing.
    pub(super) fn trim_paint(&self, lib: &Library) -> Option<Srgba> {
        let (&id, &n) = self.panel_paints.iter().max_by_key(|(_, count)| **count)?;
        (n >= 2 && n > self.panel_paints.values().sum::<usize>() / 2).then(|| lib.paint(id))?
    }
    pub fn has_objects(&self) -> bool {
        self.indices > 0 || !self.cases.0.is_empty() || !self.tops.0.is_empty()
    }
    pub fn place(&mut self, d: Data, lib: &Library, floor: usize) -> Option<()> {
        self.owner = None;
        if let Some(botanical) = after(d, b"\xcd\xab\x79\0")
            && memmem::find(d, b"\xcd\xab\x72\0").is_none()
        {
            self.plants += 1;
            // Some library plants store only the common name after the GUID.
            let species = string(botanical.get(4..)?)
                .or_else(|| string(botanical.get(118..)?))
                .unwrap_or("Unknown");
            let position = placement(d).or_else(|| {
                dimensions(after(d, b"\0\0\0\0\0\0\x30\x40\0\0\0\0\0\0\x18\x40")?.get(16..)?)
            })?;
            // Botanical records can hold the same mesh specification as
            // ordinary symbols, without the nested type 114 record.
            if let Some(spec) = botanical.get(..u(botanical, 0))
                && self
                    .instance(spec, lib, position, Instance::Plant)
                    .is_some()
            {
                self.botanical_meshes += 1;
                return Some(());
            }
            plants::grow(&mut self.foliage, species, position)?;
            self.grown += 1;
            return Some(());
        }
        self.owner = Some(ObjectId::Symbol {
            floor,
            index: self.seen,
        });
        self.seen += 1;
        let placement = placement(d)?;
        self.instance(d, lib, placement, Instance::Object)
    }
    pub fn door(&mut self, d: Data, lib: &Library, panel: doors::Panel) -> bool {
        // Local X follows the wall, Y spans the panel thickness.
        let line = panel.line;
        let axis = Line {
            origin: line.at(line.len * 0.5, panel.depth * 0.5),
            dir: vec2(line.dir.y, -line.dir.x),
            len: panel.depth,
        };
        self.instance(
            d,
            lib,
            (axis, line.len, panel.high - panel.low, panel.high),
            Instance::Panel(panel),
        )
        .is_some()
    }
    pub(super) fn blind(
        &mut self,
        d: Data,
        lib: &Library,
        axis: Line,
        width: f32,
        [bottom, top]: [f32; 2],
        fit: BlindFit,
    ) {
        self.instance(
            d,
            lib,
            (axis, width, top - bottom, top),
            Instance::Blind(fit),
        );
    }

    fn instance(
        &mut self,
        d: Data,
        lib: &Library,
        (axis, w, h, top): (Line, f32, f32, f32),
        kind: Instance,
    ) -> Option<()> {
        let plant = matches!(kind, Instance::Plant);
        let spec = if plant {
            d
        } else {
            let record = after(d, b"\xcd\xab\x72\0")?;
            record.get(..u(record, 0))?
        };
        let (symbol, materials, transform) = lib.descriptor(spec, kind)?;
        // Only bind material fields in keyed, unambiguous ordinary instances.
        // Fallback size matches are useful for display but unsafe for writing.
        let fields = self
            .file_start
            .filter(|_| {
                matches!(kind, Instance::Object | Instance::BuiltIn)
                    && lib.mesh_key_distance.is_some()
                    && memmem::find_iter(d, b"\xcd\xab\x72\0").count() == 1
                    && symbol
                        .parts
                        .iter()
                        .all(|part| part.slot < materials.len() / 4)
            })
            .and_then(|start| (materials.as_ptr() as usize).checked_sub(start));
        let split = fields.filter(|_| self.separate_slots && unique_placement(d).is_some());
        if let Some(at) = split
            && let Some(labels) =
                slot_labels(&transform[127 + materials.len()..], materials.len() / 4)
        {
            for (i, label) in labels.into_iter().enumerate() {
                self.slot_names.insert(at + 4 * i, label.to_owned());
            }
        }
        let (axis, w, h, top) = if let Instance::Blind(fit) = kind {
            mount_blind(
                axis,
                vec2(w, h),
                top,
                fit,
                symbol.size,
                symbol.hardware_fraction(),
                transform,
            )?
        } else {
            (axis, w, h, top)
        };
        let material = |part: &Part| {
            let raw = u(materials, 4 * part.slot);
            if let Instance::Panel(panel) = kind {
                let id = lib.palette.resolve(raw, panel);
                let alpha = lib
                    .glazing
                    .get(&id)
                    .copied()
                    .or_else(|| (raw as i32 == -22).then_some(75));
                (id, alpha)
            } else {
                (raw, None)
            }
        };
        // Reject an over-budget placement before adding any of its parts.
        let max_indices: usize = symbol.parts.iter().map(|p| p.faces.len() / 80 * 3).sum();
        let max_vertices: usize = symbol
            .parts
            .iter()
            .map(|p| {
                let (id, alpha) = material(p);
                if alpha.is_none() && lib.finishes.contains_key(&id) {
                    (p.faces.len() / 80 * 3).max(p.vertices.len() / 48)
                } else {
                    p.vertices.len() / 48
                }
            })
            .sum();
        ensure_capacity(self.vertices + max_vertices, self.indices + max_indices)?;
        let mut count = 0;
        for part in &symbol.parts {
            let (id, alpha) = material(part);
            if let Instance::Panel(panel) = kind
                && !panel.section
                && panel.inside == panel.outside
                && alpha.is_none()
                && lib.paint(id).is_some()
            {
                *self.panel_paints.entry(id).or_default() += 1;
            }
            let tile = lib
                .finishes
                .get(&id)
                .filter(|_| alpha.is_none())
                .map(|f| f.tile)
                .filter(|&tile| {
                    part.faces.as_chunks::<80>().0.iter().any(|face| {
                        corners(face, tile)
                            .is_some_and(|[a, b, c]| (b - a).perp_dot(c - a).abs() > 1e-10)
                    })
                });
            let (batch, color) = if let Some(alpha) = alpha {
                (
                    self.glass.entry((self.owner, alpha)).or_default(),
                    lib.paint(id).unwrap_or(Srgba::WHITE),
                )
            } else {
                (
                    self.batches
                        .entry((
                            self.owner,
                            plant,
                            tile.map(|_| id),
                            split.map(|_| part.slot),
                        ))
                        .or_default(),
                    lib.color(id),
                )
            };
            let start = batch.positions.len();
            let previous = batch.indices.len();
            batch.append(part, tile, color, |p| {
                let mut q = p - symbol.min;
                for i in 0..3 {
                    q[i] /= symbol.size[i].max(0.00001);
                }
                world(
                    axis.at((1. - q.y) * axis.len, (q.x - 0.5) * w),
                    top + (q.z - 1.) * h,
                )
            });
            if let Instance::Panel(panel) = kind
                && let Some((door, leaf)) = panel.leaf
                && batch.indices.len() > previous
            {
                batch.door_spans.push(LeafSpan {
                    door,
                    leaf,
                    vertices: start..batch.positions.len(),
                });
            }
            // Preserve the placement boundary before batching by material.
            // Consecutive pieces of the same placement form one silhouette.
            if matches!(kind, Instance::Object | Instance::BuiltIn)
                && batch.indices.len() > previous
            {
                if batch.last_placement == Some(self.placed)
                    && let Some(span) = batch.symbol_spans.last_mut()
                {
                    span.vertices.end = batch.positions.len();
                } else {
                    batch.symbol_spans.push(SymbolSpan {
                        vertices: start..batch.positions.len(),
                        built_in: matches!(kind, Instance::BuiltIn),
                    });
                    batch.last_placement = Some(self.placed);
                }
            }
            if batch.indices.len() > previous
                && let Some(at) = fields
            {
                batch.fields.insert(at + 4 * part.slot, id);
            }
            self.vertices += batch.positions.len() - start;
            self.indices += batch.indices.len() - previous;
            count += batch.indices.len() - previous;
        }
        if count > 0
            && matches!(kind, Instance::Object)
            && let Some(owner) = self.owner
        {
            let mut definition = blake3::Hasher::new();
            definition.update(symbol.definition.as_bytes());
            definition.update(materials);
            // Some nested or older symbols have no editable frame.
            for extent in [axis.len, w, h] {
                definition.update(&extent.to_le_bytes());
            }
            self.definitions.insert(owner, definition.finalize());
        }
        if count > 0
            && fields.is_some()
            && unique_placement(d).is_some()
            && let Some(owner) = self.owner
            && let Some(stretch) = crate::interior::Stretch::read(
                transform,
                [
                    symbol.size.x as f64,
                    symbol.size.y as f64,
                    symbol.size.z as f64,
                ],
            )
        {
            self.stretch.insert(owner, stretch);
        }
        self.placed += usize::from(!plant && count > 0);
        (count > 0).then_some(())
    }
    pub fn finish(self, m: &mut CpuModel, index: usize, kind: &str, maps: &mut textures::Textures) {
        self.hardware
            .finish(m, index, "hardware", [110, 106, 98, 255]);
        self.cases
            .finish(m, index, "cabinets", [192, 173, 148, 255]);
        self.fronts.finish(m, index, "fronts", [222, 213, 198, 255]);
        self.tops.finish(m, index, "countertops", [98, 95, 93, 255]);
        if self.plants > 0 {
            report!(
                "  Reconstructed {} of {} plant placements ({} library, {} procedural)",
                self.grown + self.botanical_meshes,
                self.plants,
                self.botanical_meshes,
                self.grown
            );
            self.foliage.finish(m, index, "plants", [255; 4]);
        }
        if self.seen > 0 {
            report!(
                "  Matched {} of {} symbol placements",
                self.placed,
                self.seen
            );
        }
        if self.indices == 0 {
            return;
        }
        let opaque = self
            .batches
            .into_iter()
            .map(|((owner, plant, id, _), batch)| {
                (owner, if plant { "plants" } else { kind }, id, batch, None)
            });
        let glass = self.glass.into_iter().map(|((owner, alpha), batch)| {
            (
                owner,
                if matches!(kind, "lights" | "sconces") {
                    kind
                } else {
                    "glass"
                },
                None,
                batch,
                Some(alpha),
            )
        });
        let opaque_material = m.materials.len();
        m.materials.push(CpuMaterial {
            albedo: Srgba::WHITE,
            metallic: 0.,
            roughness: 0.75,
            ..Default::default()
        });
        for (owner, kind, id, batch, alpha) in opaque.chain(glass) {
            if batch.indices.is_empty() {
                continue;
            }
            if let Some(original) = batch.original_bounds {
                maps.original_bounds.insert(m.geometries.len(), original);
            }
            let primitive = Primitive {
                name: format!("{index}/{kind}"),
                transformation: Mat4::identity(),
                animations: vec![],
                material_index: Some(if let Some(alpha) = alpha {
                    m.materials.push(CpuMaterial {
                        albedo: if alpha > 128 {
                            Srgba::new(215, 211, 204, alpha)
                        } else {
                            Srgba::new(156, 190, 208, alpha)
                        },
                        metallic: 0.,
                        roughness: 0.5,
                        ..Default::default()
                    });
                    m.materials.len() - 1
                } else {
                    opaque_material
                }),
                geometry: CpuGeometry::Triangles(CpuMesh {
                    positions: Positions::F32(batch.positions),
                    colors: Some(batch.colors),
                    uvs: id.map(|_| batch.uvs),
                    indices: Indices::U32(batch.indices),
                    ..Default::default()
                }),
            };
            if let Some(id) = id {
                maps.symbols.push((
                    id,
                    primitive,
                    owner,
                    batch.fields,
                    batch.door_spans,
                    batch.symbol_spans,
                ));
            } else {
                if !batch.symbol_spans.is_empty() {
                    maps.symbol_spans
                        .insert(m.geometries.len(), batch.symbol_spans);
                }
                if !batch.door_spans.is_empty() {
                    maps.door_spans.insert(m.geometries.len(), batch.door_spans);
                }
                if let Some(owner) = owner {
                    if !batch.fields.is_empty() {
                        maps.fields.insert(m.geometries.len(), batch.fields);
                    }
                    maps.owners.insert(m.geometries.len(), owner);
                }
                m.geometries.push(primitive);
            }
        }
    }
}
fn ensure_capacity(vertices: usize, indices: usize) -> Option<()> {
    (vertices <= 5_000_000 && indices <= 24_000_000).then_some(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn instance_labels_require_the_whole_table() {
        let names = b"\x02\0\0\0\x04\0\0\0Main\0\x04\0\0\0Trim\0";
        assert_eq!(super::slot_labels(names, 2).unwrap(), ["Main", "Trim"]);
        assert!(super::slot_labels(names, 1).is_none());
        for i in 0..names.len() {
            assert!(super::slot_labels(&names[..i], 2).is_none());
        }
        let mut bad = *names;
        bad[12] = 1;
        assert!(super::slot_labels(&bad, 2).is_none());
    }

    use super::*;

    #[test]
    fn symbol_name_is_counted_bounded_and_unambiguous() {
        let make = |s: &[u8]| {
            let mut r = vec![0; 20];
            for value in [b"maker".as_slice(), s] {
                r.extend((value.len() as u32).to_le_bytes());
                r.extend(value);
                r.push(0);
            }
            let n = r.len() as u32;
            r[..4].copy_from_slice(&n.to_le_bytes());
            [b"\xcd\xab\x72\0".as_slice(), &r].concat()
        };
        let data = make("Café Chair".as_bytes());
        assert_eq!(symbol_name(&data), Some("Café Chair"));
        assert_eq!(symbol_name(&[data.as_slice(), &data].concat()), None);
        let mut short = data.clone();
        let n = (short.len() - 5) as u32;
        short[4..8].copy_from_slice(&n.to_le_bytes());
        assert_eq!(symbol_name(&short), None);
        for bad in [b" ".as_slice(), b"A\0B", b"bad\xff", &[b'a'; 257]] {
            assert_eq!(symbol_name(&make(bad)), None);
        }
    }

    #[test]
    fn signed_door_slots_use_the_project_palette() {
        let mut header = vec![0; 74];
        header[0] = 35;
        for i in [1, 2, 29, 30, 33] {
            header[2 * i..2 * i + 2].fill(255);
        }
        header[10..12].copy_from_slice(&442u16.to_le_bytes());
        header[44] = 79;
        header[72] = 45;
        assert!(DoorPalette::read(&header).is_none());
        header.extend(b"\xcd\xab\x09\0");
        let palette = DoorPalette::read(&header).unwrap();
        let panel = doors::Panel {
            leaf: None,
            line: Line {
                origin: Vec2::zero(),
                dir: Vec2::unit_x(),
                len: 36.,
            },
            depth: 1.75,
            low: 0.,
            high: 84.,
            section: false,
            inside: 9,
            outside: 8,
        };
        for (raw, expected) in [(-5i32, 442), (-22, 79), (-36, 45), (5, 5), (220, 220)] {
            assert_eq!(palette.resolve(raw as u32 as usize, panel), expected);
        }
        header[58] = 0;
        assert!(DoorPalette::read(&header).is_none());
        assert_eq!(
            DoorPalette::default().resolve((-5i32) as u32 as usize, panel),
            8
        );
    }

    #[test]
    fn hardware_is_measured_from_the_back_of_the_whole_symbol() {
        let mut vertices = [0; 96];
        vertices[8..16].copy_from_slice(&(-0.75f64).to_le_bytes());
        let symbol = Symbol {
            definition: blake3::hash(&vertices),
            parts: vec![Part {
                vertices: &vertices,
                faces: &[],
                slot: 1,
            }],
            slots: b"\x02\0\0\0\x04\0\0\0Main\0\x08\0\0\0Hardware\0",
            min: vec3(0., -1.5, 0.),
            size: vec3(1., 1.5, 1.),
        };
        assert_eq!(symbol.hardware_fraction(), Some(0.5));
    }

    #[test]
    fn blind_scale_centers_hardware_and_clears_projecting_trim() {
        let axis = Line {
            origin: vec2(0., 0.),
            dir: vec2(-1., 0.),
            len: 0.75,
        };
        let fit = |x: f64, reveal: f32| {
            let mut data = vec![];
            for v in [20f64, 1., 30., x, 1.5, 1.9] {
                data.extend(v.to_le_bytes());
            }
            mount_blind(
                axis,
                vec2(30., 60.),
                80.,
                BlindFit { rail: 1., reveal },
                vec3(20., 1., 30.),
                Some(0.5),
                &data,
            )
            .unwrap()
        };
        let (line, w, h, top) = fit(1.4, 0.);
        assert_eq!((line.len, w, h, top), (1.5, 28., 57., 78.5));
        assert_eq!(line.origin, vec2(-0.0625, 0.));
        assert_eq!(fit(1.4, 2.).0.origin, vec2(0.75, 0.));
        assert_eq!(fit(1.4, 0.5).0.origin, vec2(0.4375, 0.));
        assert_eq!(fit(1.55, 2.).0.origin, vec2(-0.8125, 0.));
        assert_eq!(fit(f64::NAN, 0.).2, 58.);
    }

    #[test]
    fn plant_and_blind_need_matching_slots_and_keep_distinct_layers() {
        let mut vertices = [0; 144];
        vertices[48..56].copy_from_slice(&6f64.to_le_bytes());
        vertices[104..112].copy_from_slice(&8f64.to_le_bytes());
        vertices[112..120].copy_from_slice(&15f64.to_le_bytes());
        let mut face = [0; 80];
        face[4] = 1;
        face[8] = 2;
        let slots = b"\x01\0\0\0\x04\0\0\0part\0";
        let mut library = Library {
            mesh_key_distance: None,
            meshes: BTreeMap::from([(
                0,
                Symbol {
                    definition: blake3::hash(&vertices),
                    parts: vec![Part {
                        vertices: &vertices,
                        faces: &face,
                        slot: 0,
                    }],
                    slots,
                    min: Vec3::zero(),
                    size: vec3(6., 8., 15.),
                },
            )]),
            window_default: Default::default(),
            door_defaults: vec![],
            glazing: HashMap::new(),
            palette: DoorPalette::default(),
            colors: HashMap::from([(733, Srgba::RED)]),
            finishes: BTreeMap::new(),
        };
        let mut spec = vec![];
        for v in [0.5f64, 6., 8., 15.] {
            spec.extend(v.to_le_bytes());
        }
        spec.resize(8 + 123, 0);
        spec.extend(1u32.to_le_bytes());
        spec.extend(733u32.to_le_bytes());
        spec.extend(slots);
        let position = (
            Line {
                origin: vec2(4., 3.),
                dir: vec2(0., 1.),
                len: 16.,
            },
            12.,
            30.,
            40.,
        );
        let mut inside = Interior::default();
        inside
            .instance(&spec, &library, position, Instance::Plant)
            .unwrap();
        let batch = &inside.batches[&(None, true, None, None)];
        assert_eq!(batch.colors, [Srgba::RED; 3]);
        assert_eq!(batch.positions[0], world(vec2(10., 19.), 10.));
        assert_eq!(batch.positions[2], world(vec2(10., 3.), 40.));
        let mut covering = b"\xcd\xab\x72\0".to_vec();
        covering.extend((spec.len() as u32 + 4).to_le_bytes());
        covering.extend(&spec);
        inside.blind(
            &covering,
            &library,
            position.0,
            14.,
            [9., 41.],
            BlindFit {
                rail: 1.,
                reveal: 0.,
            },
        );
        let blind = &inside.batches[&(None, false, None, None)];
        // The blind keeps the source depth of 8 rather than the axis length of 16.
        assert_eq!(blind.positions[0], world(vec2(10., 11.0625), 10.));
        assert_eq!(blind.positions[2], world(vec2(10., 3.0625), 40.));
        assert_eq!(blind.colors, [Srgba::RED; 3]);
        covering[8 + 8 + 123 + 8 + 8] = b'x';
        inside.blind(
            &covering,
            &library,
            position.0,
            14.,
            [9., 41.],
            BlindFit {
                rail: 1.,
                reveal: 0.,
            },
        );
        assert_eq!(inside.batches[&(None, false, None, None)].indices.len(), 3);
        spec[8 + 123 + 8 + 8] = b'x';
        assert!(
            inside
                .instance(&spec, &library, position, Instance::Plant)
                .is_none()
        );
        assert_eq!(inside.indices, 6);

        // A missing key must not silently select an equally sized mesh.
        spec[8 + 123 + 8 + 8] = b'p';
        let mesh = library.meshes.remove(&0).unwrap();
        library.meshes.insert(417, mesh);
        for distance in [119, 191] {
            library.mesh_key_distance = Some(distance);
            let mut keyed = vec![0; distance - 8];
            keyed.extend(&spec);
            let mut scene = Interior::default();
            assert!(
                scene
                    .instance(&keyed, &library, position, Instance::Plant)
                    .is_none()
            );
            keyed[..4].copy_from_slice(&417u32.to_le_bytes());
            scene
                .instance(&keyed, &library, position, Instance::Plant)
                .unwrap();
            assert_eq!(scene.indices, 3);
            keyed[distance..distance + 8].copy_from_slice(&10f64.to_le_bytes());
            assert!(
                scene
                    .instance(&keyed, &library, position, Instance::Plant)
                    .is_none()
            );
        }
    }

    #[test]
    fn split_only_uv_seams_and_ignore_invalid_faces() {
        let mut faces = vec![];
        for (ids, u0) in [([0u32, 1, 2], 0.), ([0, 1, 2], 24.), ([0, 1, 8], 36.)] {
            let mut face = [0; 80];
            for (i, id) in ids.into_iter().enumerate() {
                face[4 * i..4 * i + 4].copy_from_slice(&id.to_le_bytes());
            }
            for (i, v) in [u0, 0., 24., 0., 0., -6f64].into_iter().enumerate() {
                face[24 + i * 8..32 + i * 8].copy_from_slice(&v.to_le_bytes());
            }
            faces.extend(face);
        }
        let part = Part {
            vertices: &[0; 144],
            faces: &faces,
            slot: 0,
        };
        let mut mesh = MeshBatch::default();
        mesh.append(&part, Some(vec2(24., 12.) * 0.0254), Srgba::WHITE, |p| p);
        assert_eq!(mesh.indices, [0, 1, 2, 3, 1, 2]);
        assert_eq!(
            mesh.uvs,
            [vec2(0., 0.), vec2(1., 0.), vec2(0., -0.5), vec2(1., 0.)]
        );
        assert_eq!(mesh.positions.len(), mesh.uvs.len());
        assert!(corners(&faces[..50], vec2(1., 1.)).is_none());
    }
}
