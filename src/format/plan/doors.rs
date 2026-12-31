//! Wall openings (9), their plan defaults and optional library panels.
use super::*;
mod hardware;

const DEFAULT_STYLE: usize = 0x7ffe;

#[derive(Clone, Copy)]
pub(super) struct Panel {
    pub leaf: Option<(usize, usize)>,
    pub line: Line,
    pub depth: f32,
    pub low: f32,
    pub high: f32,
    pub section: bool,
    pub inside: usize,
    pub outside: usize,
}

#[derive(Clone, Copy)]
pub(super) struct Style<'a> {
    operation: usize,
    design: usize,
    depth: f32,
    inside: usize,
    outside: usize,
    hardware: usize,
    handles: hardware::Handles<'a>,
    rows: usize,
    mode: usize,
    left: usize,
    right: usize,
    lights: usize,
    inset: bool,
    mesh: Option<Data<'a>>,
}

impl<'a> Style<'a> {
    pub fn read(record: Data<'a>) -> Option<Self> {
        // Variable-length casing and trim data precede this block. Check the
        // whole layout, including the optional child, before trusting counts.
        // Extended opening headers can place a sliding door's style
        // beyond 8 KiB even when its dimensions are already available.
        let head = &record[..record.len().min(16 * 1024)];
        // A zero flag and a wide first dimension occur on inset garage lights.
        memchr::memchr3_iter(1, 2, 3, head)
            .filter_map(|i| i.checked_sub(37))
            .find_map(|b| {
                let depth = f(record, b.checked_sub(36)?);
                let t = record.get(b..)?;
                let operation = u(t, 0);
                let inset = operation == 6 && u(t, 4) == 10 && t.get(16) == Some(&0);
                let design = u(t, 4);
                let rows = u(t, 33);
                let mode = u(t, 37);
                let (left, right) = (u(t, 41), u(t, 45));
                if !(0.125..=8.).contains(&depth)
                    || !matches!(operation, 0 | 3..=10)
                    || !(design <= 16 || design == DEFAULT_STYLE)
                    || !(1..=32).contains(&rows)
                    || !(1..=3).contains(&mode)
                    || left > 16
                    || right > 16
                    || (mode == 3 && !(1..=16).contains(&(left + right)))
                    || !(inset || t.get(16) == Some(&1))
                    || !(1..=8192).contains(&(u(t, 17) & 65535))
                    || !(19..=23)
                        .step_by(2)
                        .all(|p| (1..=512).contains(&(u(t, p) & 65535)))
                {
                    return None;
                }
                let mesh = match t.get(49)? {
                    0 => None,
                    1 if t.get(50..54)? == b"\xcd\xab\x72\0" && u(t, 54) >= 8 => {
                        Some(t.get(50..54usize.checked_add(u(t, 54))?)?)
                    }
                    _ => return None,
                };
                Some(Self {
                    operation,
                    inset,
                    design,
                    depth,
                    rows,
                    mode,
                    left,
                    right,
                    mesh,
                    inside: u(t, 10) & 65535,
                    outside: u(t, 12) & 65535,
                    handles: hardware::Handles::read(&t[50 + mesh.map_or(0, |m| m.len())..])
                        .unwrap_or_default(),
                    hardware: u(t, 14) & 65535,
                    lights: if t[26] == 1 && t[27] <= 1 {
                        u(t, 29).clamp(1, 16)
                    } else {
                        1
                    },
                })
            })
    }

    fn legacy(record: Data<'a>) -> Option<Self> {
        // Legacy operation is a u16 immediately before the swing angle.
        memmem::find_iter(record, b"\xfe\x7f").find_map(|p| {
            let b = p + 2;
            let t = record.get(b..)?;
            let operation = u(t, 0) & 65535;
            let design = u(t, 10) & 65535;
            let depth = (*record.get(b.checked_sub(12)?)? as f32) / 16.;
            if !matches!(operation, 0 | 3..=10)
                || !(0.0..=180.).contains(&f(t, 2))
                || !(design <= 16 || design == DEFAULT_STYLE)
                || !(0.25..=4.).contains(&depth)
                || !(1..=512).contains(&(u(t, 20) & 65535))
                || !(1..=2048).contains(&(u(t, 22) & 65535))
                || !matches!(t.get(31), Some(0 | 1))
            {
                return None;
            }
            Some(Self {
                operation,
                design,
                depth,
                inside: u(t, 14) & 65535,
                outside: u(t, 16) & 65535,
                handles: Default::default(),
                hardware: u(t, 18) & 65535,
                rows: 1,
                mode: 2,
                left: 0,
                right: 0,
                lights: 1,
                inset: false,
                mesh: None,
            })
        })
    }

    fn inherit(mut self, defaults: &[Self]) -> Self {
        // Interior and exterior doors can share the same operation code.
        // Prefer the matching leaf thickness, then the presence of a mesh.
        let Some(base) = defaults
            .iter()
            .filter(|d| d.operation == self.operation)
            .min_by_key(|d| {
                (
                    (d.depth - self.depth).abs() > 0.01,
                    d.mesh.is_some() != self.mesh.is_some(),
                )
            })
        else {
            return self;
        };
        for (id, fallback) in [
            (&mut self.inside, base.inside),
            (&mut self.outside, base.outside),
            (&mut self.hardware, base.hardware),
        ] {
            if *id == INHERIT {
                *id = fallback;
            }
        }
        self.handles.inherit(base.handles);
        if self.design == DEFAULT_STYLE {
            self.design = base.design;
        }
        if self.mesh.is_none() && self.design == 2 && base.design == 2 {
            self.mesh = base.mesh;
        }
        self
    }

    fn leaves(&self, width: f32) -> usize {
        match self.operation {
            0 => 0,
            6 | 8 | 10 => 1,
            3 if self.mode == 3 => self.left + self.right,
            5 if self.left + self.right >= 4 => 4,
            5 if width > 48. => 4,
            5 | 3 => 2,
            _ if self.mode == 1 => 1,
            _ if width > 48. => 2,
            _ => 1,
        }
    }
}

fn spans_midpoint(o: &Opening, profiles: &[(Vec2, Vec2)]) -> bool {
    let x = (o.left + o.right) * 0.5;
    let z = (o.low + o.high) * 0.5;
    let mut top = f32::NEG_INFINITY;
    let mut bottom = f32::INFINITY;
    for &(range, h) in profiles {
        if range.x <= x && range.y >= x {
            let y = h.x + (h.y - h.x) * (x - range.x) / (range.y - range.x);
            top = top.max(y);
            bottom = bottom.min(y);
        }
    }
    bottom >= top || (bottom..=top).contains(&z)
}

// Track just the uninterrupted spans on the wall that owns the trim.
pub(super) struct Base {
    axis: Line,
    radius: f32,
    z: f32,
}

struct End {
    center: Vec2,
    outward: Vec2,
    radius: f32,
    low: f32,
    high: f32,
}

impl Base {
    fn wrap(&self, end: &End, casing: &mut Batch) {
        let v = end.center - self.axis.origin;
        let x = v.dot(self.axis.dir);
        let across = self.axis.dir.perp_dot(end.outward);
        let projection = end.radius - self.radius;
        let half_width = end.radius + 0.5;
        if self.axis.dir.dot(end.outward).abs() > 0.001
            || self.axis.dir.perp_dot(v).abs() > 0.05
            || x - half_width < 0.
            || x + half_width > self.axis.len
            || end.low > self.z + 0.05
            || end.high < self.z + 4.
            || !(0.45..=2.5).contains(&projection)
        {
            return;
        }
        // Return the half-inch base around the thicker end on its exposed
        // side only. Keep the opposite face and any nearby casings clear.
        let line = Line {
            origin: self
                .axis
                .at(0., across.signum() * (self.radius + 0.5 + projection * 0.5)),
            ..self.axis
        };
        casing.solid(
            line,
            projection,
            [x - half_width, x + half_width],
            [self.z; 2],
            [self.z + 4.; 2],
        );
    }
}

// A short, blank return beside a jamb can have no door of its own.
// Follow only the base on the door side, stopping at the free end.
fn short_return(
    wall: &crate::model::Wall,
    base: &Base,
    source: &crate::model::Wall,
) -> Option<(Line, f32)> {
    if !wall.openings.is_empty() || wall.length > 36. || wall.depth > 7. {
        return None;
    }
    let origin = vec2(wall.origin[0] as f32, wall.origin[1] as f32);
    let dir = vec2(wall.direction[0] as f32, wall.direction[1] as f32);
    let len = wall.length as f32;
    let r = wall.depth as f32 * 0.5;
    let start = base.radius + 0.5;
    if len < start + r || dir.dot(base.axis.dir).abs() > 0.001 {
        return None;
    }
    let (a, d) = if base.axis.dir.perp_dot(origin - base.axis.origin).abs() < 0.05 {
        (origin, dir)
    } else {
        (origin + dir * len, -dir)
    };
    let delta = a - base.axis.origin;
    let x = base.axis.dir.dot(delta);
    let gaps = [x - r, base.axis.len - x - r];
    if base.axis.dir.perp_dot(delta).abs() > 0.05 || gaps[0].min(gaps[1]) < 0.5 {
        return None;
    }
    let near = |i: usize| {
        let point = base.axis.at(i as f32 * base.axis.len, 0.);
        let v = point - vec2(source.origin[0] as f32, source.origin[1] as f32);
        let along = v.dot(base.axis.dir);
        gaps[i] <= 6.
            && source.openings.iter().any(|o| {
                if o.kind != OpeningKind::Door {
                    return false;
                }
                let Some(edge) = (if i == 0 {
                    o.sections.last()
                } else {
                    o.sections.first()
                }) else {
                    return false;
                };
                (edge[1] as f32 - base.z).abs() < 0.05
                    && ((edge[0] as f32 - along).abs() - 3.).abs() < 0.05
            })
    };
    let side = match (near(0), near(1)) {
        (true, false) => -base.axis.dir,
        (false, true) => base.axis.dir,
        _ => return None,
    };
    let mut covered = 0.;
    wall.strips(|span, low, high| {
        if span[0] as f32 <= covered + 0.02
            && low.iter().all(|h| (*h as f32 - base.z).abs() < 0.05)
            && high.iter().all(|h| *h as f32 >= base.z + 60.)
        {
            covered = covered.max(span[1] as f32);
        }
    });
    if covered < len + r - 0.02 {
        return None;
    }
    Some((
        Line {
            origin: a + d * start,
            dir: d,
            len: len + r - start,
        },
        d.perp_dot(side).signum(),
    ))
}

fn return_trim(walls: &[crate::model::Wall], assemblies: &mut [WallBatches]) {
    let mut runs = vec![];
    for (i, wall) in walls.iter().enumerate() {
        if !wall.openings.is_empty()
            || wall.length > 36.
            || !assemblies[i].finishes.windows(2).all(|w| w[0] == w[1])
        {
            continue;
        }
        let mut matches = assemblies.iter().zip(walls).flat_map(|(a, w)| {
            a.bases
                .iter()
                .filter_map(move |b| short_return(wall, b, w).map(|(line, side)| (line, side, b.z)))
        });
        let Some((line, side, z)) = matches.next() else {
            continue;
        };
        let tip = line.at(line.len, 0.);
        if matches.next().is_some()
            || walls.iter().enumerate().any(|(j, other)| {
                let v = tip - vec2(other.origin[0] as f32, other.origin[1] as f32);
                let d = vec2(other.direction[0] as f32, other.direction[1] as f32);
                let margin = (wall.depth + other.depth) as f32 * 0.5 + 0.5;
                i != j
                    && d.perp_dot(v).abs() <= margin
                    && (-margin..=other.length as f32 + margin).contains(&d.dot(v))
            })
        {
            continue;
        }
        runs.push((i, line, side, z));
    }
    for (i, line, side, z) in runs {
        let r = walls[i].depth as f32 * 0.5;
        let along = Line {
            origin: line.at(0., side * (r + 0.25)),
            ..line
        };
        let cap = Line {
            origin: line.at(0., side * 0.25),
            ..line
        };
        let batch = &mut assemblies[i].casing;
        batch.solid(along, 0.5, [0., line.len], [z; 2], [z + 4.; 2]);
        batch.solid(
            cap,
            2. * r + 0.5,
            [line.len, line.len + 0.5],
            [z; 2],
            [z + 4.; 2],
        );
    }
}

pub(super) fn wrap_bases(walls: &[crate::model::Wall], assemblies: &mut [WallBatches]) {
    return_trim(walls, assemblies);
    let mut ends = Vec::new();
    for wall in walls.iter().filter(|w| w.openings.is_empty()) {
        let origin = vec2(wall.origin[0] as f32, wall.origin[1] as f32);
        let dir = vec2(wall.direction[0] as f32, wall.direction[1] as f32);
        let radius = wall.depth * 0.5;
        wall.strips(|range, lo, hi| {
            for (i, x, tip, outward) in [
                (0, 0., -radius, -dir),
                (1, wall.length, wall.length + radius, dir),
            ] {
                if (range[i] - tip).abs() < 0.01 {
                    ends.push(End {
                        center: origin + dir * x as f32,
                        outward,
                        radius: radius as f32,
                        low: lo[i] as f32,
                        high: hi[i] as f32,
                    });
                }
            }
        });
    }
    for a in assemblies {
        for base in &a.bases {
            for end in &ends {
                base.wrap(end, &mut a.casing);
            }
        }
    }
}

// Estimate trim on interior partitions with ordinary door openings.
// Divide the available wall between neighboring jambs. Stop baseboards
// at all low openings, including sidelights, voids and full-height glass.
fn trim(
    batch: &mut Batch,
    bases: &mut Vec<Base>,
    wall: &wall_layers::Wall,
    holes: &[Opening],
    doors: &[&Opening],
) {
    let line = wall.axis;
    let len = line.len;
    let Some(z) = doors.first().map(|o| o.low) else {
        return;
    };
    let mut base = vec![];
    for o in doors {
        let mut left = o.left.min(3.);
        let mut right = (len - o.right).min(3.);
        let mut header = 3.5f32;
        for h in holes {
            if std::ptr::eq(*o, h) || h.high <= o.low {
                continue;
            }
            if h.right <= o.left {
                left = left.min((o.left - h.right) / 2.);
            } else if h.left >= o.right {
                right = right.min((h.left - o.right) / 2.);
            } else if h.low >= o.high {
                header = header.min(h.low - o.high);
            }
        }
        let a = o.left - left.max(0.);
        let b = o.right + right.max(0.);
        // The wall end, narrow frame and the original casing all
        // ended on the same plane. Return the casing slightly over
        // the jamb and head to give the reveal a single visible face.
        let lip = 0.125_f32.min((o.right - o.left) * 0.05);
        let head = if header > 0.01 { o.high - lip } else { o.high };
        for (x, y) in [(a, o.left + lip), (o.right - lip, b)] {
            if y > x + 0.01 {
                batch.solid(line, wall.depth + 1.5, [x, y], [o.low; 2], [head; 2]);
            }
        }
        if header > 0.01 {
            batch.solid(
                line,
                wall.depth + 1.5,
                [a, b],
                [head; 2],
                [o.high + header; 2],
            );
        }
        base.push((a, b));
    }
    if doors.iter().any(|o| (o.low - z).abs() > 0.1) {
        return;
    }
    base.extend(
        holes
            .iter()
            .filter(|o| o.low < z + 4. && o.high > z)
            .map(|o| (o.left, o.right)),
    );
    base.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut x = 0f32;
    for (a, b) in base.into_iter().chain([(len, len)]) {
        let end = a.min(len);
        if end > x + 0.01 {
            bases.push(Base {
                axis: Line {
                    origin: line.at(x, 0.),
                    len: end - x,
                    ..line
                },
                radius: wall.depth * 0.5,
                z,
            });
            batch.solid(line, wall.depth + 1., [x, end], [z; 2], [z + 4.; 2]);
        }
        x = x.max(b);
    }
}

impl Shell {
    pub(super) fn interior_trim(
        &mut self,
        wall: &wall_layers::Wall,
        holes: &[Opening],
        version: Revision,
    ) {
        if version == Revision::Legacy
            || wall.inside.id != wall.outside.id
            || wall.lower.is_some()
            || holes.len() > 128
        {
            return;
        }
        let doors: Vec<_> = holes
            .iter()
            .filter(|o| {
                o.kind == 9
                    && o.high - o.low >= 60.
                    && o.left >= 0.
                    && o.right <= wall.axis.len
                    && Style::read(o.spec).is_some_and(|s| matches!(s.operation, 0 | 4 | 5 | 7))
            })
            .collect();
        trim(&mut self.casing, &mut self.bases, wall, holes, &doors);
    }

    pub(super) fn door(
        &mut self,
        wall: &wall_layers::Wall,
        o: &Opening,
        profiles: &[(Vec2, Vec2)],
        lib: &symbols::Library,
        version: Revision,
    ) {
        let line = wall.axis;
        let (l, r, low, high) = (o.left, o.right, o.low, o.high);
        let width = r - l;
        let height = high - low;
        let decoded = if version == Revision::Legacy {
            Style::legacy(o.spec)
        } else {
            Style::read(o.spec)
        };
        let legacy_garage =
            version == Revision::Legacy && memmem::find(o.spec, b"Garage Door").is_some();
        let style = decoded
            .map(|s| s.inherit(&lib.door_defaults))
            .unwrap_or_else(|| {
                let sliding = memmem::find(o.spec, b"Sliding Door").is_some();
                let garage = legacy_garage || memmem::find(o.spec, b"Panel Garage Door").is_some();
                let glazed = sliding
                    || memmem::find(o.spec, b"ENTRY DOOR").is_some()
                    || (width >= 60. && height >= 84. && wall.inside.id != wall.outside.id);
                Style {
                    operation: if garage {
                        6
                    } else if sliding {
                        3
                    } else {
                        7
                    },
                    design: if glazed { 10 } else { 1 },
                    depth: 1.75,
                    inside: INHERIT,
                    outside: INHERIT,
                    hardware: INHERIT,
                    handles: Default::default(),
                    rows: (height / 22.).round().clamp(2., 32.) as usize,
                    mode: 2,
                    left: 0,
                    right: 0,
                    lights: 1,
                    inset: false,
                    mesh: (!garage).then_some(o.spec),
                }
            });
        let garage = style.operation == 6;
        // Foundation cutouts repeat the garage opening with extra clearance.
        // Its wall still needs the cut, but only the host gets a door.
        let has_host = spans_midpoint(o, profiles);
        if garage && !has_host {
            return;
        }
        if style.operation == 0 && height < 48. {
            return;
        }
        let mut bar = |a, b, c, d| {
            self.frames
                .solid(line, wall.depth + 0.5, [a, b], [c; 2], [d; 2])
        };
        bar(l - 1., l, low, high);
        bar(r, r + 1., low, high);
        bar(l - 1., r + 1., high, high + 1.);
        let count = style.leaves(width);
        if count == 0 {
            return;
        }
        let rows = if legacy_garage {
            (height / 22.).round().clamp(2., 32.) as usize
        } else if garage {
            style.rows
        } else {
            1
        };
        let w = width / count as f32;
        let h = height / rows as f32;
        if style.operation == 9 {
            let track = Line {
                origin: line.at(0., wall.depth * 0.5 + 1.),
                ..line
            };
            self.frames.solid(
                track,
                1.,
                [l - w * 0.5, r + w * 0.5],
                [high + 2.; 2],
                [high + 3.5; 2],
            );
        }
        let door = self
            .panels
            .owner
            .filter(|_| style.operation != 8)
            .map(|wall| {
                let id = self.door_base + self.assemblies.len();
                self.assemblies.push(Door {
                    wall,
                    has_host,
                    motion: match style.operation {
                        3 => DoorMotion::Bypass,
                        4 | 9 => DoorMotion::Slide,
                        5 => DoorMotion::Fold,
                        6 => DoorMotion::Overhead,
                        _ => DoorMotion::Swing,
                    },
                    height: height * 0.0254,
                    reversed: style.left != 0,
                    leaves: vec![],
                });
                id
            });
        for i in 0..count {
            let offset = match style.operation {
                3 => {
                    (if (i + style.right).is_multiple_of(2) {
                        0.5
                    } else {
                        -0.5
                    }) * (style.depth + 0.125)
                }
                9 => (wall.depth + style.depth) * 0.5 + 0.375,
                _ => 0.,
            };
            let axis = Line {
                origin: line.at(l + i as f32 * w, offset),
                len: w,
                ..line
            };
            if let Some(id) = door {
                self.assemblies[id - self.door_base]
                    .leaves
                    .push([0., w].map(|x| world(axis.at(x, 0.), low)));
            }
            let start = self.doors.0.len();
            let glass = self.glass.0.len();
            for j in 0..rows {
                let z = low + j as f32 * h;
                let panel = Panel {
                    leaf: door.map(|id| (id, i)),
                    line: axis,
                    depth: style.depth,
                    low: z,
                    high: z + h,
                    section: rows > 1,
                    inside: style.inside,
                    outside: style.outside,
                };
                if !style
                    .mesh
                    .is_some_and(|mesh| self.panels.door(mesh, lib, panel))
                {
                    self.door_panel(
                        panel,
                        &style,
                        lib,
                        legacy_garage && j + 1 == rows,
                        j + 2 == rows,
                    );
                }
            }
            self.door_baseline
                .0
                .extend_from_slice(&self.doors.0[start..]);
            if !matches!(style.operation, 6 | 8) && height >= 60. && w >= 12. {
                let end = if count > 1 {
                    i < count / 2
                } else {
                    style.left == 0
                };
                let mount = hardware::Mount {
                    axis,
                    low,
                    end,
                    style: &style,
                };
                let baseline_start = self.door_baseline.0.len();
                mount.baseline(&mut self.door_baseline);
                // Bound amplification when the same symbol is referenced
                // many times on a floor. Retain the small legacy proxy beyond it.
                if self.hardware_vertices < 2_000_000 {
                    let before = self.doors.0.len();
                    mount.draw(&mut self.doors, lib, height);
                    self.hardware_vertices += self.doors.0.len() - before;
                } else {
                    self.doors
                        .0
                        .extend_from_slice(&self.door_baseline.0[baseline_start..]);
                    self.doors
                        .1
                        .resize(self.doors.0.len(), lib.hardware_color(style.hardware));
                }
            }
            if let Some(door) = door {
                for (spans, vertices) in [
                    (&mut self.door_spans, start..self.doors.0.len()),
                    (&mut self.glass_spans, glass..self.glass.0.len()),
                ] {
                    if !vertices.is_empty() {
                        spans.push(LeafSpan {
                            door,
                            leaf: i,
                            vertices,
                        });
                    }
                }
            }
        }
    }

    fn door_panel(
        &mut self,
        panel: Panel,
        style: &Style,
        lib: &symbols::Library,
        top_lights: bool,
        penultimate: bool,
    ) {
        let Panel {
            line,
            depth,
            low,
            high,
            ..
        } = panel;
        let w = line.len;
        let garage = style.operation == 6;
        let glazed =
            matches!(style.design, 10 | 14) || matches!(style.operation, 8 | 10) || top_lights;
        let inside = lib
            .paint(panel.inside)
            .unwrap_or(Srgba::new_opaque(204, 198, 184));
        let outside = lib.paint(panel.outside).unwrap_or(inside);
        let mut rail = |a, b, c, d| {
            self.doors.solid(line, depth, [a, b], [c; 2], [d; 2]);
            let start = self.doors.1.len();
            self.doors.1.resize(start + 6, inside);
            self.doors.1.resize(start + 36, outside);
        };
        if style.inset && penultimate && w >= 48. && high - low > 10. {
            // A solid overhead door can carry a narrow band of inset panes.
            let banks = if w > 144. { 2 } else { 1 };
            let span = w / banks as f32;
            let margin = (span / 6.).min(18.);
            rail(0., w, low, low + 4.);
            rail(0., w, high - 4., high);
            for i in 0..banks {
                let a = span * i as f32;
                let b = a + span;
                rail(a, a + margin, low + 4., high - 4.);
                rail(b - margin, b, low + 4., high - 4.);
                for k in 1..3 {
                    let x = a + margin + (span - 2. * margin) * k as f32 / 3.;
                    rail(x - 0.75, x + 0.75, low + 4., high - 4.);
                }
                self.glass.solid(
                    line,
                    0.3,
                    [a + margin, b - margin],
                    [low + 4.; 2],
                    [high - 4.; 2],
                );
            }
        } else if style.design == 14 || style.operation == 10 {
            self.glass.solid(line, depth, [0., w], [low; 2], [high; 2]);
        } else if glazed && !style.inset && w > 8. && high - low > 12. {
            let cols = if top_lights {
                (w / 24.).round().max(1.) as usize
            } else {
                1
            };
            let side = if garage { 1. } else { 3. };
            let sill = low + if garage { 1. } else { 7. };
            let head = high - if garage { 1. } else { 4. };
            rail(0., w, low, sill);
            rail(0., w, head, high);
            for col in 0..cols {
                let a = col as f32 * w / cols as f32;
                let b = (col + 1) as f32 * w / cols as f32;
                rail(a, a + side, sill, head);
                rail(b - side, b, sill, head);
                for k in 1..style.lights {
                    let z = sill + (head - sill) * k as f32 / style.lights as f32;
                    rail(a + side, b - side, z - 0.5, z + 0.5);
                }
                self.glass
                    .solid(line, 0.3, [a + side, b - side], [sill; 2], [head; 2]);
            }
        } else {
            let gap = if garage { 0.06 } else { 0.04 };
            rail(gap, w - gap, low + gap, high - gap);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(operation: u8, design: u8) -> Vec<u8> {
        let mut data = vec![0; 86];
        data[..8].copy_from_slice(&1.75f64.to_le_bytes());
        let t = &mut data[36..];
        t[0] = operation;
        t[4] = design;
        t[16] = 1;
        for i in (17..=23).step_by(2) {
            t[i] = 64;
        }
        t[33] = 4;
        t[37] = 2;
        data
    }

    #[test]
    fn knob_offsets_are_measured_from_each_latch_edge_and_leaf_bottom() {
        let mut d = record(7, 1);
        d.extend(7u32.to_le_bytes());
        for id in 0..7u32 {
            d.extend(id.to_le_bytes());
            d.extend(2u16.to_le_bytes());
        }
        d.extend([0; 7]);
        d.extend((3u16 * 16).to_le_bytes());
        d.extend((42u16 * 16).to_le_bytes());
        let shell = draw(&d, 64., 96.);
        let hardware = shell
            .doors
            .0
            .iter()
            .map(|&p| p / 0.0254)
            .filter(|p| p.z.abs() > 0.88)
            .collect::<Vec<_>>();
        for side in [-1., 1.] {
            for x in [29., 35.] {
                let pts = hardware
                    .iter()
                    .copied()
                    .filter(|p| p.z * side > 0. && (p.x - x).abs() < 1.5)
                    .collect::<Vec<_>>();
                assert!(pts.len() > 200);
                let bounds = AxisAlignedBoundingBox::new_with_positions(&pts);
                let center = (bounds.min() + bounds.max()) * 0.5;
                assert!((center.x - x).abs() < 0.001);
                assert!((center.y - 42.).abs() < 0.001);
                assert!((bounds.size().z - 2.61).abs() < 0.01);
            }
        }
        // Truncated hardware must leave the panel readable.
        d.pop();
        assert!(Style::read(&d).is_some());
        let shell = draw(&d, 64., 96.);
        assert_eq!(shell.door_baseline.0.len(), 216);
        assert!(
            shell
                .doors
                .0
                .iter()
                .all(|p| p.z.abs() < 0.023 || p.y < 0.96)
        );
    }

    #[test]
    fn long_header_retains_glazed_sliding_leaves() {
        let mut d = vec![0; 8500];
        d.extend(record(3, 10));
        let style = Style::read(&d).unwrap();
        assert_eq!(
            (style.operation, style.design, style.leaves(72.)),
            (3, 10, 2)
        );
        assert!(!draw(&d, 72., 96.).glass.0.is_empty());
        d.pop();
        assert!(Style::read(&d).is_none());
    }

    #[test]
    fn short_return_requires_a_free_end_and_a_nearby_casing() {
        use crate::model::{Profile, Wall};
        let wall = Wall {
            origin: [20., 0.],
            direction: [0., 1.],
            length: 25.,
            depth: 4.5,
            profiles: [0., 90.]
                .map(|h| Profile {
                    along: [-2.25, 27.25],
                    heights: [h; 2],
                })
                .to_vec(),
            openings: vec![],
        };
        let source = Wall {
            origin: [0., 0.],
            direction: [1., 0.],
            length: 90.,
            depth: 12.,
            openings: vec![crate::model::Opening {
                kind: OpeningKind::Door,
                sections: vec![[28., 0., 80.], [60., 0., 80.]],
            }],
            ..wall.clone()
        };
        let base = Base {
            axis: Line {
                origin: Vec2::zero(),
                dir: Vec2::unit_x(),
                len: 25.,
            },
            radius: 6.,
            z: 0.,
        };
        let (line, sign) = short_return(&wall, &base, &source).unwrap();
        assert_eq!(line.at(line.len, 0.), vec2(20., 27.25));
        assert_eq!(sign, -1.);
        let mut reversed = wall.clone();
        reversed.direction = [0., -1.];
        reversed.origin[1] = 25.;
        assert_eq!(short_return(&reversed, &base, &source).unwrap().1, sign);
        reversed.profiles[0].heights = [6., 6.];
        assert!(short_return(&reversed, &base, &source).is_none());
        let mut far = wall.clone();
        far.origin[0] = 7.;
        assert!(short_return(&far, &base, &source).is_none());
        let mut other = source.clone();
        other.origin[1] = 25.;
        other.openings.clear();
        let mut shell = Shell::default();
        let mut parts: Vec<_> = (0..3)
            .map(|i| WallBatches::take(&mut shell, ObjectId::Part(i)))
            .collect();
        parts[1].bases.push(base);
        return_trim(&[wall.clone(), source.clone(), other], &mut parts);
        assert!(parts[0].casing.0.is_empty());
        return_trim(&[wall, source], &mut parts[..2]);
        assert_eq!(parts[0].casing.0.len(), 72);
        assert!(parts[1].casing.0.is_empty());
    }

    #[test]
    fn projecting_wall_end_gets_a_return_only_on_the_exposed_side() {
        let base = Base {
            axis: Line {
                origin: vec2(2., 10.),
                dir: Vec2::unit_x(),
                len: 48.,
            },
            radius: 2.25,
            z: 96.,
        };
        let mut end = End {
            center: vec2(18., 10.),
            outward: Vec2::unit_y(),
            radius: 3.25,
            low: 96.,
            high: 190.,
        };
        let mut batch = Batch::default();
        for sign in [-1., 1.] {
            end.outward = Vec2::unit_y() * sign;
            base.wrap(&end, &mut batch);
            assert_eq!(batch.0.len(), 36);
            assert!(
                batch
                    .0
                    .iter()
                    .all(|p| ((-p.z / 0.0254 - 10.) * sign - 3.25).abs() < 0.501)
            );
            batch.0.clear();
        }
        base.wrap(
            &End {
                center: vec2(4., 10.),
                ..end
            },
            &mut batch,
        );
        base.wrap(
            &End {
                center: vec2(18., 12.),
                ..end
            },
            &mut batch,
        );
        base.wrap(
            &End {
                radius: 2.25,
                ..end
            },
            &mut batch,
        );
        base.wrap(&End { low: 99., ..end }, &mut batch);
        base.wrap(
            &End {
                outward: Vec2::unit_x(),
                ..end
            },
            &mut batch,
        );
        assert!(batch.0.is_empty());
    }
    #[test]
    fn casing_shares_narrow_gaps_and_baseboards_stop_at_glass() {
        let finish = wall_layers::Finish {
            id: 55,
            color: Srgba::WHITE,
        };
        let wall = wall_layers::Wall {
            axis: Line {
                origin: vec2(0., 0.),
                dir: Vec2::unit_x(),
                len: 120.,
            },
            depth: 5.,
            inside: finish,
            outside: finish,
            lower: None,
        };
        let opening = |kind, left, right| Opening {
            kind,
            spec: &[],
            style: Default::default(),
            left,
            right,
            low: 10.,
            high: 90.,
        };
        let holes = [
            opening(9, 12., 44.),
            opening(9, 46., 78.),
            opening(10, 95., 110.),
        ];
        let mut batch = Batch::default();
        trim(
            &mut batch,
            &mut vec![],
            &wall,
            &holes,
            &[&holes[0], &holes[1]],
        );
        let bars: Vec<_> = batch
            .0
            .as_chunks::<36>()
            .0
            .iter()
            .map(|pts| {
                let bounds = AxisAlignedBoundingBox::new_with_positions(pts);
                (
                    (bounds.min().x / 0.0254).round() as i32,
                    (bounds.max().x / 0.0254).round() as i32,
                )
            })
            .collect();
        assert_eq!(
            bars,
            [
                (9, 12),
                (44, 45),
                (9, 45),
                (45, 46),
                (78, 81),
                (45, 81),
                (0, 9),
                (81, 95),
                (110, 120)
            ]
        );
        // Both sides and the underside of the header cover the
        // former coincident wall caps without lowering the sill.
        let first = AxisAlignedBoundingBox::new_with_positions(&batch.0[..36]);
        let second = AxisAlignedBoundingBox::new_with_positions(&batch.0[36..72]);
        let head = AxisAlignedBoundingBox::new_with_positions(&batch.0[72..108]);
        assert_eq!(first.max().x, 12.125 * 0.0254);
        assert_eq!(second.min().x, 43.875 * 0.0254);
        assert_eq!(first.min().y, 10. * 0.0254);
        assert_eq!(head.min().y, 89.875 * 0.0254);
        assert_eq!(first.max().y, head.min().y);
        let mut no_doors = Batch::default();
        trim(&mut no_doors, &mut vec![], &wall, &holes, &[]);
        assert!(no_doors.0.is_empty());
    }
    #[test]
    fn count_uses_operation_and_override_before_width() {
        let mut d = record(7, 1);
        assert_eq!(Style::read(&d).unwrap().leaves(53.), 2);
        d[36 + 37] = 1;
        assert_eq!(Style::read(&d).unwrap().leaves(60.), 1);
        for (op, width, expected) in [
            (0, 72., 0),
            (8, 24., 1),
            (6, 84., 1),
            (5, 50., 4),
            (5, 32., 2),
        ] {
            assert_eq!(Style::read(&record(op, 2)).unwrap().leaves(width), expected);
        }
        for (l, r) in [(0, 4), (3, 0), (2, 2)] {
            let mut d = record(3, 10);
            d[36 + 37] = 3;
            d[36 + 41] = l;
            d[36 + 45] = r;
            assert_eq!(Style::read(&d).unwrap().leaves(168.), usize::from(l + r));
        }
    }

    #[test]
    fn descriptors_stop_before_hardware_and_counts_are_bounded() {
        let mut d = record(6, 2);
        d[36 + 49] = 1;
        d.extend(b"\xcd\xab\x72\0\x08\0\0\0test");
        d.extend(b"more");
        assert_eq!(Style::read(&d).unwrap().mesh.unwrap().len(), 12);
        for n in 0..98 {
            assert!(Style::read(&d[..n]).is_none());
        }
        d[36 + 33] = 255;
        assert!(Style::read(&d).is_none());
        let mut d = record(3, 10);
        d[36 + 37] = 3;
        assert!(Style::read(&d).is_none());
        d[36 + 41] = 17;
        assert!(Style::read(&d).is_none());
    }

    fn draw(d: Data, width: f32, top: f32) -> Shell {
        let finish = wall_layers::Finish {
            id: 1,
            color: Srgba::WHITE,
        };
        let wall = wall_layers::Wall {
            axis: Line {
                origin: vec2(0., 0.),
                dir: vec2(1., 0.),
                len: width,
            },
            depth: 6.,
            inside: finish,
            outside: finish,
            lower: None,
        };
        let o = Opening {
            spec: d,
            kind: 9,
            style: Default::default(),
            left: 0.,
            right: width,
            low: 0.,
            high: 96.,
        };
        let mut shell = Shell::default();
        let profiles = [-10., top].map(|z| (vec2(0., width), vec2(z, z)));
        shell.door(
            &wall,
            &o,
            &profiles,
            &symbols::Library::read(&[], None, Revision::X17),
            Revision::X17,
        );
        assert_eq!(shell.doors.0.len(), shell.doors.1.len());
        shell
    }

    #[test]
    fn openings_and_foundation_cutouts_do_not_emit_leaves() {
        let passage = draw(&record(0, 2), 60., 120.);
        assert!(passage.doors.0.is_empty() && passage.glass.0.is_empty());
        assert!(!passage.frames.0.is_empty());
        let slab = record(6, 1);
        let basement = draw(&slab, 216., 3.);
        assert!(basement.doors.0.is_empty() && basement.frames.0.is_empty());
        let host = draw(&slab, 216., 120.);
        assert_eq!(host.doors.0.len(), 4 * 36);
        assert!(host.glass.0.is_empty());
    }
    #[test]
    fn inset_lights_and_sliding_tracks() {
        let mut inset = record(6, 10);
        inset[36 + 16] = 0;
        let garage = draw(&inset, 216., 120.);
        assert_eq!(garage.glass.0.len(), 2 * 36);
        assert!(
            garage
                .glass
                .0
                .iter()
                .all(|p| (48. * 0.0254..72. * 0.0254).contains(&p.y))
        );
        let mut slider = record(3, 10);
        slider[36 + 37] = 3;
        slider[36 + 45] = 4;
        let shell = draw(&slider, 168., 120.);
        assert_eq!(shell.glass.0.len(), 4 * 36);
        assert!(shell.glass.0[0].z * shell.glass.0[36].z < 0.);
    }
    #[test]
    fn legacy_cased_opening_uses_short_fields() {
        let mut d = [0; 44];
        d[0] = 22;
        d[10..12].copy_from_slice(&[254, 127]);
        d[14..22].copy_from_slice(&90f64.to_le_bytes());
        d[22..24].copy_from_slice(&[254, 127]);
        d[32] = 64;
        d[34] = 128;
        let s = Style::legacy(&d).unwrap();
        assert_eq!(s.depth, 1.375);
        assert_eq!(s.leaves(42.), 0);
        assert!(Style::legacy(&d[..43]).is_none());
    }
}
