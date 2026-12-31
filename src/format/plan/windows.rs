//! Window style inheritance, sash geometry and wall cut profiles.
mod drawing;
mod grille;
mod head;
mod molding;
use super::*;
use head::{Head, Profile};

const SEGMENTS: usize = 48;

fn shape_offset(version: Revision) -> usize {
    if version == Revision::X18 { 58 } else { 57 }
}

const INHERIT_DIM: usize = 0x7ffe;

#[derive(Clone, Default)]
pub(super) struct Style {
    kind: usize,
    bars: [usize; 2],
    head: Head,
    frame: Option<Srgba>,
    trim: Option<Srgba>,
    glazing: Option<(usize, Srgba)>,
    prairie: bool,
    top_row: bool,
    joined: [bool; 2],
    joint: [Option<f32>; 2],
    vent: bool,
    rail: Option<f32>,
    casing: [Casing; 2],
    moldings: molding::Slots,
}

#[derive(Clone, Copy, Default)]
struct Casing {
    width: Option<f32>,
    header: Option<f32>,
    projection: Option<f32>,
}

impl Casing {
    fn read(t: Data, version: Revision, side: usize, default: Self) -> Self {
        let start = shape_offset(version) + side * 2;
        let value = |offset, limit, base| {
            let i = start + offset;
            let v = t
                .get(i..i + 2)
                .map(|b| u16::from_le_bytes([b[0], b[1]]) as usize)?;
            match v {
                INHERIT_DIM => base,
                1.. if v <= limit => Some(v as f32 / 16.),
                _ => None,
            }
        };
        Self {
            width: value(66, 192, default.width),
            header: value(70, 256, default.header),
            projection: value(78, 64, default.projection),
        }
    }
}

fn blind(t: Data) -> Option<Data> {
    let start = memmem::find(t, b"\x05\0\0\x01\xcd\xab\x72\0")? + 4;
    let size = u(t, start + 4);
    let descriptor = t.get(start..start + 4 + size)?;
    // 114 also stores shutters, lintels and unrelated library objects.
    let tags = descriptor.get(..descriptor.len().min(512))?;
    let has = |word: &[u8]| {
        tags.windows(word.len())
            .any(|s| s.eq_ignore_ascii_case(word))
    };
    (has(b"window treatments") && (has(b"blind") || has(b"shade"))).then_some(descriptor)
}

// A window treatment (114) can split the 80 fixed bytes into two halves.
// Locate the component list after the treatment, not inside its payload.
fn footer(t: Data) -> Option<[u8; 80]> {
    let mut data = [0; 80];
    let anchor = memmem::find(t, b"\xcd\xab\x78\x01");
    let prefix = &t[..anchor.unwrap_or(t.len())];
    for tag in memmem::find_iter(prefix, b"\xcd\xab\x72\0") {
        if tag >= 40 && t[tag - 4..tag] == [5, 0, 0, 1] {
            let size = u(t, tag + 4);
            if size < 8 {
                return None;
            }
            let end = (tag + 4).checked_add(size)?;
            data[..40].copy_from_slice(&t[tag - 40..tag]);
            data[40..].copy_from_slice(t.get(end..end + 40)?);
            return valid_footer(data);
        }
    }
    let end = anchor.map_or(Some(t.len()), |i| i.checked_sub(4))?;
    data.copy_from_slice(t.get(end.checked_sub(80)?..end)?);
    if data[39] != 0 {
        return None;
    }
    valid_footer(data)
}

fn valid_footer(s: [u8; 80]) -> Option<[u8; 80]> {
    (s[36..39] == [5, 0, 0] && u(&s, 0) <= 32 && (u(&s, 14) & 65535) <= 16 && u(&s, 16) <= 16)
        .then_some(s)
}

fn legacy(t: Data) -> Option<Style> {
    // A type 93 block may precede this tail, or a treatment may split it.
    let suffix = t.len().checked_sub(71)?;
    let treatment = memmem::find_iter(t, b"\xcd\xab\x72\0").filter_map(|tag| {
        let size = u(t, tag + 4);
        let end = (tag + 4).checked_add(size)?;
        if size < 8 || end.checked_add(29)? != t.len() || *t.get(tag.checked_sub(1)?)? != 1 {
            return None;
        }
        tag.checked_sub(42)
    });
    std::iter::once(suffix).chain(treatment).find_map(|start| {
        let s = t.get(start..)?;
        let bars = [u(s, 11) & 65535, u(s, 13) & 65535];
        if start < 360
            || s[15..17] != [1, 1]
            || u(s, 36) != 5
            || s[0] > 32
            || bars.iter().any(|&n| n > 16)
        {
            return None;
        }
        Some(Style {
            kind: s[0] as usize,
            bars,
            ..Default::default()
        })
    })
}

#[derive(Default)]
pub(super) struct Defaults {
    modern: Option<[u8; 80]>,
    glazing: Option<usize>,
    casing: [Casing; 2],
    moldings: molding::Slots,
    legacy_kind: usize,
}

impl Defaults {
    pub fn read(d: Data, version: Revision) -> Self {
        let mut defaults = Self::default();
        for (kind, r) in records(d) {
            match kind {
                10 => {
                    if let Some(s) = footer(r) {
                        defaults.modern = Some(s);
                        defaults.glazing = glass_paint(r);
                        if let Some(t) = opening_dimensions(r, 5000.) {
                            defaults.moldings = molding::read(t, version, &Default::default());
                            defaults.casing = [0, 1]
                                .map(|side| Casing::read(t, version, side, Casing::default()));
                        }
                        break;
                    }
                }
                210 if version == Revision::Legacy => {
                    if let Some(style) = records(&r[8..])
                        .filter(|(k, _)| *k == 10)
                        .find_map(|(_, v)| legacy(v))
                    {
                        defaults.legacy_kind = style.kind;
                    }
                    break;
                }
                30 => break,
                _ => {}
            }
        }
        defaults
    }
}

// A separately finished outside can accompany an inherited interior.
// Estimate light interior joinery only for this case. Missing material
// references and unstyled legacy windows keep the existing fallback.
fn interior_paint(id: usize, paint: Option<Srgba>, outside: Option<Srgba>) -> Option<Srgba> {
    paint.or_else(|| {
        (id == INHERIT && outside.is_some()).then_some(Srgba::new_opaque(235, 232, 223))
    })
}

// The paint precedes signed -55 in the opening options. Its absolute
// offset varies with the header, grille and component lists.
fn glass_paint(t: Data) -> Option<usize> {
    let head = &t[..t.len().min(16 * 1024)];
    let head = &head[..memmem::find(head, b"\xcd\xab\x78\x01").unwrap_or(head.len())];
    const MARKER: [u8; 8] = (-55i64).to_le_bytes();
    let mut markers = memmem::find_iter(head, &MARKER)
        .filter(|&i| i >= 12 && head[i - 10..i - 3] == [0; 7] && matches!(head[i - 3], 0 | 0x80));
    let i = markers.next()?;
    let paint = u16::from_le_bytes([head[i - 2], head[i - 1]]) as usize;
    (markers.next().is_none() && (1..INHERIT).contains(&paint)).then_some(paint)
}

impl Style {
    pub(super) fn read(t: Data, version: Revision, lib: &symbols::Library) -> Self {
        if version == Revision::Legacy {
            let Some(mut style) = legacy(t) else {
                return Self::default();
            };
            if style.kind == 0 {
                style.kind = lib.window_default.legacy_kind;
            }
            return style;
        }
        let head = Head::read(t, version);
        let glazing = lib.window_glass(glass_paint(t).or(lib.window_default.glazing));
        let Some(s) = footer(t) else {
            return Self {
                head,
                glazing,
                ..Default::default()
            };
        };
        let base = lib.window_default.modern.as_ref().unwrap_or(&s);
        let field = |i, inherit| {
            let v = u(&s, i) & 65535;
            if v == inherit { u(base, i) & 65535 } else { v }
        };
        let kind = field(0, 0);
        let paint = |i| match field(i, INHERIT) {
            INHERIT => None,
            id => lib.paint(id),
        };
        let size = field(4, INHERIT_DIM);
        Self {
            kind,
            bars: [u(&s, 14) & 65535, u(&s, 16)],
            top_row: s[30] == 3,
            joined: [82, 83].map(|i| t.get(shape_offset(version) + i) == Some(&1)),
            joint: [None; 2],
            head,
            frame: interior_paint(field(12, INHERIT), paint(12), paint(69)),
            trim: paint(69),
            glazing,
            prairie: s[20] == 4 && s[30] == 2,
            vent: kind == 3 || (kind == 31 && memmem::find(t, b"ventilation").is_some()),
            moldings: molding::read(t, version, &lib.window_default.moldings),
            casing: [0, 1]
                .map(|side| Casing::read(t, version, side, lib.window_default.casing[side])),
            rail: (8..=96).contains(&size).then_some(size as f32 / 16.),
        }
    }
}

// Paired join flags occur on adjacent members of a mulled window.
// Divide the space between their jambs instead of overlapping casings.
pub(super) fn join_sides(holes: &mut [Opening]) {
    let mut indices: Vec<_> = holes
        .iter()
        .enumerate()
        .filter(|(_, o)| o.kind == 10 && o.style.joined.contains(&true))
        .map(|(index, _)| index)
        .collect();
    indices.sort_by(|&a, &b| holes[a].left.total_cmp(&holes[b].left));
    for (pos, &i) in indices.iter().enumerate() {
        if !holes[i].style.joined[1] {
            continue;
        }
        for &j in &indices[pos + 1..] {
            let gap = holes[j].left - holes[i].right;
            if gap > 8. {
                break;
            }
            if gap < -0.01
                || !holes[j].style.joined[0]
                || holes[j].style.joint[0].is_some()
                || (holes[i].low - holes[j].low).abs() > 0.1
                || (holes[i].high - holes[j].high).abs() > 0.1
            {
                continue;
            }
            let half = Some(gap.max(0.) * 0.5);
            holes[i].style.joint[1] = half;
            holes[j].style.joint[0] = half;
            break;
        }
    }
}

impl Opening<'_> {
    // Preserve a centered sash and the deepest meeting rail when making
    // space for a recessed treatment. Do not move the exterior face.
    fn treatment_reveal(&self, depth: f32) -> f32 {
        if matches!(self.style.head, Head::Flat)
            && !self.style.vent
            && self.style.kind != 2
            && blind(self.spec).is_some()
        {
            (depth * 0.5 - self.rail_width().max(1.1)).max(0.)
        } else {
            0.
        }
    }

    fn rail_width(&self) -> f32 {
        let small = (self.right - self.left).min(self.high - self.low);
        self.style
            .rail
            .unwrap_or((small * 0.08).min(1.65))
            .min(small * 0.2)
    }
}

impl Shell {
    pub(super) fn window_blind(
        &mut self,
        line: Line,
        depth: f32,
        o: &Opening,
        lib: &symbols::Library,
    ) {
        if matches!(o.style.head, Head::Flat)
            && !o.style.vent
            && o.style.kind != 2
            && let Some(spec) = blind(o.spec)
        {
            let rail = o.rail_width();
            let axis = Line {
                origin: line.at((o.left + o.right) * 0.5, -depth * 0.5),
                dir: vec2(line.dir.y, -line.dir.x),
                len: o.style.casing[0].projection.unwrap_or(0.75),
            };
            self.panels.blind(
                spec,
                lib,
                axis,
                o.right - o.left,
                [o.low, o.high],
                symbols::BlindFit {
                    rail,
                    reveal: o.treatment_reveal(depth),
                },
            );
        }
    }

    pub(super) fn window(&mut self, line: Line, depth: f32, o: &Opening) {
        let first = self.joinery.0.len();
        let start = self.glass.0.len();
        self.window_geometry(line, depth, o);
        let vertices = start..self.glass.0.len();
        if let Some((id, color)) = o.style.glazing
            && !vertices.is_empty()
        {
            self.panes.push(textures::Pane {
                vertices,
                id,
                color,
                axis: vec3(line.dir.x, 0., -line.dir.y),
            });
        }
        // Like the wall layers, positive transverse distance faces outside.
        // Reuse the same vertices so narrow muntins need no coincident caps.
        let inside = o.style.frame.unwrap_or(Srgba::new_opaque(52, 54, 55));
        let outside = o.style.trim.unwrap_or(inside);
        let origin = world(line.origin, 0.);
        let normal = vec3(-line.dir.y, 0., -line.dir.x);
        self.joinery
            .1
            .extend(self.joinery.0[first..].iter().map(|&v| {
                if (v - origin).dot(normal) > 0. {
                    outside
                } else {
                    inside
                }
            }));
    }

    fn window_geometry(&mut self, line: Line, depth: f32, o: &Opening) {
        let (l, r, b, t) = (o.left, o.right, o.low, o.high);
        let (width, h) = (r - l, t - b);
        let style = &o.style;
        let joinery = &mut self.joinery;
        let glass = &mut self.glass;
        let small = width.min(h);
        let rail = o.rail_width();
        let reveal = o.treatment_reveal(depth);
        let sash_depth = depth - reveal;
        let profile = Profile::new(o, rail);
        let faces = [0, 1].map(|i| {
            let c = style.casing[i];
            let width = c.width.unwrap_or((small * 0.08).min(2.5));
            let header = c.header.unwrap_or(width);
            let projection = c.projection.unwrap_or(0.75);
            let sign = if i == 0 { -1. } else { 1. };
            (width, header, projection, sign)
        });
        if !matches!(style.head, Head::Circle) {
            for (side, dims) in faces.into_iter().enumerate() {
                molding::trim(joinery, line, depth, o, &profile, side, dims);
            }
            profile.solid(
                joinery,
                Line {
                    origin: line.at(0., reveal * 0.5),
                    ..line
                },
                sash_depth,
                [l + rail, r - rail],
                [t - rail, t],
                true,
            );
        }
        let custom = grille::draw(joinery, line, o, rail);
        let mut bar = |x0: f32, x1: f32, z0: f32, z1: f32, y: f32, d: f32| {
            if x1 <= x0 || z1 <= z0 {
                return;
            }
            let axis = Line {
                origin: line.at(0., y),
                ..line
            };
            profile.solid(joinery, axis, d, [x0, x1], [z0, z1], false);
        };
        if matches!(style.head, Head::Circle) {
            let (x, z) = ((l + r) * 0.5, (b + t) * 0.5);
            let radius = width * 0.5;
            let inner = radius - rail;
            let center = world(line.at(x, 0.), z);
            if style.vent {
                let n = (inner.round() as usize).max(1);
                for i in 0..n {
                    let y = inner * ((2. * i as f32 + 1.) / n as f32 - 1.);
                    let half = (inner * inner - y * y).max(0.).sqrt();
                    let dz = 0.75 * inner / n as f32;
                    bar(x - half, x + half, z + y - dz, z + y + dz, 0., 1.25);
                }
            }
            for i in 0..SEGMENTS {
                let point = |j: usize, rad: f32, y: f32| {
                    let angle = j as f32 * std::f32::consts::TAU / SEGMENTS as f32;
                    world(line.at(x + angle.cos() * rad, y), z + angle.sin() * rad)
                };
                if !style.vent {
                    glass
                        .0
                        .extend([center, point(i, inner, 0.), point(i + 1, inner, 0.)]);
                }
                let [inside, outside] = faces.map(|(width, _, projection, sign)| {
                    let side = sign * (depth * 0.5 + projection);
                    let outer = radius + width;
                    joinery.quad(
                        point(i, inner, side),
                        point(i + 1, inner, side),
                        point(i + 1, outer, side),
                        point(i, outer, side),
                    );
                    let back = sign * depth * 0.5;
                    joinery.quad(
                        point(i, outer, side),
                        point(i + 1, outer, side),
                        point(i + 1, outer, back),
                        point(i, outer, back),
                    );
                    side
                });
                joinery.quad(
                    point(i, inner, inside),
                    point(i + 1, inner, inside),
                    point(i + 1, inner, outside),
                    point(i, inner, outside),
                );
            }
            return;
        }
        // Recess the sash between the interior and exterior casing faces.
        bar(l, l + rail, b, t, reveal * 0.5, sash_depth);
        bar(r - rail, r, b, t, reveal * 0.5, sash_depth);
        bar(l + rail, r - rail, b, b + rail, reveal * 0.5, sash_depth);
        if style.kind == 2 {
            // Pass-through, such as a fireplace opening.
            return;
        }
        if style.vent {
            let n = ((h - 2. * rail) / 2.).round().max(1.) as usize;
            let step = (h - 2. * rail) / n as f32;
            for i in 0..n {
                let z = b + rail + i as f32 * step;
                bar(l + rail, r - rail, z, z + step * 0.75, 0., 1.25);
            }
            return;
        }
        let panels = match style.kind {
            11 => 2,
            12 => 3,
            _ => 1,
        };
        let hung = style.kind == 7;
        let panel = (width - rail * 2.) / panels as f32;
        for i in 0..panels {
            let a = l + rail + panel * i as f32;
            let end = a + panel;
            let low = b + rail;
            let high = t - rail;
            let mid = (low + high) * 0.5;
            if i > 0 {
                bar(a - rail, a + rail, low, high, 0., 2.2);
            }
            if hung {
                bar(a, end, mid - rail * 0.8, mid + rail * 0.8, 0., 2.2);
            }
            if custom {
                continue;
            }
            // Prairie-style lights outline the perimeter of the upper sash.
            let sashes = if hung { 2 } else { 1 };
            for sash in 0..sashes {
                if style.prairie && hung && sash == 0 {
                    continue;
                }
                let bottom = if sash == 0 { low } else { mid + rail * 0.8 };
                let high = if hung && sash == 0 {
                    mid - rail * 0.8
                } else {
                    high
                };
                let half_bar = (rail * 0.32).clamp(0.4, 0.625);
                for (n, vertical) in [(style.bars[0], true), (style.bars[1], false)] {
                    let (from, to) = if vertical { (a, end) } else { (bottom, high) };
                    let prairie = style.prairie && n >= 3;
                    // A top-row pattern uses only the highest line of the
                    // equal-spacing grid (e.g. four divisions give 4/5).
                    let top_row = style.top_row && !vertical;
                    let count = if prairie {
                        2
                    } else if top_row {
                        n.min(1)
                    } else {
                        n
                    };
                    for k in 0..count {
                        let offset = (to - from) * (k + 1) as f32 / (count + 1) as f32;
                        let margin = ((to - from) * 0.2).min(4.);
                        let v = if top_row {
                            to - (to - from) / (n + 1) as f32
                        } else if !prairie {
                            from + offset
                        } else if k == 0 {
                            from + margin
                        } else {
                            to - margin
                        };
                        if vertical {
                            bar(v - half_bar, v + half_bar, bottom, high, 0., 0.95);
                        } else {
                            bar(a, end, v - half_bar, v + half_bar, 0., 0.95);
                        }
                    }
                }
            }
        }
        profile.solid(
            glass,
            line,
            0.22,
            [l + rail, r - rail],
            [b + rail, t - rail],
            false,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn record(kind: u16, bytes: Data) -> Vec<u8> {
        let mut v = b"\xcd\xab".to_vec();
        v.extend(kind.to_le_bytes());
        v.extend((bytes.len() as u32 + 4).to_le_bytes());
        v.extend(bytes);
        v
    }

    fn lite(left: f32, joined: [bool; 2]) -> Opening<'static> {
        Opening {
            kind: 10,
            spec: &[],
            left,
            right: left + 30.,
            low: 30.,
            high: 90.,
            style: Style {
                kind: 4,
                joined,
                ..Default::default()
            },
        }
    }

    #[test]
    fn mulled_trim_stops_halfway_and_only_on_matching_edges() {
        let mut group = [
            lite(62., [true, false]),
            lite(0., [false, true]),
            lite(31., [true, true]),
            lite(32., [true, false]),
            lite(99., [false, true]),
            lite(143., [true, false]),
        ];
        group[3].high += 5.;
        join_sides(&mut group);
        assert_eq!(group[0].style.joint, [Some(0.5), None]);
        assert_eq!(group[1].style.joint, [None, Some(0.5)]);
        assert_eq!(group[2].style.joint, [Some(0.5); 2]);
        assert!(group[3..].iter().all(|o| o.style.joint == [None; 2]));
    }

    #[test]
    fn top_row_and_hung_grilles_use_distinct_layouts() {
        let line = Line {
            origin: Vec2::zero(),
            dir: Vec2::unit_x(),
            len: 120.,
        };
        let mut o = lite(0., [false; 2]);
        o.style.rail = Some(1.);
        o.style.bars = [0, 4];
        o.style.top_row = true;
        let centers = |o: &Opening| {
            let mut shell = Shell::default();
            shell.window(line, 6., o);
            shell
                .joinery
                .0
                .as_chunks::<36>()
                .0
                .iter()
                .filter(|p| (p[0].z.abs() / 0.0254 - 0.475).abs() < 0.001)
                .map(|p| (p[0].y + p[2].y) * 0.5 / 0.0254)
                .collect::<Vec<_>>()
        };
        let ys = centers(&o);
        assert_eq!(ys.len(), 1);
        assert!((ys[0] - 77.4).abs() < 0.001);
        o.style.top_row = false;
        o.style.kind = 7;
        o.style.bars = [0, 1];
        let ys = centers(&o);
        assert_eq!(ys.len(), 2);
        assert!(ys[0] < 60. && ys[1] > 60.);
    }

    #[test]
    fn casing_resolves_side_and_header_independently() {
        for version in [Revision::X17, Revision::X18] {
            let mut t = vec![0; shape_offset(version) + 66];
            for dim in [52u16, 56, 88, 88, 2, 12, 10, 12] {
                t.extend(dim.to_le_bytes());
            }
            let inside = Casing::read(&t, version, 0, Casing::default());
            let outside = Casing::read(&t, version, 1, Casing::default());
            assert_eq!((inside.width, inside.projection), (Some(3.25), Some(0.625)));
            assert_eq!((outside.width, outside.projection), (Some(3.5), Some(0.75)));
            t.truncate(shape_offset(version) + 66);
            for dim in [0x7ffeu16, 32, 48, 0x7ffe, 0, 0, 0xffff, 0x7ffe] {
                t.extend(dim.to_le_bytes());
            }
            let a = Casing::read(&t, version, 0, inside);
            let b = Casing::read(&t, version, 1, outside);
            assert_eq!(
                (a.width, a.header, a.projection),
                (Some(3.25), Some(3.), None)
            );
            assert_eq!(
                (b.width, b.header, b.projection),
                (Some(2.), Some(5.5), Some(0.75))
            );
        }
    }

    #[test]
    fn blind_requires_a_bounded_treatment_and_category() {
        let mut v = vec![5, 0, 0, 1];
        let desc = record(114, b"Window treatments\0pleated Blinds");
        v.extend(&desc);
        assert_eq!(blind(&v), Some(desc.as_slice()));
        assert!(blind(&v[..v.len() - 1]).is_none());
        v.truncate(4);
        v.extend(record(114, b"Window treatments\0exterior shutter"));
        v.extend(b"blinds");
        assert!(blind(&v).is_none());
    }

    #[test]
    fn glazing_reference_is_bounded_and_inherits_separately_from_frame_paints() {
        let options = |paint: u16| {
            let mut v = vec![0; 23];
            v.extend(paint.to_le_bytes());
            v.extend((-55i64).to_le_bytes());
            v
        };
        let paint = options(579);
        assert_eq!(glass_paint(&paint), Some(579));
        for i in 0..paint.len() {
            assert_eq!(glass_paint(&paint[..i]), None);
        }
        assert_eq!(glass_paint(&options(0x8000)), None);
        assert_eq!(glass_paint(&[paint.clone(), paint.clone()].concat()), None);
        assert_eq!(glass_paint(&record(376, &paint)), None);
        let mut malformed = paint.clone();
        malformed[18] = 8;
        assert_eq!(glass_paint(&malformed), None);
        let mut f = [0; 80];
        f[36] = 5;
        f[12] = 7;
        f[69] = 8;
        let mut defaults = paint;
        defaults.extend(f);
        for revision in [Revision::X17, Revision::X18] {
            let header = record(10, &defaults);
            let lib = symbols::Library::read(&header, None, revision);
            assert_eq!(lib.window_default.glazing, Some(579));
            assert_eq!(
                glass_paint(&options(42)).or(lib.window_default.glazing),
                Some(42)
            );
        }
    }

    #[test]
    fn placed_style_inherits_plan_kind_and_sash_width() {
        let mut s = [0; 80];
        s[36] = 5;
        s[0] = 4;
        s[4] = 24;
        let data = record(10, &s);
        let lib = symbols::Library::read(&data, None, Revision::X17);
        s[0] = 0;
        s[4..6].copy_from_slice(&0x7ffeu16.to_le_bytes());
        let placed = Style::read(&s, Revision::X17, &lib);
        assert_eq!(placed.kind, 4);
        assert_eq!(placed.rail, Some(1.5));
        s[0] = 11;
        s[16] = 4;
        s[30] = 3;
        let placed = Style::read(&s, Revision::X18, &lib);
        assert_eq!(placed.kind, 11);
        assert!(placed.top_row);
        assert_eq!(placed.bars, [0, 4]);
    }

    #[test]
    fn bounded_treatment_preserves_grilles_and_paint() {
        let mut s = [0; 80];
        s[0] = 4;
        s[14] = 1;
        s[16] = 2;
        s[36] = 5;
        s[39] = 1;
        s[69] = 61;
        let mut v = s[..40].to_vec();
        v.extend(record(114, b"blinds"));
        v.extend(&s[40..]);
        assert_eq!(footer(&v), Some(s));
        for i in 0..v.len() {
            assert!(footer(&v[..i]).is_none());
        }
        v[44..48].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(footer(&v).is_none());
    }

    #[test]
    fn legacy_default_and_explicit_operation_survive_variable_tails() {
        let mut d = vec![0; 431];
        d[360] = 7;
        d[371] = 2;
        d[373] = 1;
        d[375..377].fill(1);
        d[396] = 5;
        let mut data = b"\x01\xca\xa2\x09\0\0".to_vec();
        data.extend(record(210, &record(10, &d)));
        let lib = symbols::Library::read(&data, None, Revision::Legacy);
        d[360] = 0;
        assert_eq!(Style::read(&d, Revision::Legacy, &lib).kind, 7);
        d[360] = 10;
        d.splice(150..150, record(93, b"data"));
        assert_eq!(legacy(&d).unwrap().kind, 10);
        let at = d.len() - 29;
        d[at - 1] = 1;
        d.splice(at..at, record(114, b"data"));
        assert_eq!(legacy(&d).unwrap().bars, [2, 1]);
    }

    #[test]
    fn variable_components_follow_style() {
        let mut d = vec![0; 80];
        d[0] = 12;
        d[14] = 1;
        d[16] = 3;
        d[36] = 5;
        assert_eq!(footer(&d).unwrap()[0], 12);
        d.extend([1, 0, 0, 0, 205, 171, 120, 1, 8, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(footer(&d).unwrap()[16], 3);
        d[16] = 99;
        assert!(footer(&d).is_none());
    }
    #[test]
    fn inherited_frame_with_separate_exterior_uses_light_interior() {
        let dark = Some(Srgba::new_opaque(42, 42, 42));
        assert_eq!(
            interior_paint(INHERIT, None, dark),
            Some(Srgba::new_opaque(235, 232, 223))
        );
        assert_eq!(interior_paint(INHERIT, None, None), None);
        assert_eq!(interior_paint(9, None, dark), None);
        assert_eq!(interior_paint(9, dark, dark), dark);
    }
    #[test]
    fn window_paint_follows_wall_direction() {
        let inside = Srgba::new_opaque(239, 218, 190);
        let outside = Srgba::new_opaque(39, 44, 54);
        let line = Line {
            origin: vec2(0., 0.),
            dir: vec2(-1., 0.),
            len: 120.,
        };
        for head in [Head::Circle, Head::Flat] {
            let mut shell = Shell::default();
            let opening = Opening {
                kind: 10,
                spec: &[],
                left: 30.,
                right: 60.,
                low: 36.,
                high: 66.,
                style: Style {
                    frame: Some(inside),
                    trim: Some(outside),
                    head,
                    bars: [1, 1],
                    ..Default::default()
                },
            };
            shell.window(line, 6., &opening);
            let Batch(points, colors) = shell.joinery;
            assert_eq!(points.len(), colors.len());
            assert!(colors.contains(&inside) && colors.contains(&outside));
            for (v, color) in points.iter().zip(colors) {
                assert_eq!(color, if v.z > 0. { outside } else { inside });
            }
        }
    }
    #[test]
    fn circle_reaches_head_only_at_center() {
        let o = Opening {
            kind: 10,
            spec: &[],
            left: 10.,
            right: 42.,
            low: 50.,
            high: 82.,
            style: Style {
                head: Head::Circle,
                ..Default::default()
            },
        };
        assert_eq!(o.span(10.), [66., 66.]);
        assert_eq!(o.span(26.), [50., 82.]);
        let mut cuts = vec![];
        o.add_profile_cuts(&mut cuts);
        assert_eq!(cuts.len(), 23);
    }
}
