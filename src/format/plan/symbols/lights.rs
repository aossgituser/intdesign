//! Ceiling- and wall-mounted electrical objects use a different placement from furniture.
//! The later emitter coordinates may be stale after copying an object.
mod links;
mod strip;
use super::support::{Kind, Support, contact};
use super::*;
use crate::interior::Light;

// Switches and outlets have a zero-length source table. The two counted
// descriptor fields after that table also anchor lamps without a 3D mesh.
pub(in crate::plan) fn electrical(
    r: Data,
    version: Revision,
    floor: usize,
    fixture: usize,
) -> Option<crate::interior::Electrical> {
    let stride = match version {
        Revision::X17 => 261,
        Revision::X18 => 545,
        Revision::Legacy => return None,
    };
    let mut candidates = (14..r.len().saturating_sub(71)).filter_map(|p| {
        if r[p - 2..p] != [1, 0] && r[p - 6..p - 4] != [1, 1] {
            return None;
        }
        let count = u(r, p + 40);
        if count > 128 {
            return None;
        }
        let end = p + 44 + count * stride;
        if r.get(end) != Some(&1) {
            return None;
        }
        let center = point(r, p);
        if !(center.magnitude() < 1e6 && f(r, p + 28).abs() < 1000.) {
            return None;
        }
        let name = descriptor_name(r.get(end + 17..)?)?;
        let at = world(center, 0.);
        Some(crate::interior::Electrical {
            floor,
            fixture,
            name: name.to_owned(),
            center: [at.x, at.z],
            sources: count,
        })
    });
    let result = candidates.next()?;
    candidates.next().is_none().then_some(result)
}
#[derive(Default)]
pub(in crate::plan) struct Lights<'a> {
    pub(in crate::plan) links: links::Links<'a>,
    levels: BTreeMap<usize, f32>,
    records: BTreeMap<usize, Vec<Data<'a>>>,
    ceilings: BTreeMap<usize, Vec<[Vec3; 3]>>,
    split: BTreeMap<usize, Vec<[Vec3; 3]>>,
    supports: BTreeMap<usize, Vec<Support>>,
    mounts: BTreeMap<usize, roof::Mounts>,
    finished_soffits: BTreeMap<usize, Vec<[Vec3; 3]>>,
    soffits: BTreeMap<usize, Vec<[Vec3; 3]>>,
}
#[derive(Debug)]
struct Mount {
    start: usize,
    center: Vec2,
    dir: Vec2,
}

fn mount(record: Data) -> Option<Mount> {
    // First source has a unit direction, scale and trailing 1. Electrical
    // records can have a variable description and optional wall information.
    let mut candidates =
        memmem::find_iter(record, &const { 1f64.to_le_bytes() }).filter_map(|end| {
            let p = end.checked_sub(552)?;
            if p < 6 || (record[p - 2..p] != [1, 0] && record[p - 6..p - 4] != [1, 1]) {
                return None;
            }
            let d = &record[p..];
            let center = point(d, 0);
            let angle = f(d, 28);
            let dir = point(d, 446);
            if !((1..=128).contains(&u(d, 40))
                && center.magnitude() < 1e6
                && angle.abs() < 1000.
                && (dir.magnitude() - 1.).abs() < 0.001
                && (f(d, 462) - 1.).abs() < 0.001)
            {
                return None;
            }
            Some(Mount {
                start: p,
                center,
                dir: vec2(angle.cos(), angle.sin()),
            })
        });
    let result = candidates.next()?;
    candidates.next().is_none().then_some(result)
}

// Position fields are local to the fixture. Repeated absolute XY pairs
// can describe a different instance. Accept only complete source tables.
fn sources(
    d: Data,
    axis: Line,
    top: f32,
    floor: usize,
    fixture: usize,
    file_start: usize,
) -> Option<Vec<Light>> {
    let count = u(d, 40);
    if !(1..=128).contains(&count) {
        return None;
    }
    let name = d.get((count - 1) * 545 + 606..).and_then(descriptor_name);
    (0..count)
        .map(|bulb| {
            let s = d.get(bulb * 545..bulb * 545 + 560)?;
            let float = |at| f32::from_le_bytes(s[at..at + 4].try_into().unwrap());
            let lumens = float(495);
            let offset = xyz(&s[528..]);
            if dimension(s, 552) != 1.
                || !(0.0..=1_000_000.).contains(&lumens)
                || !(offset.magnitude() < 2000.
                    && (point(s, 446).magnitude() - 1.).abs() < 0.001
                    && (f(s, 462) - 1.).abs() < 0.001)
            {
                return None;
            }
            let cone = match s[470] {
                1 => None,
                2 if (0.1..90.).contains(&float(483)) && float(491) == 0. => Some(float(483)),
                _ => return None,
            };
            let p = world(axis.at(-offset.y, offset.x), top + offset.z);
            Some(Light {
                floor,
                wall: false,
                fixture,
                bulb,
                name: name.map(str::to_owned),
                position: [p.x, p.y, p.z],
                ceiling: top * 0.0254,
                lumens,
                cone,
                drop_off: cone.and_then(|_| (0.0..=100.).contains(&float(487)).then(|| float(487))),
                field: (s.as_ptr() as usize).checked_sub(file_start)? + 495,
            })
        })
        .collect()
}

fn ceiling(faces: &[[Vec3; 3]], center: Vec2) -> Option<(f32, Vec2)> {
    let (h, slope, _) = ceiling_hit(faces, center)?;
    Some((h, slope))
}

fn ceiling_hit(faces: &[[Vec3; 3]], center: Vec2) -> Option<(f32, Vec2, usize)> {
    let q = world(center, 0.);
    let delta = |a: Vec3| vec2(a.x - q.x, a.z - q.z);
    faces
        .iter()
        .enumerate()
        .filter_map(|(i, face)| {
            let [a, b, c] = face.map(delta);
            let area = (b - a).perp_dot(c - a);
            if area.abs() < 1e-9 {
                return None;
            }
            let within = [a.perp_dot(b), b.perp_dot(c), c.perp_dot(a)]
                .iter()
                .all(|v| v / area >= -0.0001);
            if !within {
                return None;
            }
            let ab = b - a;
            let ac = c - a;
            let dh = face[1].y - face[0].y;
            let dk = face[2].y - face[0].y;
            let gradient = vec2(dh * ac.y - dk * ab.y, dk * ab.x - dh * ac.x) / area;
            if gradient.magnitude() > 4. {
                return None;
            }
            let z = (face[0].y - gradient.dot(a)) / 0.0254;
            Some((z, vec2(gradient.x, -gradient.y), i))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
}

impl<'a> Lights<'a> {
    pub(in crate::plan) fn add(&mut self, floor: usize, z: f32, record: Data<'a>) {
        self.levels.insert(floor, z);
        self.records.entry(floor).or_default().push(record);
    }
    pub(in crate::plan) fn split_surface(&mut self, floor: usize, triangles: &[Vec3]) {
        self.split
            .insert(floor, triangles.as_chunks::<3>().0.to_vec());
    }
    pub(in crate::plan) fn support(&mut self, floor: usize, r: Data, furniture: bool) {
        if let Some(s) = Support::read(r, furniture) {
            self.supports.entry(floor).or_default().push(s);
        }
    }
    pub(in crate::plan) fn cabinet(
        &mut self,
        floor: usize,
        r: Data,
        inside: &mut Interior,
        lib: &Library,
        version: Revision,
    ) {
        let sizes = |i: &Interior| [i.cases.0.len(), i.fronts.0.len(), i.hardware.0.len()];
        let start = sizes(inside);
        inside.cabinet(r, lib, version);
        if version == Revision::X18
            && let Some(mut s) = Support::read(r, false)
        {
            s.capture(start, sizes(inside));
            self.supports.entry(floor).or_default().push(s);
        }
    }
    pub(in crate::plan) fn roof_mounts(
        &mut self,
        floor: usize,
        mounts: roof::Mounts,
        level: &split::Level,
        maps: &mut textures::Textures,
    ) {
        if let Some(&datum) = self.levels.get(&floor)
            && let Some(items) = self.supports.get_mut(&floor)
            && let Some(rise) = level.rise(None)
        {
            support::align(items, datum, rise, mounts.seams(rise), floor, maps);
        }
        self.mounts.insert(floor, mounts);
    }

    pub(in crate::plan) fn surface(&mut self, floor: usize, triangles: &[Vec3]) {
        if self.records.contains_key(&floor) {
            self.ceilings
                .entry(floor)
                .or_default()
                .extend_from_slice(triangles.as_chunks::<3>().0);
        }
    }
    pub(in crate::plan) fn finished_soffit(&mut self, floor: usize, triangles: &[Vec3]) {
        self.finished_soffits
            .insert(floor, triangles.as_chunks::<3>().0.to_vec());
    }
    pub(in crate::plan) fn soffit(&mut self, floor: usize, triangles: &[Vec3]) {
        if self.records.contains_key(&floor) {
            self.soffits
                .insert(floor, triangles.as_chunks::<3>().0.to_vec());
        }
    }
    fn overhead(
        &self,
        floor: usize,
        center: Vec2,
        dir: Vec2,
        drop: usize,
        finishes: &BTreeMap<usize, finishes::Level>,
    ) -> Option<Placement> {
        let (top, slope, finished, pitched_mount) = self
            .ceilings
            .range(floor..=floor.saturating_add(1))
            .find_map(|(level, faces)| {
                let (top, slope) = ceiling(faces, center)?;
                let depth = finishes.get(level).and_then(|f| f.ceiling()).unwrap_or(0.);
                let local = self
                    .split
                    .get(level)
                    .and_then(|faces| ceiling(faces, center))
                    .map_or(top, |p| p.0);
                // A stair opening can leave a mount without a triangle
                // on its own storey. Require the room's explicit height
                // to occur on another slab on the same storey.
                if *level != floor
                    && let Some(room) = finishes.get(&floor)
                    && let Some(height) = room.split.explicit(center)
                    && self.ceilings.get(&floor).is_some_and(|faces| {
                        faces
                            .iter()
                            .any(|tri| tri.iter().all(|v| (v.y / 0.0254 - height).abs() < 0.001))
                    })
                {
                    return Some((top, slope, height - room.ceiling().unwrap_or(0.), None));
                }
                Some((top, slope, local - depth, None))
            })
            .or_else(|| {
                let (h, s, triangle) = ceiling_hit(self.soffits.get(&floor)?, center)?;
                if s.magnitude() > 0.001
                    && (1..=240 * 16).contains(&drop)
                    && let Some(delta) =
                        self.mounts.get(&floor).and_then(|m| m.correction(triangle))
                    && let Some(room) = finishes.get(&floor)
                    && let Some(rise) = room.split.rise(Some(center))
                    && let Some(finish) = room.ceiling()
                {
                    let underside = h + delta + rise - finish * (1. + s.magnitude2()).sqrt();
                    return Some((h, s, h, Some(underside + ceiling_adjustment(0., drop))));
                }
                let finished = self
                    .finished_soffits
                    .get(&floor)
                    .and_then(|faces| ceiling(faces, center))
                    .map_or(h, |v| v.0);
                Some((h, s, finished, None))
            })?;
        let soffit = self
            .supports
            .get(&floor)
            .and_then(|items| contact(items, Kind::Soffit, center, finished));
        let adjusted = if soffit.is_none() && slope.magnitude() > 0.001 {
            pitched_mount.unwrap_or(finished)
        } else {
            soffit.unwrap_or(finished) + ceiling_adjustment(0., drop)
        };
        Some(Placement {
            dir,
            origin: center,
            top,
            slope,
            shift: adjusted - top,
            advance: 0.,
            reverse: false,
            flatten: soffit.is_some(),
        })
    }
    pub(in crate::plan) fn finish(
        &self,
        project: &mut Project,
        lib: &Library,
        file_start: usize,
        finishes: &BTreeMap<usize, finishes::Level>,
    ) {
        let mut maps = textures::Textures::default();
        if lib.mesh_key_distance != Some(191) {
            return;
        }
        for (&floor, records) in &self.records {
            let mut inside = Interior::default();
            let mut placed = 0;
            for (index, record) in records.iter().enumerate() {
                if let Some((table, axis, top)) = fixture(
                    &mut inside,
                    lib,
                    record,
                    Mode::Ceiling,
                    |center, dir, drop, _, _| self.overhead(floor, center, dir, drop, finishes),
                ) {
                    if let Some(resolved) = sources(table, axis, top, floor, index, file_start) {
                        project.interior.lights.extend(resolved);
                    }
                    placed += 1;
                }
            }
            if placed > 0 {
                report!(
                    "  Floor {floor} • {placed} ceiling fixtures from {} electrical records",
                    records.len()
                );
                inside.finish(&mut project.model, floor, "lights", &mut maps);
            }
        }
        project
            .interior
            .original_bounds
            .extend(maps.original_bounds);
    }

    pub(in crate::plan) fn wall_fixtures(
        &self,
        project: &mut Project,
        lib: &Library,
        file_start: usize,
        extra: bool,
    ) {
        if lib.mesh_key_distance != Some(191) {
            return;
        }
        let mut maps = textures::Textures::default();
        for (&floor, records) in &self.records {
            let Some(level) = project.floors.iter().find(|f| f.index == floor) else {
                continue;
            };
            let z = self.levels[&floor];
            let mut inside = Interior::default();
            let mut placed = 0;
            for (index, r) in records.iter().enumerate() {
                let Some((table, axis, h)) = fixture(
                    &mut inside,
                    lib,
                    r,
                    Mode::Wall,
                    |center, dir, raw, offset, _| {
                        let primary = wall_origin(&level.walls, center, dir);
                        if extra == primary.is_some() {
                            return None;
                        }
                        let (base, dir, advance) = if let Some((index, base)) = primary {
                            (base, dir, profile_extension(&level.walls[index]))
                        } else {
                            let (face, normal) = secondary_wall(&level.walls, center, dir, offset)?;
                            (face, normal, 0.)
                        };
                        let height = raw as f32 / 16.;
                        if !(6.0..=240.).contains(&height) {
                            return None;
                        }
                        let host = primary.map(|(idx, _)| &level.walls[idx]);
                        let linked = primary.and_then(|(idx, _)| {
                            let [x, y] = level.walls[idx].direction;
                            self.links
                                .reverse(floor, idx, r, vec2(x as f32, y as f32), dir)
                        });
                        // Probe the deck on the actual mounting side. Preserve the
                        // stored heading and original face for saved mesh bounds.
                        let mut reverse = linked.unwrap_or(false);
                        let probe = base + dir * (advance + 1.);
                        let probe = if reverse { center * 2. - probe } else { probe };
                        let mut deck = local_deck(&project.decks, floor, probe).unwrap_or(z);
                        // Without an attachment, retain the split-level fallback.
                        if linked.is_none()
                            && let Some(host) = host
                            && let Some(limit) = host
                                .profiles
                                .iter()
                                .flat_map(|p| p.heights)
                                .filter(|h| h.is_finite())
                                .max_by(f64::total_cmp)
                            && deck + height > limit as f32
                            && let Some(other) =
                                local_deck(&project.decks, floor, center * 2. - probe)
                            && other + height <= limit as f32
                        {
                            deck = other;
                            reverse = true;
                        }
                        Some(Placement {
                            dir,
                            origin: base,
                            top: z + height,
                            shift: deck - z,
                            advance,
                            reverse,
                            flatten: false,
                            slope: Vec2::zero(),
                        })
                    },
                ) else {
                    continue;
                };
                placed += 1;
                if let Some(mut lamps) = sources(table, axis, h, floor, index, file_start) {
                    for s in &mut lamps {
                        s.wall = true;
                        s.ceiling = (z + 96.) * 0.0254;
                    }
                    project.interior.lights.extend(lamps);
                }
            }
            if placed > 0 {
                report!("  Floor {floor} • {placed} wall fixtures");
                inside.finish(&mut project.model, floor, "sconces", &mut maps);
            }
        }
        project
            .interior
            .original_bounds
            .extend(maps.original_bounds);
    }
    // Append previously unsupported fixtures after all established batches.
    pub(in crate::plan) fn additional(
        &self,
        project: &mut Project,
        lib: &Library,
        file_start: usize,
    ) {
        if lib.mesh_key_distance != Some(191) {
            return;
        }
        for (&floor, records) in &self.records {
            let mut inside = Interior::default();
            let mut placed = 0;
            for (index, r) in records.iter().enumerate() {
                let Some((table, axis, z)) = fixture(
                    &mut inside,
                    lib,
                    r,
                    Mode::Supported,
                    |center, dir, raw, _, kind| {
                        if raw != 0 {
                            return None;
                        }
                        let deck = local_deck(&project.decks, floor, center)?;
                        let top = match kind {
                            Attachment::Standing => deck,
                            Attachment::Table => {
                                contact(self.supports.get(&floor)?, Kind::Furniture, center, deck)?
                            }
                            Attachment::Under => {
                                contact(self.supports.get(&floor)?, Kind::Cabinet, center, deck)?
                            }
                            _ => return None,
                        };
                        Some(Placement {
                            dir,
                            origin: center,
                            top,
                            slope: Vec2::zero(),
                            advance: 0.,
                            reverse: false,
                            flatten: false,
                            shift: 0.,
                        })
                    },
                ) else {
                    continue;
                };
                if let Some(mut lamps) = sources(table, axis, z, floor, index, file_start) {
                    // The renderer uses this elevation to fade between storeys.
                    // A lamp's contact height can be below eye level.
                    let limit = self
                        .split
                        .get(&floor)
                        .or_else(|| self.ceilings.get(&floor))
                        .and_then(|faces| ceiling(faces, axis.origin))
                        .map_or(self.levels[&floor] + 96., |v| v.0);
                    for lamp in &mut lamps {
                        lamp.ceiling = limit * 0.0254;
                    }
                    project.interior.lights.extend(lamps);
                }
                placed += 1;
            }
            if placed > 0 {
                let mut maps = textures::Textures::default();
                inside.finish(&mut project.model, floor, "lights", &mut maps);
                project
                    .interior
                    .original_bounds
                    .extend(maps.original_bounds);
            }
        }
    }
}

// Wall mounts reference the structural deck on the fixture side of the
// wall. A split level can have several decks on the same numbered floor.
fn local_deck(decks: &[Deck], floor: usize, at: Vec2) -> Option<f32> {
    let mut heights = decks
        .iter()
        .filter(|d| {
            d.floor == floor
                && d.triangles.iter().any(|tri| {
                    let [a, b, c] = tri.map(|[x, y]| vec2(x, y) - at);
                    let area = (b - a).perp_dot(c - a);
                    area.abs() > 1e-5
                        && [a.perp_dot(b), b.perp_dot(c), c.perp_dot(a)]
                            .iter()
                            .all(|v| v / area >= -0.0001)
                })
        })
        .map(|d| d.height);
    let h = heights.next()?;
    heights.all(|other| other == h).then_some(h)
}

// Use the rendered face of a unique straight wall. The stored absolute
// emitter coordinates can belong to the lamp that was copied.
fn wall_origin(walls: &[crate::model::Wall], center: Vec2, dir: Vec2) -> Option<(usize, Vec2)> {
    let mut hits = walls.iter().enumerate().filter_map(|(idx, wall)| {
        let tangent = vec2(wall.direction[0] as f32, wall.direction[1] as f32);
        let delta = center - vec2(wall.origin[0] as f32, wall.origin[1] as f32);
        if tangent.dot(dir).abs() > 0.001
            || delta.perp_dot(tangent).abs() > 0.025
            || !(0.0..=wall.length as f32).contains(&delta.dot(tangent))
        {
            return None;
        }
        Some((idx, center + dir * (wall.depth as f32 * 0.5)))
    });
    let result = hits.next()?;
    hits.next().is_none().then_some(result)
}

// The wall renderer limits thickness to 12 inches. A wide host can
// still have a measured half-width in its first profile.
fn profile_extension(w: &crate::model::Wall) -> f32 {
    if let Some(depth) = wall_layers::return_depth(w) {
        return ((depth - w.depth) * 0.5) as f32;
    }
    if w.depth != 12. {
        return 0.;
    }
    let mut starts = w.profiles.iter().map(|s| -s.along[0] as f32);
    let Some(mut half) = starts.next() else {
        return 0.;
    };
    if half > 12. {
        let Some(second) = starts.next() else {
            return 0.;
        };
        if starts.next() != Some(second) {
            return 0.;
        }
        half = second;
    }
    if (6.0..=12.).contains(&half) {
        half - 6.
    } else {
        0.
    }
}

// A shifted anchor can carry its transverse distance at P+16. Some
// centred mounts point along the wall in reverse file order. Require a
// unique wide host and agreement between the first two profile starts.
fn secondary_wall(
    walls: &[crate::model::Wall],
    center: Vec2,
    dir: Vec2,
    offset: f32,
) -> Option<(Vec2, Vec2)> {
    let mut hits = walls.iter().filter_map(|w| {
        let t = vec2(w.direction[0] as f32, w.direction[1] as f32);
        let delta = center - vec2(w.origin[0] as f32, w.origin[1] as f32);
        let half = -w.profiles.first()?.along[0] as f32;
        if !(6.0..=12.).contains(&half)
            || (-w.profiles.get(1)?.along[0] as f32 - half).abs() > 0.01
            || !(0.0..=w.length as f32).contains(&delta.dot(t))
        {
            return None;
        }
        let normal = if (0.025..=2.).contains(&offset)
            && t.dot(dir).abs() < 0.001
            && (delta.dot(dir) - offset).abs() < 0.025
        {
            dir
        } else if offset == 0. && (t + dir).magnitude() < 0.001 && delta.perp_dot(t).abs() < 0.025 {
            vec2(t.y, -t.x)
        } else {
            return None;
        };
        Some((center + normal * half, normal))
    });
    let hit = hits.next()?;
    hits.next().is_none().then_some(hit)
}

// A ceiling mount uses a downward offset in sixteenths of an inch.
// Do not interpret sentinel values or implausibly large drops.
fn ceiling_adjustment(finish: f32, drop: usize) -> f32 {
    -finish
        - if drop <= 240 * 16 {
            drop as f32 / 16.
        } else {
            0.
        }
}

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Ceiling,
    Wall,
    Supported,
}
#[derive(Clone, Copy, PartialEq)]
enum Attachment {
    Ceiling,
    Wall,
    Standing,
    Table,
    Under,
}
fn attachment(flags: &[u8]) -> Option<Attachment> {
    match flags {
        [0x80 | 0x81, 0x80, 2, 2] => Some(Attachment::Under),
        [0x82 | 0x83, 0x90, 2, 0] => Some(Attachment::Table),
        [0x85, 0, 2, 0] => Some(Attachment::Standing),
        [v, ..] if v & 0x18 == 8 => Some(Attachment::Ceiling),
        [v, ..] if v & 0x18 == 16 => Some(Attachment::Wall),
        _ => None,
    }
}
struct Placement {
    dir: Vec2,
    origin: Vec2,
    top: f32,
    slope: Vec2,
    shift: f32,
    advance: f32,
    reverse: bool,
    flatten: bool,
}
fn fixture<'a>(
    inside: &mut Interior,
    lib: &Library,
    r: Data<'a>,
    mode: Mode,
    place: impl FnOnce(Vec2, Vec2, usize, f32, Attachment) -> Option<Placement>,
) -> Option<(Data<'a>, Line, f32)> {
    let mut specs = memmem::find_iter(r, &const { 0.5f64.to_le_bytes() }).filter_map(|at| {
        let i = at + 8;
        let d = r.get(i..)?;
        let kind = attachment(r.get(i.checked_sub(240)?..i - 236)?)?;
        if mode
            != match kind {
                Attachment::Ceiling => Mode::Ceiling,
                Attachment::Wall => Mode::Wall,
                _ => Mode::Supported,
            }
        {
            return None;
        }
        let mesh = lib.meshes.get(&u(r, i - 191))?;
        let size = xyz(d);
        let scale = xyz(d.get(24..)?);
        if !((mesh.size - size).magnitude() < 0.06
            && [scale.x, scale.y, scale.z]
                .iter()
                .all(|s| *s > 0. && *s <= 100.))
        {
            return None;
        }
        let mut tail = d.get(123..)?;
        let ids = array(&mut tail, 4)?;
        if ids.is_empty()
            || !tail.starts_with(mesh.slots)
            || u(tail, 0) != ids.len() / 4
            || mesh.parts.iter().any(|p| p.slot >= ids.len() / 4)
        {
            return None;
        }
        Some((
            i,
            kind,
            mesh,
            ids,
            vec3(size.x * scale.x, size.y * scale.y, size.z * scale.z),
        ))
    });
    let (i, kind, mesh, ids, size) = specs.next()?;
    if specs.next().is_some()
        || ![size.x, size.y, size.z]
            .iter()
            .all(|s| (0.001..2000.).contains(s))
    {
        return None;
    }
    let Mount { start, center, dir } = mount(&r[..i - 191])?;
    let Placement {
        dir,
        origin,
        top,
        slope: gradient,
        shift,
        advance,
        reverse,
        flatten,
    } = place(center, dir, u(r, start + 24), f(r, start + 16), kind)?;
    let strip = if kind == Attachment::Under {
        strip::Strip::read(&r[i..], mesh.min, mesh.size, r[i - 240] == 0x81)
    } else {
        None
    };
    let wall = kind == Attachment::Wall;
    let axis = Line {
        origin,
        dir,
        len: size.y,
    };
    let vertices: usize = mesh.parts.iter().map(|p| p.vertices.len() / 48).sum();
    let indices: usize = mesh.parts.iter().map(|p| p.faces.len() / 80 * 3).sum();
    ensure_capacity(inside.vertices + vertices, inside.indices + indices)?;
    let mut added = 0;
    for part in &mesh.parts {
        let id = u(ids, part.slot * 4);
        let batch = if let Some(&alpha) = lib.glazing.get(&id) {
            inside.glass.entry((None, alpha)).or_default()
        } else {
            inside.batches.entry((None, false, None, None)).or_default()
        };
        let previous = batch.indices.len();
        let first = batch.positions.len();
        batch.append(part, None, lib.color(id), |v| {
            let p = v - mesh.min;
            let x = (p.x / mesh.size.x.max(0.00001) - 0.5) * size.x;
            let y = (0.5 - p.y / mesh.size.y.max(0.00001)) * size.y;
            let z = (p.z / mesh.size.z.max(0.00001) - 1.) * size.z;
            // The wall insert is at the back, vertically centred on the mount.
            let (y, z) = if wall {
                (y + size.y * 0.5, z + size.z * 0.5)
            } else if matches!(kind, Attachment::Standing | Attachment::Table) {
                (y, z + size.z)
            } else {
                (y, z)
            };
            let at = axis.at(y, x);
            // Fit a shallow downlight to a pitched soffit. Pendant drops stay vertical.
            let lift = if size.z < 1. {
                gradient.dot(at - center)
            } else {
                0.
            };
            world(at, top + lift + z)
        });
        // Keep the original batch AABB for existing saved design fingerprints.
        let positions = &mut batch.positions[first..];
        batch
            .original_bounds
            .get_or_insert(AxisAlignedBoundingBox::EMPTY)
            .expand(positions);
        added += batch.indices.len() - previous;
        if let Some(strip) = &strip {
            // Keep the proportional bounds above for previously saved designs.
            strip.place(
                part.vertices,
                axis,
                top,
                positions,
                &mut batch.indices[previous..],
            );
            continue;
        }
        for v in positions {
            // The original roof pitch belongs in the saved bounds only
            // when a horizontal soffit supersedes the pitched surface.
            if flatten && size.z < 1. {
                let delta = *v - world(center, 0.);
                v.y -= gradient.dot(vec2(delta.x, -delta.z));
            }
            *v += world(dir * advance, shift);
            if reverse {
                let pivot = world(center, 0.);
                v.x = 2. * pivot.x - v.x;
                v.z = 2. * pivot.z - v.z;
            }
        }
    }
    inside.vertices += vertices;
    inside.indices += added;
    let face = origin + dir * advance;
    (added > 0).then_some((
        &r[start..i - 191],
        Line {
            dir: if reverse { -dir } else { dir },
            origin: if reverse { center * 2. - face } else { face },
            ..axis
        },
        top + shift,
    ))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn soffit_below_a_roof_overrides_pitch_and_takes_the_drop_once() {
        let mut r = b"=soffit_material_data".to_vec();
        r.extend_from_slice(PLACEMENT_MARKER);
        r.extend([0; 16]);
        let mut placement = [0; 76];
        for (i, v) in [
            (16, 1f64),
            (32, 20.),
            (40, 60.),
            (48, 0.5),
            (56, 91.875),
            (68, -2.25),
        ] {
            placement[i..i + 8].copy_from_slice(&v.to_le_bytes());
        }
        r.extend(placement);
        let mut lights = Lights::default();
        lights.support(1, &r, false);
        lights.soffits.insert(
            1,
            vec![[
                world(vec2(0., -10.), 110.),
                world(vec2(0., 10.), 110.),
                world(vec2(40., 0.), 130.),
            ]],
        );
        let p = lights
            .overhead(1, vec2(10., 0.), Vec2::unit_y(), 2, &BTreeMap::new())
            .unwrap();
        assert!(p.flatten);
        assert!((p.top + p.shift - 89.).abs() < 0.001);
        let outside = lights
            .overhead(1, vec2(30., 0.), Vec2::unit_y(), 2, &BTreeMap::new())
            .unwrap();
        assert!(!outside.flatten);
        assert_eq!(outside.shift, 0.);
    }
    #[test]
    fn ceiling_finish_and_mount_drop_are_additive() {
        assert_eq!(ceiling_adjustment(0.625, 3), -0.8125);
        assert_eq!(ceiling_adjustment(0., 43 * 16), -43.);
        assert_eq!(ceiling_adjustment(0.625, u32::MAX as usize), -0.625);
    }
    #[test]
    fn additional_sources_require_a_recognized_descriptor() {
        assert!(matches!(
            attachment(&[0x80, 0x80, 2, 2]),
            Some(Attachment::Under)
        ));
        assert!(matches!(
            attachment(&[0x83, 0x90, 2, 0]),
            Some(Attachment::Table)
        ));
        assert!(matches!(
            attachment(&[0x85, 0, 2, 0]),
            Some(Attachment::Standing)
        ));
        assert!(attachment(&[0x85, 0, 2, 1]).is_none());
        assert!(attachment(&[0, 0, 0, 0]).is_none());
    }

    #[test]
    fn end_return_is_not_the_partition_thickness() {
        let profile = |along| crate::model::Profile {
            along,
            heights: [0.; 2],
        };
        let mut wall = crate::model::Wall {
            origin: [0.; 2],
            direction: [1., 0.],
            length: 80.,
            depth: 10.,
            profiles: vec![profile([-5., 0.]), profile([-3., 83.]), profile([-3., 83.])],
            openings: vec![],
        };
        assert_eq!(wall_layers::return_depth(&wall), Some(6.));
        assert_eq!(profile_extension(&wall), -2.);
        wall.profiles[2].along[1] = 80.;
        assert_eq!(profile_extension(&wall), 0.);
        wall.profiles[1].along[1] = 80.;
        assert_eq!(profile_extension(&wall), 0.);
        wall.profiles[1].along[1] = 83.;
        wall.profiles[2].along[1] = 83.;
        wall.profiles[0].along[1] = 1.;
        assert_eq!(profile_extension(&wall), 0.);
    }
    #[test]
    fn wide_wall_uses_profile_and_requires_verified_offset() {
        let profile = crate::model::Profile {
            along: [-8., 48.],
            heights: [96.; 2],
        };
        let wall = crate::model::Wall {
            origin: [0.; 2],
            direction: [1., 0.],
            length: 40.,
            depth: 12.,
            profiles: vec![profile; 2],
            openings: vec![],
        };
        let walls = std::slice::from_ref(&wall);
        let at = vec2(20., 0.);
        let dir = -Vec2::unit_y();
        assert_eq!(profile_extension(&wall), 2.);
        let shifted = at + dir * 0.75;
        assert_eq!(
            secondary_wall(walls, shifted, dir, 0.75),
            Some((shifted + dir * 8., dir))
        );
        assert_eq!(secondary_wall(walls, shifted, dir, 0.), None);
        assert_eq!(
            secondary_wall(walls, at, -Vec2::unit_x(), 0.),
            Some((at + dir * 8., dir))
        );
        assert_eq!(
            secondary_wall(&[wall.clone(), wall], shifted, dir, 0.75),
            None
        );
    }
    #[test]
    fn wall_height_needs_an_unambiguous_local_deck() {
        let deck = |floor, height| Deck {
            floor,
            height,
            triangles: vec![[[0., 0.], [10., 0.], [0., 10.]]],
        };
        let mut decks = vec![deck(1, 0.), deck(2, 114.25)];
        assert_eq!(local_deck(&decks, 2, vec2(2., 2.)), Some(114.25));
        assert_eq!(local_deck(&decks, 2, vec2(8., 8.)), None);
        decks.push(deck(2, 120.25));
        assert_eq!(local_deck(&decks, 2, vec2(2., 2.)), None);
    }
    #[test]
    fn plan_devices_use_mount_xy_and_one_symbol_per_source_table() {
        for (rev, count, stride) in [
            (Revision::X17, 3_u32, 261),
            (Revision::X18, 2, 545),
            (Revision::X18, 0, 545),
        ] {
            let p = 24;
            let mut r = vec![0; p + 61 + count as usize * stride];
            r[p - 2] = 1;
            r[p..p + 8].copy_from_slice(&100_f64.to_le_bytes());
            r[p + 8..p + 16].copy_from_slice(&50_f64.to_le_bytes());
            r[p + 40..p + 44].copy_from_slice(&count.to_le_bytes());
            r[p + 44 + count as usize * stride] = 1;
            r.extend_from_slice(b"\x00\0\0\0\0\x06\0\0\0Device\0");
            let item = electrical(&r, rev, 2, 7).unwrap();
            assert_eq!(item.fixture, 7);
            assert_eq!(item.center, [2.54, -1.27]);
            assert_eq!(item.floor, 2);
            assert_eq!(item.sources, count as usize);
            assert_eq!(item.name, "Device");
            assert!(electrical(&r[..r.len() - 1], rev, 2, 7).is_none());
            r[p + 40] = 129;
            assert!(electrical(&r, rev, 2, 7).is_none());
        }
    }
    #[test]
    fn wall_mount_needs_one_perpendicular_host_in_range() {
        let wall = crate::model::Wall {
            origin: [10., 40.],
            direction: [1., 0.],
            length: 60.,
            depth: 6.,
            profiles: vec![],
            openings: vec![],
        };
        let at = vec2(18., 40.);
        let face = |p, d| wall_origin(std::slice::from_ref(&wall), p, d).map(|(_, face)| face);
        assert_eq!(face(at, Vec2::unit_y()), Some(vec2(18., 43.)));
        assert_eq!(face(at, -Vec2::unit_y()), Some(vec2(18., 37.)));
        assert!(face(at, Vec2::unit_x()).is_none());
        assert!(face(vec2(8., 40.), Vec2::unit_y()).is_none());
        assert!(face(vec2(18., 42.), Vec2::unit_y()).is_none());
        assert!(wall_origin(&[wall.clone(), wall], at, Vec2::unit_y()).is_none());
    }
    #[test]
    fn rotated_sources_use_local_offsets_and_exact_field_addresses() {
        let mut d = vec![0u8; 1105];
        d[40] = 2;
        for i in [0, 545] {
            for (k, v) in [
                (446, 1f64),
                (462, 1.),
                (528, 3.),
                (536, -5.),
                (544, -19.),
                (552, 1.),
            ] {
                d[i + k..i + k + 8].copy_from_slice(&v.to_le_bytes());
            }
            d[i + 470] = 1;
            d[i + 495..i + 499].copy_from_slice(&850f32.to_le_bytes());
        }
        d[470] = 2;
        d[483..487].copy_from_slice(&87.5f32.to_le_bytes());
        d[487..491].copy_from_slice(&1.5f32.to_le_bytes());
        let parse = |bytes: &[u8]| {
            sources(
                bytes,
                Line {
                    origin: vec2(10., 20.),
                    dir: Vec2::unit_y(),
                    len: 4.,
                },
                100.,
                1,
                7,
                bytes.as_ptr() as usize,
            )
        };
        let lights = parse(&d).unwrap();
        assert_eq!(lights.len(), 2);
        assert_eq!(lights[0].cone, Some(87.5));
        assert_eq!(lights[0].settings().beam, Some([175., 1.5]));
        assert_eq!(lights[0].beam_fields(), Some([483, 487]));
        assert_eq!(lights[1].beam_fields(), None);
        assert_eq!(lights[1].cone, None);
        assert_eq!(
            lights[1].position,
            [7. * 0.0254, 81. * 0.0254, -25. * 0.0254]
        );
        assert_eq!(lights[1].field, 1040);
        assert_eq!(lights[1].lumens, 850.);
        assert!(parse(&d[..1104]).is_none());
        d[545 + 470] = 8;
        assert!(parse(&d).is_none());
        d[545 + 470] = 1;
        d[495..499].copy_from_slice(&f32::NAN.to_le_bytes());
        assert!(parse(&d).is_none());
    }
    #[test]
    fn electrical_anchor_wins_over_copied_emitter() {
        let mut r = vec![0u8; 570];
        r[8] = 1;
        r[50] = 1;
        for (i, value) in [
            (0, 42f64),
            (8, 19.),
            (28, std::f64::consts::FRAC_PI_2),
            (430, 88.),
            (438, 55.),
            (446, -1.),
            (462, 1.),
            (552, 1.),
        ] {
            r[10 + i..18 + i].copy_from_slice(&value.to_le_bytes());
        }
        let m = mount(&r).unwrap();
        assert_eq!(m.center, vec2(42., 19.));
        assert!((m.dir - vec2(0., 1.)).magnitude() < 0.0001);
        assert!(mount(&r[..569]).is_none());
        assert!(mount(&r.repeat(2)).is_none());
        r[50] = 0;
        assert!(mount(&r).is_none());
    }
    #[test]
    fn ceiling_is_local_and_includes_shared_edges() {
        let tri = |z| {
            [
                world(vec2(0., 0.), z),
                world(vec2(0., 30.), z),
                world(vec2(30., 0.), z),
            ]
        };
        let faces = [tri(118.), tri(96.), [Vec3::zero(); 3]];
        assert!((ceiling(&faces, vec2(15., 15.)).unwrap().0 - 96.).abs() < 0.001);
        assert!(ceiling(&faces, vec2(20., 20.)).is_none());
        let mut slope = tri(90.);
        slope[1].y = 105. * 0.0254;
        let (z, g) = ceiling(&[slope], vec2(5., 10.)).unwrap();
        assert!((z - 95.).abs() < 0.001 && (g - vec2(0., 0.5)).magnitude() < 0.001);
    }
}
