//! Read-only subset of three binary plan revisions in the public samples.
//! All offsets below are relative to bounded records. Plan units are inches, Z up.
mod brep;
mod document;
mod doors;
mod finishes;
mod flooring;
pub(crate) mod furniture;
mod layers;
mod legacy;
mod material;
mod plants;
mod roof;
mod room_surfaces;
mod rooms;
mod slab;
mod split;
mod stairs;
mod symbols;
mod terrain;
mod textures;
mod wall_corners;
mod wall_layers;
mod windows;
use crate::import::Layout;
use crate::model::*;
use anyhow::{Result, ensure};
use memchr::memmem;
use three_d_asset::Primitive;

type Data<'a> = &'a [u8];
fn u(d: Data, i: usize) -> usize {
    d.get(i..i + 4)
        .map_or(0, |s| u32::from_le_bytes(s.try_into().unwrap()) as usize)
}
fn dimension(d: Data, i: usize) -> f64 {
    d.get(i..i + 8)
        .map_or(f64::NAN, |s| f64::from_le_bytes(s.try_into().unwrap()))
}
fn f(d: Data, i: usize) -> f32 {
    dimension(d, i) as f32
}
fn point(d: Data, i: usize) -> Vec2 {
    vec2(f(d, i), f(d, i + 8))
}
fn records(d: Data) -> impl Iterator<Item = (usize, Data)> {
    record_positions(d).map(|(_, tag, r)| (tag, r))
}

fn record_positions(mut d: Data) -> impl Iterator<Item = (usize, usize, Data)> {
    let total = d.len();
    std::iter::from_fn(move || {
        loop {
            let i = memmem::find(d, b"\xcd\xab")?;
            let r = &d[i..];
            d = &r[2..];
            let kind = u(r, 2) & 65535;
            let size = u(r, 4) + 4;
            if kind < 500 && size >= 12 && size <= r.len() {
                d = &r[size..];
                return Some((total - r.len(), kind, &r[..size]));
            }
        }
    })
}

// Validate the entire counted key table against independently scanned envelopes.
// A key is a stored identifier and may be larger than the number of entries.
fn indexed_records(d: Data, kind: usize) -> Option<Vec<(usize, Data)>> {
    let mut rows = record_positions(d)
        .filter(|&(_, tag, _)| tag == kind)
        .peekable();
    let start = rows.peek()?.0.checked_sub(9)?;
    let count = u(d, start);
    let mut next = start + 4;
    let mut out = Vec::new();
    let mut previous = None;
    for (at, _, record) in rows {
        if at != next + 5 || d[at - 1] != 1 {
            return None;
        }
        let key = u(d, next);
        if previous.is_some_and(|k| key <= k) {
            return None;
        }
        out.push((key, record));
        next = at + record.len();
        previous = Some(key);
    }
    (out.len() == count).then_some(out)
}

const EDGE: &[u8] = b"\xc9\xff\xff\xff\xff\xff\x04\x20";
fn after<'a>(d: Data<'a>, pattern: &[u8]) -> Option<Data<'a>> {
    Some(&d[memmem::find(d, pattern)? + pattern.len()..])
}
fn world(p: Vec2, h: f32) -> Vec3 {
    vec3(p.x, h, -p.y) * 0.0254
}
#[derive(Clone, Copy)]
struct Line {
    origin: Vec2,
    dir: Vec2,
    len: f32,
}
impl Line {
    fn read(d: Data) -> Option<Self> {
        let (origin, dir, len) = (point(d, 0), point(d, 16), f(d, 32));
        (origin.magnitude() < 1e6
            && (dir.magnitude() - 1.).abs() < 0.001
            && (0.001..20000.).contains(&len))
        .then_some(Self { origin, dir, len })
    }
    fn at(&self, x: f32, y: f32) -> Vec2 {
        self.origin + self.dir * x + vec2(-self.dir.y, self.dir.x) * y
    }
}

fn string(d: Data<'_>) -> Option<&str> {
    let n = u(d, 0);
    let s = std::str::from_utf8(d.get(4..4 + n)?).ok()?;
    (n > 0 && n <= 128 && !s.chars().any(char::is_control)).then_some(s)
}
#[derive(Default)]
struct Batch(Vec<Vec3>, Vec<Srgba>);
impl Batch {
    fn quad(&mut self, a: Vec3, b: Vec3, c: Vec3, d: Vec3) {
        self.0.extend([a, b, c, a, c, d])
    }
    fn solid(&mut self, line: Line, depth: f32, x: [f32; 2], bottom: [f32; 2], top: [f32; 2]) {
        let side = |y| {
            [
                world(line.at(x[0], y), bottom[0]),
                world(line.at(x[1], y), bottom[1]),
                world(line.at(x[1], y), top[1]),
                world(line.at(x[0], y), top[0]),
            ]
        };
        let [a, b, c, d] = side(-depth / 2.);
        let [e, f, g, h] = side(depth / 2.);
        self.quad(a, b, c, d);
        self.quad(h, g, f, e);
        self.quad(d, c, g, h);
        self.quad(e, f, b, a);
        self.quad(a, d, h, e);
        self.quad(b, f, g, c);
    }
    fn finish(self, model: &mut CpuModel, floor: usize, kind: &str, color: [u8; 4]) {
        if self.0.is_empty() {
            return;
        }
        model.geometries.push(Primitive {
            name: format!("{floor}/{kind}"),
            transformation: Mat4::identity(),
            animations: vec![],
            material_index: Some(model.materials.len()),
            geometry: CpuGeometry::Triangles(CpuMesh {
                positions: Positions::F32(self.0),
                colors: (!self.1.is_empty()).then_some(self.1),
                ..Default::default()
            }),
        });
        model.materials.push(CpuMaterial {
            albedo: Srgba::new(color[0], color[1], color[2], color[3]),
            metallic: 0.,
            roughness: 0.8,
            ..Default::default()
        });
    }
}
struct WallBatches {
    owner: ObjectId,
    body: Batch,
    finishes: Vec<usize>,
    omitted: Vec<usize>,
    casing: Batch,
    bases: Vec<doors::Base>,
    sills: Vec<slab::Sill>,
    joinery: Batch,
    frames: Batch,
    doors: Batch,
    door_baseline: Option<(usize, AxisAlignedBoundingBox)>,
    door_spans: Vec<LeafSpan>,
    glass_spans: Vec<LeafSpan>,
    panes: Vec<textures::Pane>,
    glass: Batch,
}
impl WallBatches {
    fn take(shell: &mut Shell, owner: ObjectId) -> Self {
        use std::mem::take;
        Self {
            owner,
            body: take(&mut shell.walls),
            finishes: take(&mut shell.wall_ids),
            omitted: take(&mut shell.omitted),
            casing: take(&mut shell.casing),
            bases: take(&mut shell.bases),
            sills: take(&mut shell.sills),
            joinery: take(&mut shell.joinery),
            frames: take(&mut shell.frames),
            doors: take(&mut shell.doors),
            door_baseline: {
                let points = take(&mut shell.door_baseline.0);
                (!points.is_empty()).then(|| {
                    (
                        points.len() / 3,
                        AxisAlignedBoundingBox::new_with_positions(&points),
                    )
                })
            },
            door_spans: take(&mut shell.door_spans),
            glass_spans: take(&mut shell.glass_spans),
            panes: take(&mut shell.panes),
            glass: take(&mut shell.glass),
        }
    }
    fn finish(self, m: &mut CpuModel, index: usize, paint: Srgba, maps: &mut textures::Textures) {
        let start = m.geometries.len();
        if !self.body.0.is_empty() {
            maps.wall_finishes.insert(start, self.finishes);
            if !self.omitted.is_empty() {
                maps.omitted.insert(start, self.omitted);
            }
        }
        self.body.finish(m, index, "walls", [255; 4]);
        self.casing
            .finish(m, index, "frames", [paint.r, paint.g, paint.b, 255]);
        self.joinery.finish(m, index, "frames", [255; 4]);
        self.frames.finish(m, index, "frames", [66, 72, 77, 255]);
        if !self.door_spans.is_empty() {
            maps.door_spans.insert(m.geometries.len(), self.door_spans);
        }
        if let Some(baseline) = self.door_baseline {
            maps.mesh_baseline.insert(m.geometries.len(), baseline);
        }
        self.doors.finish(m, index, "doors", [255; 4]);
        if !self.glass_spans.is_empty() {
            maps.door_spans.insert(m.geometries.len(), self.glass_spans);
        }
        maps.finish_glass(m, index, self.glass, self.panes);
        for part in start..m.geometries.len() {
            maps.owners.insert(part, self.owner);
        }
    }
}

#[derive(Default)]
struct Shell {
    walls: Batch,
    wall_ids: Vec<usize>,
    thresholds: Vec<slab::Threshold>,
    omitted: Vec<usize>,
    frames: Batch,
    casing: Batch,
    bases: Vec<doors::Base>,
    sills: Vec<slab::Sill>,
    joinery: Batch,
    rails: Batch,
    panes: Vec<textures::Pane>,
    glass: Batch,
    doors: Batch,
    door_baseline: Batch,
    hardware_vertices: usize,
    door_spans: Vec<LeafSpan>,
    glass_spans: Vec<LeafSpan>,
    door_base: usize,
    assemblies: Vec<Door>,
    panels: symbols::Interior,
    decks: Vec<crate::model::Deck>,
    slab: Batch,
    ceiling: Batch,
    slab_ids: Vec<usize>,
    finishes: finishes::Level,
    roofs: Batch,
    soffits: Batch,
    mounts: roof::Mounts,
    flat_undersides: Vec<(std::ops::Range<usize>, f32)>,
    curbs: Batch,
    wells: roof::Wells,
    liners: Batch,
    diffusers: Batch,
    skylights: Batch,
    roof_ids: Vec<usize>,
    stairs: Batch,
    approaches: Vec<stairs::Flight>,
    guards: Batch,
    guarded_rims: Vec<(Line, f32, usize)>,
    wall_rims: Vec<wall_layers::Rim>,
    stair_ids: Vec<usize>,
    solids: Batch,
    breps: Batch,
    brep_ids: Vec<usize>,
}
#[derive(Clone, Copy, PartialEq)]
enum Revision {
    Legacy,
    X17,
    X18,
}
struct Opening<'a> {
    spec: Data<'a>,
    style: windows::Style,
    left: f32,
    right: f32,
    low: f32,
    high: f32,
    kind: usize,
}
// Styles and grouped windows use variable-size headers. Anchor the
// measurements to the elevation reference enum, checking the entire tuple.
fn opening_dimensions(item: Data, length: f32) -> Option<Data> {
    let header = &item[..item.len().min(8192)];
    (42..header.len().saturating_sub(11))
        .filter(|&i| matches!(u(item, i), 1 | 2))
        .map(|i| &item[i - 42..])
        .find(|t| {
            (0.0..=length).contains(&f(t, 0))
                && (1.0..500.).contains(&f(t, 8))
                && (1.0..400.).contains(&f(t, 26))
                && f(t, 34).abs() < 1000.
                && f(t, 46).abs() < 2000.
        })
}
// A layer list starts with its count, followed by a GUID, flags,
// thickness in inches, the material index and a second GUID.
fn surface_layer(d: Data) -> Option<usize> {
    ((1..=32).contains(&u(d, 0))
        && u(d, 20) == 0
        && (0.001..=96.).contains(&f(d, 24))
        && d.get(51) == Some(&1))
    .then(|| u(d, 32) & 65535)
}

fn roof_covering(d: Data) -> Option<(usize, Data)> {
    // Roof planes can contain several assemblies. The outer covering
    // precedes the sheathing. Ignore single-layer trim and framing lists.
    d.windows(52)
        .enumerate()
        .filter(|(_, r)| (2..=32).contains(&r[0]) && f(r, 24) <= 4.)
        .find_map(|(i, r)| Some((surface_layer(r)?, &d[i..])))
}

const INHERIT: usize = 0x8000;

impl Shell {
    fn wall(
        &mut self,
        d: Data,
        lib: &symbols::Library,
        version: Revision,
        datum: Option<f32>,
    ) -> Option<(crate::model::Wall, bool)> {
        let (r, start, stride, layer_stride) = match version {
            Revision::Legacy => (after(d, b"\xcd\xab\x1f\0\x58\0\0\0")?.get(38..)?, 99, 57, 0),
            Revision::X17 => (
                after(d, b"\xcd\xab\x1f\0\x5c\0\0\0")?.get(42..)?,
                111,
                89,
                324,
            ),
            Revision::X18 => (
                after(d, b"\xcd\xab\x1f\0\x5c\0\0\0")?.get(42..)?,
                113,
                89,
                434,
            ),
        };
        let line = Line::read(r)?;
        // The wall has several overlapping longitudinal profiles for its individual layers.
        // Multi-section walls may have additional profiles before the
        // finish layer table. Locate that table on a profile boundary.
        let n = u(r, 46);
        if n > 256 {
            return None;
        }
        let n = (n..=256)
            .find(|j| {
                let offset = start + 20 + stride * j;
                layer_stride > 0 && (1..=32).contains(&u(r, offset - 32)) && f(r, offset - 8) == 1.
            })
            .unwrap_or(n);
        let (profiles, precise): (Vec<_>, Vec<_>) = (0..n)
            .filter_map(|j| {
                let i = start + stride * j;
                let h = point(r, i);
                let x = point(r, i + 16);
                (h.magnitude() < 5000. && x.x >= -100. && x.y > x.x && x.y < line.len + 100.).then(
                    || {
                        (
                            (x, h),
                            Profile {
                                along: [dimension(r, i + 16), dimension(r, i + 24)],
                                heights: [dimension(r, i), dimension(r, i + 8)],
                            },
                        )
                    },
                )
            })
            .unzip();
        let layers = start + 20 + stride * n;
        let count = if layer_stride > 0 {
            u(r, layers - 32)
        } else {
            0
        };
        let (outside_id, inside_id) = if (1..=32).contains(&count) {
            // X17 stores flags immediately after the 16-bit material index.
            (
                u(r, layers) & 65535,
                u(r, layers + layer_stride * (count - 1)) & 65535,
            )
        } else {
            (0, 0)
        };
        let (outside, inside) = if layer_stride == 0 {
            (
                Srgba::new_opaque(208, 201, 181),
                Srgba::new_opaque(231, 228, 220),
            )
        } else {
            (lib.color(outside_id), lib.color(inside_id))
        };
        let depth = (-2. * profiles.first()?.0.x).clamp(4., 12.);
        let lower = wall_layers::lower(r, start, n, layers, layer_stride, line.len);
        let wall = wall_layers::Wall {
            axis: line,
            depth,
            inside: wall_layers::Finish {
                id: inside_id,
                color: inside,
            },
            outside: wall_layers::Finish {
                id: outside_id,
                color: outside,
            },
            lower: lower.and_then(|layer| {
                Some((
                    layer,
                    wall_layers::Finish {
                        id: layer.id,
                        color: lib.paint(layer.id)?,
                    },
                ))
            }),
        };
        let rail_wall = version != Revision::Legacy
            && memmem::find(d, b"Rail").is_some()
            && memmem::find(d, b"baluster").is_some();
        let mut holes = vec![];
        // Openings can be nested inside a grouped window or a door assembly.
        for i in memmem::find_iter(d, b"\xcd\xab") {
            let kind = u(d, i + 2) & 65535;
            let Some(item) = d.get(i..i + 4 + u(d, i + 4)) else {
                continue;
            };
            if kind == 54 {
                let offset = match version {
                    Revision::Legacy if item.len() == 621 && u(item, 326) == 2 => 290,
                    Revision::Legacy => continue,
                    Revision::X17 => 223,
                    Revision::X18 => 502,
                };
                let legacy = version == Revision::Legacy;
                let size = offset + if legacy { 20 } else { 26 };
                let (x, w, h, head) = (
                    f(item, offset),
                    f(item, offset + 8),
                    f(item, size),
                    f(item, size + 8) + if legacy { datum.unwrap_or(0.) } else { 0. },
                );
                if w > 0.
                    && ((0.0..=line.len).contains(&x) || (rail_wall && h>60. && stairs::end_void(x,w,line.len)))
                    && w < 20000.
                    && h > 0.
                    // Shallow legacy cuts are inter-floor recesses. Keep
                    // the rim until the adjoining slab is reconstructed.
                    && (!legacy || h > 24.)
                    && h < 500.
                    && head.abs() < 2000.
                {
                    let left = x - w / 2.;
                    let right = x + w / 2.;

                    holes.push(Opening {
                        spec: item,
                        style: Default::default(),
                        left,
                        right,
                        low: head - h,
                        high: head,
                        kind,
                    });
                }
                continue;
            }
            if !matches!(kind, 9 | 10) {
                continue;
            }
            let legacy = version == Revision::Legacy;
            let tail = if legacy {
                memmem::find_iter(item, b"\0\0\x0a\0")
                    .filter_map(|i| item.get(i.checked_sub(16)?..))
                    .find(|t| {
                        matches!(u(t, 36), 1 | 2)
                            && f(t, 0) >= 0.
                            && f(t, 0) <= line.len
                            && (1.0..500.).contains(&f(t, 8))
                            && (1.0..400.).contains(&f(t, 20))
                    })
            } else {
                opening_dimensions(item, line.len)
            };
            let Some(t) = tail else {
                continue;
            };
            let off = if legacy { 20 } else { 26 };
            let (x, w, h, head) = (f(t, 0), f(t, 8), f(t, off), f(t, off + 8));
            if !(x >= 0.
                && x <= line.len
                && (1.0..500.).contains(&w)
                && (1.0..400.).contains(&h)
                && head.abs() < 1000.)
            {
                continue;
            }
            let (left, right) = (x - w / 2., x + w / 2.);
            let high = if legacy {
                let Some(z) = legacy::head(&profiles, x, h, head, datum) else {
                    continue;
                };
                z
            } else {
                head + f(t, off + 20)
            };
            if !matches!(u(t, off + 16), 1 | 2) || !(-2000.0..3000.).contains(&high) {
                continue;
            }
            let low = high - h;

            holes.push(Opening {
                spec: item,
                style: if kind == 10 {
                    windows::Style::read(t, version, lib)
                } else {
                    Default::default()
                },
                left,
                right,
                low,
                high,
                kind,
            });
        }
        if version != Revision::Legacy {
            wall_layers::preserve_rims(&wall, &profiles, &mut holes);
            if !rail_wall && layer_stride != 0 && lower.is_none() && lib.paint(inside_id).is_some()
            {
                self.collect_wall_rims(&wall, &holes);
            }
        }
        // Resolve guard finishes before emitting the thin strips under them.
        let first_guard = self.guarded_rims.len();
        if rail_wall {
            self.split_guard(line, &holes);
        }
        for o in holes.iter().filter(|o| o.kind == 54) {
            // Full-length void above a balcony. Rail spacing is illustrative.
            if o.low > -2.
                && o.high - o.low > 60.
                && o.left < 0.
                && o.right > line.len
                && memmem::find(d, b"baluster").is_some()
                && (o.low > 48. || memmem::find(d, b"Rail").is_some())
            {
                if self.stair_guard(line, o.low) {
                    continue;
                }
                for i in 1..=7 {
                    let z = o.low + i as f32 * 6.;
                    self.rails
                        .solid(line, 1.5, [0., line.len], [z - 1.; 2], [z; 2])
                }
                let count = (line.len / 60.).ceil() as usize;
                for j in 0..=count {
                    let x = line.len * j as f32 / count as f32;
                    self.rails
                        .solid(line, 2., [x - 1., x + 1.], [o.low; 2], [o.low + 42.; 2])
                }
            }
        }
        windows::join_sides(&mut holes);
        let elevation = crate::model::Wall {
            origin: [dimension(r, 0), dimension(r, 8)],
            direction: [dimension(r, 16), dimension(r, 24)],
            length: dimension(r, 32),
            depth: (-2. * precise.first()?.along[0]).clamp(4., 12.),
            profiles: precise,
            openings: holes
                .iter()
                .map(|hole| {
                    let mut cuts = vec![hole.left, hole.right];
                    hole.add_profile_cuts(&mut cuts);
                    cuts.sort_by(f32::total_cmp);
                    cuts.dedup();
                    crate::model::Opening {
                        kind: match hole.kind {
                            9 => OpeningKind::Door,
                            10 => OpeningKind::Window,
                            _ => OpeningKind::Void,
                        },
                        sections: cuts
                            .into_iter()
                            .map(|x| {
                                let [lo, hi] = hole.span(x);
                                [x.into(), lo.into(), hi.into()]
                            })
                            .collect(),
                    }
                })
                .collect(),
        };
        let porch = version == Revision::X18
            && !rail_wall
            && wall.lower.is_none()
            && memmem::find(d, b"baluster").is_some();
        elevation.strips_with_opening(|x, b, t, above| {
            let mut lower = b.map(|v| v as f32);
            let end = t.map(|v| v as f32);
            if porch
                && let Some(gap) =
                    wall_layers::entry_gap(&holes, line.len, x.map(|v| v as f32), lower, end)
            {
                self.thresholds.push(slab::Threshold {
                    axis: Line {
                        origin: line.at(x[0] as f32, 0.),
                        dir: line.dir,
                        len: (x[1] - x[0]) as f32,
                    },
                    depth: wall.depth,
                    gap,
                });
                // Match the face order in strip for older design fingerprints.
                self.omitted.extend([wall.inside.id; 10]);
                self.omitted.extend([wall.outside.id; 2]);
                return;
            }
            let base = if rail_wall
                && wall.lower.is_none()
                && wall.inside.id == wall.outside.id
                && above.is_some_and(|o| {
                    o.kind == OpeningKind::Void && o.sections[0][2] - o.sections[0][1] > 60.
                }) {
                stairs::guard_base(&self.guarded_rims[first_guard..], lower, end).and_then(|id| {
                    let paint = wall_layers::Finish {
                        id,
                        color: lib.paint(id)?,
                    };
                    Some(wall_layers::Wall {
                        inside: paint,
                        outside: paint,
                        ..wall
                    })
                })
            } else {
                None
            };

            if version != Revision::Legacy
                && !rail_wall
                && wall.lower.is_none()
                && let Some(mut sill) =
                    slab::Sill::between_voids(line, x, lower, end, &holes, self.wall_ids.len())
            {
                if sill.z > lower[0] {
                    self.strip(&wall, x.map(|v| v as f32), lower, [sill.z; 2]);
                    lower = [sill.z; 2];
                    sill.first = self.wall_ids.len();
                }
                self.sills.push(sill);
            }
            self.strip(
                base.as_ref().unwrap_or(&wall),
                x.map(|v| v as f32),
                lower,
                end,
            )
        });
        self.interior_trim(&wall, &holes, version);
        for o in holes.into_iter().filter(|o| o.kind != 54) {
            if o.kind == 10 {
                self.window(line, depth, &o);
                self.window_blind(line, depth, &o, lib);
                continue;
            }
            self.door(&wall, &o, &profiles, lib, version);
        }
        // Nested objects can carry railing metadata even on a solid facade.
        // Check openings at the actual ends when pairing the walls.
        let exterior = version != Revision::Legacy
            && wall.lower.is_none()
            && inside_id != outside_id
            && outside_id != INHERIT;
        Some((elevation, exterior))
    }
    fn prism(&mut self, d: Data, lib: &symbols::Library) -> Option<()> {
        let mut points = vec![];
        let mut tail = None;
        for i in memmem::find_iter(d, EDGE).filter(|i| *i > 100) {
            let r = &d[i + EDGE.len()..];
            let line = Line::read(r)?;
            points.push(line.origin);
            tail = Some(r);
            if points.len() > 4096 {
                return None;
            }
        }
        let t = tail?;
        let thickness = f(t, 399);
        let top = f(t, 407);
        if !(0.01..1000.).contains(&thickness) || !(-2000.0..3000.).contains(&top) {
            return None;
        }
        let bottom = top - thickness;
        let color = lib.color(u(t, 389));
        let flat: Vec<_> = points
            .iter()
            .flat_map(|p| [p.x as f64, p.y as f64])
            .collect();
        for tri in earcutr::earcut(&flat, &[], 2).ok()?.as_chunks::<3>().0 {
            let [a, b, c] = tri.map(|i| points[i]);
            self.solids.0.extend([
                world(a, top),
                world(b, top),
                world(c, top),
                world(c, bottom),
                world(b, bottom),
                world(a, bottom),
            ]);
        }
        for i in 0..points.len() {
            let a = points[i];
            let b = points[(i + 1) % points.len()];
            self.solids.quad(
                world(a, top),
                world(b, top),
                world(b, bottom),
                world(a, bottom),
            );
        }
        self.solids.1.resize(self.solids.0.len(), color);
        Some(())
    }
    fn landing(&mut self, d: Data) -> Option<()> {
        // Landing outlines use type 5 edges. The last two elevations are
        // the landing and the adjacent lower tread.
        let z = f(d, d.len().checked_sub(30)?);
        let rise = z - f(d, d.len().checked_sub(22)?);
        if !(z.abs() < 2000. && (1.0..14.).contains(&rise)) {
            return None;
        }
        let points: Vec<_> = memmem::find_iter(d, EDGE)
            .map(|i| &d[i + 8..])
            .take_while(|s| s.get(40..42) == Some(&[1, 5]))
            .filter_map(Line::read)
            .map(|l| l.origin)
            .take(256)
            .collect();
        let flat: Vec<_> = points
            .iter()
            .flat_map(|p| [p.x as f64, p.y as f64])
            .collect();
        for i in earcutr::earcut(&flat, &[], 2).ok()? {
            self.stairs.0.push(world(points[i], z));
        }
        for (&a, &b) in points.iter().zip(points.iter().cycle().skip(1)) {
            self.stairs.quad(
                world(a, z),
                world(b, z),
                world(b, z - rise),
                world(a, z - rise),
            );
        }
        self.landing_guard(&points, z, rise);
        let finish = self.landing_finish(&points, z, rise);
        self.stair_ids.resize(self.stairs.0.len() / 3, finish);
        Some(())
    }
}
fn floor_records(d: Data) -> Vec<(usize, Data)> {
    indexed_records(d, 30).unwrap_or_else(|| {
        records(d)
            .filter_map(|(kind, r)| (kind == 30).then_some(r))
            .enumerate()
            .collect()
    })
}

pub enum Assets<'a> {
    Archive(&'a mut zip::ZipArchive<std::fs::File>),
    Directory(std::path::PathBuf),
}

fn linked_assets(links: Data) -> Result<Vec<String>> {
    if links.is_empty() {
        return Ok(vec![]);
    }
    let files = textures::assets(links).ok_or_else(|| {
        anyhow::anyhow!("Cannot verify native asset references. Keep the original plan and Assets folder together.")
    })?;
    let mut names: Vec<_> = files.into_values().collect();
    names.sort();
    names.dedup();
    Ok(names)
}

/// Count unresolved local references while the native directory is already
/// open. Summary reports should not reveal the author's machine paths.
fn import_warnings(links: Data, archive: Option<&mut Assets<'_>>) -> Vec<String> {
    let Some(archive) = archive else {
        return vec![];
    };
    let Ok(names) = linked_assets(links) else {
        return vec!["The native asset directory could not be verified. Some materials may use fallback colours.".into()];
    };
    const MAX_SIZE: u64 = 32 * 1024 * 1024;
    let missing = names
        .iter()
        .filter(|name| {
            let readable = match archive {
                Assets::Archive(zip) => zip.by_name(name).is_ok_and(|file| {
                    file.is_file()
                        && !file.is_symlink()
                        && !file.encrypted()
                        && (1..=MAX_SIZE).contains(&file.size())
                }),
                Assets::Directory(root) => {
                    let leaf = name.strip_prefix("Assets/").unwrap_or_default();
                    !leaf.is_empty()
                        && !matches!(leaf, "." | "..")
                        && !leaf.contains(['/', '\\', ':'])
                        && root.symlink_metadata().is_ok_and(|m| m.is_dir())
                        && root
                            .join(leaf)
                            .symlink_metadata()
                            .is_ok_and(|m| m.is_file() && (1..=MAX_SIZE).contains(&m.len()))
                }
            };
            !readable
        })
        .count();
    if missing == 0 {
        return vec![];
    }
    vec![format!(
        "{missing} of {} linked project assets are missing, oversized or unsafe. Textures may fall back to material colours. Locate the original Assets directory or restore a complete backup.",
        names.len()
    )]
}

pub fn read(d: Data, mut archive: Option<Assets<'_>>, layout: Layout) -> Result<Project> {
    let file_start = d.as_ptr() as usize;
    let mut face_ids = std::collections::HashMap::new();
    let (version, d, links) = document::plan(d)?;
    let mut project = Project::from(CpuModel {
        name: "Chief Architect".into(),
        geometries: vec![],
        materials: vec![],
    });
    project.modern = matches!(version, Revision::X17 | Revision::X18);
    project.import_warnings = import_warnings(links, archive.as_mut());
    if !project.modern {
        project.import_warnings.push(
            "Legacy Chief plan. Some symbols, materials and room finishes are approximate.".into(),
        );
    }
    let layers = layers::Layers::camera(d, version);
    let types = rooms::types(d, version);
    let lib = symbols::Library::read(d, archive.as_ref().map(|_| links), version);
    let mut maps = textures::Textures::default();
    let mut junctions = roof::Junctions::default();
    let mut previous = Vec::new();
    let mut lights = symbols::lights::Lights::default();
    let mut finishes = std::collections::BTreeMap::<usize, finishes::Level>::new();
    let mut skirts = Vec::new();
    let mut lower_rails = Vec::new();
    let mut thresholds = Vec::new();
    for (ordinal, (index, floor)) in floor_records(d).into_iter().enumerate() {
        let parts: Vec<_> = records(&floor[8..]).collect();
        let openings: std::collections::HashSet<_> = parts
            .iter()
            .filter(|(kind, _)| *kind == 23)
            .filter_map(|(_, r)| rooms::open_below(r, &types, version))
            .collect();
        let mut levels: Vec<_> = parts
            .iter()
            .filter(|x| x.0 == 123)
            .filter_map(|(_, r)| symbols::base_height(r))
            .filter(|v| v.abs() < 2000. && (index < 2 || *v > 50.))
            .collect();
        levels.sort_by(f32::total_cmp);
        let datum = if version == Revision::Legacy {
            legacy::floor(&parts)
        } else {
            None
        };
        let z = if let Some(level) = datum {
            level
        } else if index == 1 {
            0.
        } else {
            levels
                .get(levels.len() / 2)
                .copied()
                .unwrap_or(if index == 0 {
                    -12.
                } else {
                    (index as f32 - 1.) * 120.
                })
        };
        project.interior.floor_datums.insert(index, z);
        if version == Revision::Legacy {
            legacy::walk_surfaces(&parts, index, z, &mut project);
        }
        let mut inside = symbols::Interior::default();
        if version == Revision::X18 && matches!(layout, Layout::Worktops | Layout::RoomSurfaces) {
            inside.worktops(&parts, &layers);
        }
        inside.begin_plan(file_start);
        inside.separate_slots = project.modern && layout != Layout::Merged;
        let flights: Vec<_> = parts
            .iter()
            .filter(|(k, _)| *k == 46)
            .filter_map(|(_, r)| stairs::Flight::read(r))
            .collect();
        let mut shell = Shell {
            finishes: finishes::Level::read(&parts, version, &openings),
            approaches: previous,
            door_base: project.doors.len(),
            ..Default::default()
        };
        shell.approaches.extend_from_slice(&flights);
        for &flight in &flights {
            shell.stair(flight, z);
        }

        let rooms = parts
            .iter()
            .filter(|(k, _)| *k == 23)
            .filter_map(|(_, r)| {
                let room = rooms::read(r, z, &types, version)?;
                if version == Revision::X18
                    && let Some(fields) = finishes::exposed(r)
                {
                    for (side, field) in fields.into_iter().enumerate() {
                        if let Some(at) = field {
                            let offset = r.as_ptr() as usize - file_start + at;
                            project.interior.exposed.insert(
                                offset,
                                (
                                    index,
                                    [room.center.x, room.center.z],
                                    side == 1,
                                    u(r, at) as u16,
                                ),
                            );
                        }
                    }
                }
                Some(room)
            })
            .collect::<Vec<_>>();
        // Furniture can be added to an attic or removed from an empty room.
        // Changing its presence must not add a slab or move the lights below.
        let occupied = if version == Revision::Legacy {
            parts.iter().any(|(k, _)| matches!(k, 15 | 123))
        } else {
            parts.iter().any(|(k, _)| matches!(k, 15 | 21))
                || if rooms.is_empty() {
                    parts.iter().any(|(k, _)| *k == 23)
                } else {
                    rooms.iter().any(|room| rooms::has_floor(&room.name))
                }
        };
        let coverings: Vec<_> = parts
            .iter()
            .filter(|(kind, _)| *kind == 23 && version != Revision::Legacy)
            .filter_map(|(_, r)| flooring::read(r, &lib, version))
            .collect();
        let (terrain, terrain_ids, skirt) = terrain::read(&parts, version);
        if let Some(skirt) = skirt {
            skirts.push((index, skirt));
        }
        let mut walls = vec![];
        // Keep openings, trim and glazing with their wall even when they share paint.
        let mut assemblies = vec![];
        let mut corners = wall_corners::Corners::default();
        // Collect railing spans before matching slab edges, independent of record order.
        for &(k, r) in &parts {
            if k != 6 {
                continue;
            }
            let owner = ObjectId::Wall {
                floor: index,
                index: walls.len(),
            };
            shell.panels.owner = Some(owner);
            if let Some((wall, exterior)) = shell.wall(r, &lib, version, datum) {
                let batch = WallBatches::take(&mut shell, owner);
                if exterior {
                    corners.collect(&wall, &batch);
                }
                if version == Revision::X18 {
                    lights.links.wall(index, walls.len(), r);
                }
                walls.push(wall);
                assemblies.push(batch);
            }
        }
        corners.join(&mut maps);
        doors::wrap_bases(&walls, &mut assemblies);
        if version != Revision::Legacy {
            for &flight in &flights {
                shell.stair_skirts(flight, z, &walls);
            }
        }
        previous = flights;
        let mut newels = Vec::new();
        let mut fixture = 0;
        let has_walls = assemblies.iter().any(|a| !a.body.0.is_empty());
        for (k, r) in parts {
            match k {
                16 => {
                    // The children of an architectural block already have world transforms.
                    for (kind, child) in records(&r[8..]) {
                        match kind {
                            123 => {
                                inside.place(child, &lib, index);
                            }
                            263 => {
                                shell.prism(child, &lib);
                            }
                            _ => {}
                        }
                    }
                }
                263 => {
                    shell.prism(r, &lib);
                }
                281 if layers.solid_visible(r, version) => {
                    brep::read(r, &mut shell.breps, &mut shell.brep_ids, &lib);
                }
                47 => {
                    shell.landing(r);
                }
                21 => {
                    if let Some(placement) = symbols::lights::electrical(r, version, index, fixture)
                    {
                        project.interior.electrical.push(placement);
                    }
                    fixture += 1;
                    if version == Revision::X18 {
                        lights.add(index, z, r);
                    }
                }
                123 => {
                    if inside.place(r, &lib, index).is_some()
                        && project.modern
                        && let Some(owner) = inside.owner
                        && let Some(p) = symbols::unique_placement(r)
                    {
                        if version == Revision::X18 {
                            lights.support(index, r, true);
                        }
                        if let Some(name) = symbols::symbol_name(r) {
                            if name
                                .split_whitespace()
                                .any(|word| word.eq_ignore_ascii_case("newel"))
                            {
                                let (xyz, _, dims) = crate::interior::Frame::read(p).local();
                                if (30.0..=60.0).contains(&(dims[1] / 0.0254)) {
                                    newels.push(vec3(
                                        (xyz[0] / 0.0254) as f32,
                                        (-xyz[2] / 0.0254) as f32,
                                        (xyz[1] / 0.0254) as f32,
                                    ));
                                }
                            }
                            project.interior.names.insert(owner, name.to_owned());
                        }
                        project
                            .interior
                            .frames
                            .insert(owner, crate::interior::Frame::read(p));
                        project
                            .anchors
                            .insert(owner, p.as_ptr() as usize - file_start);
                    }
                }
                15 => {
                    lights.cabinet(index, r, &mut inside, &lib, version);
                }
                50 if layers.visible(r) => {
                    shell.roof(r, version, &mut junctions);
                }
                52 => shell.slab(
                    r,
                    index,
                    &coverings,
                    version,
                    &openings,
                    occupied || (ordinal == 0 && has_walls),
                ),
                _ => {}
            }
        }
        let mut rail = Batch::default();
        for &flight in &previous {
            flight.lower_guard(&mut rail, &walls, &newels);
        }
        if !rail.0.is_empty() {
            lower_rails.push((index, rail));
        }
        for assembly in &mut assemblies {
            shell.finish_sills(assembly, &lib);
        }
        let mut lip = Batch::default();
        for threshold in &shell.thresholds {
            threshold.draw(&shell, &lib, &mut lip);
        }
        if !lip.0.is_empty() {
            thresholds.push((index, lip));
        }
        let mut soffit_baseline = None;
        // Ceiling faces belong to the room below, even on an empty attic level.
        if let Some(below) = index.checked_sub(1) {
            lights.surface(below, &shell.ceiling.0);
            if let Some(level) = finishes.get(&below)
                && let Some(baseline) = shell
                    .finishes
                    .split
                    .correct(&level.split, &mut shell.ceiling.0)
            {
                maps.mesh_baseline
                    .insert(project.model.geometries.len(), baseline);
                lights.split_surface(below, &shell.ceiling.0);
            }
            lights.soffit(below, &shell.soffits.0);
            lights.roof_mounts(below, shell.mounts, &shell.finishes.split, &mut maps);
            if !occupied
                && !shell.flat_undersides.is_empty()
                && let Some(depth) = finishes.get(&below).and_then(|l| l.ceiling())
            {
                let faces = &mut shell.soffits.0;
                soffit_baseline = Some((
                    faces.len() / 3,
                    AxisAlignedBoundingBox::new_with_positions(faces),
                ));
                for (range, h) in shell.flat_undersides {
                    for v in &mut faces[range] {
                        v.y = (h - depth) * 0.0254;
                    }
                }
                lights.finished_soffit(below, faces);
            }
            shell
                .ceiling
                .finish(&mut project.model, below, "ceiling", [233, 231, 225, 255]);
        }
        finishes.insert(index, shell.finishes);
        if !has_walls
            && shell.roofs.0.is_empty()
            && !inside.has_objects()
            && shell.breps.0.is_empty()
        {
            continue;
        }
        report!(
            "Floor {index} ({z:.1} in) • {}",
            rooms
                .iter()
                .map(|r| r.name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        );
        project.decks.append(&mut shell.decks);
        project.floors.push(Floor {
            index,
            rooms,
            walls,
        });
        let m = &mut project.model;
        terrain.finish(m, index, "terrain", [255; 4]);
        face_ids.insert((index, "cabinets"), std::mem::take(&mut inside.case_ids));
        face_ids.insert((index, "fronts"), std::mem::take(&mut inside.front_ids));
        face_ids.insert((index, "countertops"), std::mem::take(&mut inside.top_ids));
        project.interior.stretch.append(&mut inside.stretch);
        project.interior.definitions.append(&mut inside.definitions);
        project.interior.slot_names.append(&mut inside.slot_names);
        inside.finish(m, index, "symbols", &mut maps);
        let paint = shell
            .panels
            .trim_paint(&lib)
            .unwrap_or_else(|| Srgba::new_opaque(229, 226, 218));
        for assembly in assemblies {
            assembly.finish(m, index, paint, &mut maps);
        }
        project.doors.extend(shell.assemblies);
        shell.panels.finish(m, index, "panels", &mut maps);
        shell.stairs.finish(m, index, "stairs", [169, 120, 81, 255]);
        shell
            .wells
            .finish(&mut shell.roofs, &mut shell.liners, &mut shell.diffusers);
        shell.roof_ids.resize(shell.roofs.0.len() / 3, INHERIT);
        shell
            .liners
            .finish(m, index, "skylight", [211, 213, 210, 255]);
        shell
            .diffusers
            .finish(m, index, "skylight/glass", [217, 229, 236, 210]);
        shell.curbs.finish(m, index, "skylight", [68, 75, 80, 255]);
        shell
            .skylights
            .finish(m, index, "skylight/glass", [124, 186, 212, 126]);
        if let Some(baseline) = soffit_baseline {
            maps.mesh_baseline.insert(m.geometries.len(), baseline);
        }
        shell
            .soffits
            .finish(m, index, "soffit", [233, 231, 225, 255]);
        shell.roofs.finish(m, index, "roof", [53, 60, 65, 255]);
        shell.breps.finish(m, index, "brep", [255; 4]);
        shell.solids.finish(m, index, "solids", [255; 4]);
        face_ids.insert((index, "terrain"), terrain_ids);
        face_ids.insert((index, "roof"), shell.roof_ids);
        face_ids.insert((index, "stairs"), shell.stair_ids);
        face_ids.insert((index, "floor"), shell.slab_ids);
        face_ids.insert((index, "brep"), shell.brep_ids);
        shell.guards.finish(m, index, "rails", [108, 66, 45, 255]);
        shell.rails.finish(m, index, "rails", [52, 57, 61, 255]);
        shell.slab.finish(m, index, "floor", [187, 151, 114, 255]);
    }
    ensure!(
        !project.floors.is_empty(),
        "No readable wall profiles or objects in this plan"
    );
    if let Some(archive) = archive.as_mut() {
        let floors = if layout == Layout::RoomSurfaces {
            &project.floors[..]
        } else {
            &[]
        };
        maps.apply(archive, &mut project.model, &face_ids, &lib, floors);
        project.interior.room_surfaces = std::mem::take(&mut maps.room_surfaces);
    }
    for (floor, skirt) in skirts {
        skirt.apply(floor, &mut project.model, &mut maps);
    }
    maps.shift_ungrouped(&mut project.model);
    if project.modern {
        project.interior.palette =
            maps.palette(d, version, &lib, &mut project.interior.material_names);
        project.interior.fields = maps.fields;
        if let Some(archive) = archive.as_mut() {
            textures::previews(
                d,
                links,
                version,
                archive,
                &project.model.materials,
                &mut project.interior,
            );
        }
    }
    project.interior.original_bounds = maps.original_bounds;
    project.interior.mesh_baseline = maps.mesh_baseline;
    project.interior.glass_maps = maps.glass_maps;
    project.interior.omitted = maps
        .omitted
        .into_iter()
        .map(|(i, v)| (i, v.len()))
        .collect();
    project.owners = maps.owners;
    project.door_spans = maps.door_spans;
    project.symbol_spans = maps.symbol_spans;
    project
        .interior
        .extensions
        .push(project.model.geometries.len());
    lights.finish(&mut project, &lib, file_start, &finishes);
    if !lower_rails.is_empty() {
        project
            .interior
            .extensions
            .push(project.model.geometries.len());
        for (floor, rail) in lower_rails {
            rail.finish(&mut project.model, floor, "rails", [108, 66, 45, 255]);
        }
    }
    project
        .interior
        .extensions
        .push(project.model.geometries.len());
    lights.wall_fixtures(&mut project, &lib, file_start, false);
    let surfaces_end = project.model.geometries.len();
    if !thresholds.is_empty() {
        project
            .interior
            .extensions
            .push(project.model.geometries.len());
        for (floor, batch) in thresholds {
            batch.finish(&mut project.model, floor, "floor", [255; 4]);
        }
    }
    project
        .interior
        .extensions
        .push(project.model.geometries.len());
    lights.wall_fixtures(&mut project, &lib, file_start, true);
    if version == Revision::X18 {
        wall_layers::correct_returns(&mut project);
    }
    finishes::apply(&mut project, &finishes, surfaces_end);
    lights.additional(&mut project, &lib, file_start);
    Ok(project)
}
