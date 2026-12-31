//! Cabinet front layouts (62) contain nested rows and columns. Dimensions
//! are stored in sixteenths of an inch, unlike the placement coordinates.
use super::*;

#[derive(Clone, Copy)]
struct Section<'a> {
    kind: usize,
    size: f32,
    children: usize,
    appliance: Option<Data<'a>>,
}

fn layout(d: Data<'_>) -> Option<(usize, Vec<Section<'_>>)> {
    let record = records(d)
        .find(|(kind, r)| *kind == 62 && r.len() >= 121 && r[42] == 3)?
        .1;
    let count = u(record, 43);
    if !(1..=64).contains(&count) {
        return None;
    }
    let mut result = vec![];
    let mut remaining = count;
    let mut data = record.get(47..)?;
    while remaining > 0 {
        // Optional per-front overrides and hardware have variable sizes.
        let row = data
            .windows(45)
            .position(|r| r[0] == 1 && r[22] == 254 && (1..=32).contains(&u(r, 23)))?;
        let item = &data[row..];
        let kind = u(item, 23);
        let ticks = u(item, 27);
        let size = match ticks {
            0x7fff_ffff => 0.75,
            0..=8000 => ticks as f32 / 16.,
            _ => return None,
        };
        let children = if matches!(kind, 19 | 20) {
            u(item, 41)
        } else {
            0
        };
        if children > 64 || result.len() >= 256 {
            return None;
        }
        let mut next = 45;
        let appliance = if kind == 15 && item[40..].starts_with(b"\xcd\xab\x7b\0") {
            let size = u(item, 44);
            if size < 8 {
                return None;
            }
            next = 44 + size;
            Some(item.get(40..next)?)
        } else {
            None
        };
        result.push(Section {
            kind,
            size,
            children,
            appliance,
        });
        remaining = remaining - 1 + children;
        data = item.get(next..)?;
    }
    Some((count, result))
}

#[derive(Clone, Copy)]
struct Rect {
    left: f32,
    right: f32,
    bottom: f32,
    top: f32,
}

fn divide<'a>(
    rect: Rect,
    rows: bool,
    count: usize,
    sections: &mut &[Section<'a>],
    out: &mut Vec<(Rect, Section<'a>)>,
    depth: usize,
) -> Option<()> {
    if depth > 8 {
        return None;
    }
    let mut group = Vec::new();
    let mut total = 0.;
    for _ in 0..count {
        let (section, rest) = sections.split_first()?;
        *sections = rest;
        let mut nested = vec![];
        if section.children > 0 {
            divide(
                Rect {
                    left: 0.,
                    right: 1.,
                    bottom: 0.,
                    top: 1.,
                },
                section.kind == 19,
                section.children,
                sections,
                &mut nested,
                depth + 1,
            )?;
        }
        total += section.size;
        group.push((*section, nested));
    }
    if total <= 0. {
        return None;
    }
    let mut pos = 0.;
    for (section, children) in group {
        let start = pos / total;
        pos += section.size;
        let end = pos / total;
        let w = rect.right - rect.left;
        let h = rect.top - rect.bottom;
        let cell = if rows {
            Rect {
                top: rect.top - start * h,
                bottom: rect.top - end * h,
                ..rect
            }
        } else {
            Rect {
                left: rect.left + start * w,
                right: rect.left + end * w,
                ..rect
            }
        };
        if children.is_empty() {
            out.push((cell, section));
        }
        for (r, child) in children {
            let x = |s| cell.left + (cell.right - cell.left) * s;
            let z = |s| cell.bottom + (cell.top - cell.bottom) * s;
            out.push((
                Rect {
                    left: x(r.left),
                    right: x(r.right),
                    bottom: z(r.bottom),
                    top: z(r.top),
                },
                child,
            ));
        }
    }
    Some(())
}

// Use transverse coordinates for the width and the cabinet axis for depth.
fn block(batch: &mut Batch, axis: Line, x: [f32; 2], y: [f32; 2], z: [f32; 2]) {
    if x[1] <= x[0] || y[1] <= y[0] || z[1] <= z[0] {
        return;
    }
    let axis = Line {
        origin: axis.at(0., (x[0] + x[1]) * 0.5),
        ..axis
    };
    batch.solid(axis, x[1] - x[0], y, [z[0]; 2], [z[1]; 2]);
}

impl Interior {
    fn panel(&mut self, axis: Line, r: Rect, kind: usize, slab: bool) {
        let Rect {
            left: l,
            right: r,
            bottom: b,
            top: t,
        } = r;
        let y = axis.len;
        let w = r - l;
        let h = t - b;
        if w < 0.4 || h < 0.4 || matches!(kind, 1 | 12 | 14) {
            return;
        }
        let drawer = matches!(kind, 4 | 5);
        let stile = 2.25f32.min(w * 0.22).min(h * 0.22);
        let framed = !slab && h > 7. && w > 6. && matches!(kind, 5 | 8..=11 | 18);
        block(
            &mut self.fronts,
            axis,
            [l, r],
            [y, y + if framed { 0.45 } else { 0.75 }],
            [b, t],
        );
        if framed {
            for (x, z) in [
                ([l, l + stile], [b, t]),
                ([r - stile, r], [b, t]),
                ([l + stile, r - stile], [b, b + stile]),
                ([l + stile, r - stile], [t - stile, t]),
            ] {
                block(&mut self.fronts, axis, x, [y + 0.45, y + 0.75], z);
            }
        }
        if !matches!(kind, 5 | 8..=11 | 18) || w < 4. || h < 3. {
            return;
        }
        let horizontal = drawer || h < 9.;
        let x = if horizontal {
            (l + r) * 0.5
        } else if kind == 9 {
            l + 1.2
        } else {
            r - 1.2
        };
        let z = if horizontal {
            (b + t) * 0.5
        } else if b > 45. {
            b + 4.
        } else {
            t - 4.
        };
        let span = if horizontal { (w * 0.24).min(3.) } else { 2. };
        let (dx, dz) = if horizontal { (span, 0.) } else { (0., span) };
        for sign in [-1., 1.] {
            let (x, z) = (x + sign * dx, z + sign * dz);
            block(
                &mut self.hardware,
                axis,
                [x - 0.17, x + 0.17],
                [y + 0.75, y + 1.6],
                [z - 0.17, z + 0.17],
            );
        }
        block(
            &mut self.hardware,
            axis,
            [x - dx - 0.23, x + dx + 0.23],
            [y + 1.5, y + 1.9],
            [z - dz - 0.2, z + dz + 0.2],
        );
    }

    pub fn cabinet(&mut self, d: Data, lib: &Library, version: Revision) -> Option<()> {
        let data = placement_data(d)?;
        let (axis, w, h, top) = dimensions(data)?;
        let mut z = top - h;
        let depth = axis.len;
        let base = z.abs() < 2. || (z - f(data, 68)).abs() < 2.;
        let counter = base && (28.0..43.).contains(&h) && depth >= 8. && w >= 4.;
        let layout = layout(data);
        let mut toe = if base && h >= 28. && depth >= 8. {
            4.
        } else {
            0.
        };
        let custom = self.cover_thickness(axis, w, top);
        let cap = custom.unwrap_or(if counter { 1.5 } else { 0. });
        let upper = top - cap;
        // A suspended apron can occupy just the top of a full-height
        // counter envelope. Preserve knee space when the only front is a
        // short false drawer between rails.
        if counter
            && let Some((_, sections)) = &layout
            && let [a, b, c] = sections.as_slice()
            && (a.kind, b.kind, c.kind) == (12, 4, 12)
            && (2.0..10.).contains(&b.size)
        {
            z = upper - a.size - b.size - c.size;
            toe = 0.;
        }
        let half = w * 0.5;
        let offset = match version {
            Revision::X18 => 85,
            Revision::X17 => 84,
            Revision::Legacy => 0,
        };
        let material = |i: usize| {
            if offset == 0 {
                INHERIT
            } else {
                u(data, offset + i * 2) & 65535
            }
        };
        let case = material(1);
        let face = if material(2) == INHERIT {
            case
        } else {
            material(2)
        };
        let slab =
            memmem::find(d, b"Slab Drawer").is_some() || memmem::find(d, b"Slab Door").is_some();
        let mut cells = vec![];
        let bounds = Rect {
            left: -half,
            right: half,
            bottom: z + toe,
            top: upper,
        };
        if let Some((count, sections)) = layout
            && divide(bounds, true, count, &mut sections.as_slice(), &mut cells, 0).is_none()
        {
            cells.clear();
        }
        if cells.is_empty() {
            cells.push((
                bounds,
                Section {
                    kind: 2,
                    size: h,
                    children: 0,
                    appliance: None,
                },
            ));
        }
        // A shallow back and side panels leave space for integrated appliances.
        let side = (w * 0.1).min(0.65);
        block(
            &mut self.cases,
            axis,
            [-half, half],
            [0., (depth - 3.).max(0.)],
            [z, z + toe],
        );
        block(
            &mut self.cases,
            axis,
            [-half, half],
            [0., depth.min(0.5)],
            [z + toe, upper],
        );
        for x in [[-half, -half + side], [half - side, half]] {
            block(&mut self.cases, axis, x, [0., depth], [z + toe, upper]);
        }
        block(
            &mut self.cases,
            axis,
            [-half + side, half - side],
            [0., depth],
            [z + toe, (z + toe + side).min(upper)],
        );
        for (r, section) in cells {
            let width = r.right - r.left;
            let height = r.top - r.bottom;
            if width < 0.05 || height < 0.05 {
                continue;
            }
            if let Some(appliance) = section.appliance
                && let Some((local, aw, ah, _)) = placement(appliance)
            {
                let appliance_axis = Line {
                    origin: axis.at(depth - local.len + 0.75, (r.left + r.right) * 0.5),
                    len: local.len,
                    ..axis
                };
                if self
                    .instance(
                        appliance,
                        lib,
                        (
                            appliance_axis,
                            aw.min(width + 1.),
                            ah.min(height + 1.),
                            r.top,
                        ),
                        Instance::BuiltIn,
                    )
                    .is_some()
                {
                    self.seen += 1;
                    continue;
                }
            }
            if section.kind != 1 {
                // A recessed dark backing shows through the narrow gaps
                // between adjacent faces. Exposed rails keep the case paint.
                let backing = if matches!(section.kind, 4 | 5 | 8..=11 | 18) {
                    &mut self.hardware
                } else {
                    &mut self.cases
                };
                block(
                    backing,
                    axis,
                    [r.left, r.right],
                    [(depth - 0.5).max(0.), depth],
                    [r.bottom, r.top],
                );
            }
            let panel = Rect {
                left: r.left + 0.08,
                right: r.right - 0.08,
                bottom: r.bottom + 0.08,
                top: r.top - 0.08,
            };
            if section.kind == 11 && width > 6. {
                let mid = (r.left + r.right) * 0.5;
                self.panel(
                    axis,
                    Rect {
                        right: mid - 0.08,
                        ..panel
                    },
                    8,
                    slab,
                );
                self.panel(
                    axis,
                    Rect {
                        left: mid + 0.08,
                        ..panel
                    },
                    9,
                    slab,
                );
            } else {
                self.panel(axis, panel, section.kind, slab);
            }
        }
        if cap > 0. && custom.is_none() {
            // A countertop insert is a cabinet-local placement outside the
            // face layout. Its original origin is not a world coordinate.
            let insert = records(data)
                .filter(|(kind, _)| *kind == 123)
                .find_map(|(_, item)| {
                    let (local, iw, ih, _) = placement(item)?;
                    if iw > w + 1. || local.len > depth + 1. || ih > h || iw < 3. || local.len < 3.
                    {
                        return None;
                    }
                    let y = (depth - local.len) * 0.5;
                    let line = Line {
                        origin: axis.at(y, 0.),
                        len: local.len,
                        ..axis
                    };
                    let raised = memmem::find(item, b"Cooktop").is_some()
                        || memmem::find(item, b"Cook Top").is_some();
                    self.instance(
                        item,
                        lib,
                        (line, iw, ih, top + if raised { 1. } else { 0.15 }),
                        Instance::BuiltIn,
                    )?;
                    self.seen += 1;
                    Some((iw * 0.46, y + 0.5, y + local.len - 0.5))
                });
            let mut surface = |x, y| block(&mut self.tops, axis, x, y, [upper, top]);
            let full = [-half, half];
            let front = depth + 1.5;
            if let Some((radius, back, edge)) = insert {
                surface(full, [-0.1, back]);
                surface(full, [edge, front]);
                surface([-half, -radius], [back, edge]);
                surface([radius, half], [back, edge]);
            } else {
                surface(full, [-0.1, front]);
            }
        } else if custom.is_none() {
            block(
                &mut self.cases,
                axis,
                [-half + side, half - side],
                [0., depth],
                [(upper - side).max(z), upper],
            );
        }
        self.case_ids.resize(self.cases.0.len() / 3, case);
        self.front_ids.resize(self.fronts.0.len() / 3, face);
        self.top_ids.resize(self.tops.0.len() / 3, material(0));
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout_record(count: u8, items: &[(u8, u32, u8)]) -> Vec<u8> {
        let mut record = vec![0; 47];
        record[..4].copy_from_slice(b"\xcd\xab\x3e\0");
        record[42] = 3;
        record[43] = count;
        for &(kind, ticks, n) in items {
            let mut node = vec![0; if n > 0 { 45 } else { 74 }];
            node[0] = 1;
            node[22] = 254;
            node[23] = kind;
            node[27..31].copy_from_slice(&ticks.to_le_bytes());
            node[41] = n;
            record.extend(node);
        }
        let size = record.len() as u32 - 4;
        record[4..8].copy_from_slice(&size.to_le_bytes());
        record
    }

    #[test]
    fn drawer_over_unequal_doors() {
        let record = layout_record(2, &[(5, 96, 0), (20, 288, 2), (8, 160, 0), (9, 320, 0)]);
        let (count, sections) = layout(&record).unwrap();
        assert_eq!(sections[0].size, 6.);
        let bounds = Rect {
            left: -15.,
            right: 15.,
            top: 28.,
            bottom: 4.,
        };
        let mut cells = vec![];
        divide(bounds, true, count, &mut sections.as_slice(), &mut cells, 0).unwrap();
        assert_eq!(cells.len(), 3);
        assert_eq!((cells[0].0.bottom, cells[0].0.right), (22., 15.));
        assert_eq!((cells[1].0.top, cells[1].0.right), (22., -5.));
        assert_eq!((cells[2].0.bottom, cells[2].0.left), (4., -5.));
    }

    #[test]
    fn reject_incomplete_or_oversized_layouts() {
        assert!(layout(&layout_record(1, &[(19, 160, 2), (5, 80, 0)])).is_none());
        assert!(layout(&layout_record(1, &[(5, u32::MAX, 0)])).is_none());
        assert!(layout(&layout_record(65, &[(1, 48, 0)])).is_none());
    }
}
