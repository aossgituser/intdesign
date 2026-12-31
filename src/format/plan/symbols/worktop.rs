//! Independent rectangular X18 countertops (floor child 109).
use super::*;

#[derive(Clone, Copy)]
pub(super) struct Worktop {
    axis: Line,
    width: f32,
    top: f32,
    thickness: f32,
    paint: usize,
}

impl Worktop {
    fn read(r: Data) -> Option<Self> {
        // Each edge repeats the record's layer ID before the line marker.
        let layer = r.get(42..46)?;
        let mut markers = memmem::find_iter(r, b"\xff\xff\x04\x20");
        let start = markers.next()?;
        if start < 100 || markers.ne([start + 90, start + 180, start + 270]) {
            return None;
        }
        let edge = |i: usize| {
            let at = start + i * 90;
            if r.get(at - 4..at)? != layer {
                return None;
            }
            Line::read(r.get(at + 4..)?)
        };
        let sides = [edge(0)?, edge(1)?, edge(2)?, edge(3)?];
        for i in 0..4 {
            let a = sides[i];
            let b = sides[(i + 1) % 4];
            if a.len > 1000.
                || a.dir.dot(b.dir).abs() > 0.0001
                || (a.at(a.len, 0.) - b.origin).magnitude() > 0.01
                || (a.dir + sides[(i + 2) % 4].dir).magnitude() > 0.0001
            {
                return None;
            }
        }
        // Only accept the observed fixed property layout and explicit height.
        let t = r.get(start + 274..)?;
        let thickness = f(t, 399);
        let height = f(t, 407);
        let top = height + f(t, 419);
        if u(t, 55) != 20
            || u(t, 59) != 1
            || t.get(351..375)? != b"%automatic_description%\0"
            || *t.get(398)? != 1
            || u(t, 415) != 3
            || !(0.05..24.).contains(&thickness)
            || !(thickness..=240.).contains(&height)
            || !(-2000.0..3000.).contains(&top)
        {
            return None;
        }
        let width = sides[1].len;
        let axis = Line {
            origin: sides[0].origin + sides[1].dir * (width * 0.5),
            ..sides[0]
        };
        Some(Self {
            axis,
            width,
            thickness,
            top,
            paint: u(t, 396) & 65535,
        })
    }

    fn covers(&self, axis: Line, width: f32, top: f32) -> bool {
        let inside = |point: Vec2| {
            let d = point - self.axis.origin;
            (-0.02..=self.axis.len + 0.02).contains(&d.dot(self.axis.dir))
                && d.perp_dot(self.axis.dir).abs() <= self.width * 0.5 + 0.02
        };
        (top - self.top).abs() < 0.02
            && [0., axis.len].into_iter().all(|x| {
                [-width * 0.5, width * 0.5]
                    .into_iter()
                    .all(|y| inside(axis.at(x, y)))
            })
    }

    fn overlaps(&self, axis: Line, width: f32, top: f32) -> bool {
        let delta = self.axis.at(self.axis.len * 0.5, 0.) - axis.at(axis.len * 0.5, 0.);
        let radius = |line: Line, w: f32, n: Vec2| {
            (line.dir.dot(n).abs() * line.len + line.dir.perp_dot(n).abs() * w) * 0.5
        };
        (top - self.top).abs() < 0.02
            && [axis.dir, self.axis.dir].into_iter().all(|v| {
                [v, vec2(-v.y, v.x)].into_iter().all(|n| {
                    delta.dot(n).abs() + 0.02
                        < radius(axis, width, n) + radius(self.axis, self.width, n)
                })
            })
    }
}

impl Interior {
    pub fn worktops(&mut self, parts: &[(usize, Data)], layers: &layers::Layers) {
        // Collect first so the order of cabinets and custom tops is irrelevant.
        let candidates: Vec<_> = parts
            .iter()
            .filter(|(kind, r)| *kind == 109 && layers.visible(r))
            .filter_map(|(_, r)| Worktop::read(r))
            .collect();
        for (i, t) in candidates.iter().enumerate() {
            // Do not cover sink cutouts, ambiguous tops or partial cases.
            if candidates
                .iter()
                .enumerate()
                .any(|(j, other)| i != j && t.overlaps(other.axis, other.width, other.top))
                || parts.iter().filter(|(k, _)| *k == 15).any(|(_, r)| {
                    let Some(data) = placement_data(r) else {
                        return false;
                    };
                    let Some((axis, w, h, z)) = dimensions(data) else {
                        return false;
                    };
                    t.overlaps(axis, w, z)
                        && (!t.covers(axis, w, z)
                            || t.thickness >= h
                            || records(data).any(|(kind, _)| kind == 123))
                })
            {
                continue;
            }
            self.tops.solid(
                t.axis,
                t.width,
                [0., t.axis.len],
                [t.top - t.thickness; 2],
                [t.top; 2],
            );
            self.top_ids.resize(self.tops.0.len() / 3, t.paint);
            self.worktops.push(*t);
        }
    }

    pub(super) fn cover_thickness(&self, axis: Line, w: f32, top: f32) -> Option<f32> {
        self.worktops
            .iter()
            .find(|t| t.covers(axis, w, top))
            .map(|t| t.thickness)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn record() -> Vec<u8> {
        let mut r = vec![0; 1480];
        r[42..46].copy_from_slice(&278u32.to_le_bytes());
        for (i, line) in [
            [0f64, 0., 1., 0., 24.],
            [24., 0., 0., -1., 50.],
            [24., -50., -1., 0., 24.],
            [0., -50., 0., 1., 50.],
        ]
        .iter()
        .enumerate()
        {
            let at = 671 + 90 * i;
            r[at - 8..at - 4].copy_from_slice(&278u32.to_le_bytes());
            r[at - 4..at].copy_from_slice(b"\xff\xff\x04\x20");
            for (j, value) in line.iter().enumerate() {
                r[at + 8 * j..at + 8 * j + 8].copy_from_slice(&value.to_le_bytes());
            }
        }
        let t = &mut r[941..];
        t[55] = 20;
        t[59] = 1;
        t[351..375].copy_from_slice(b"%automatic_description%\0");
        t[396..398].copy_from_slice(&314u16.to_le_bytes());
        t[398] = 1;
        t[415] = 3;
        for (i, v) in [(399, 1.5f64), (407, 29.5), (419, 115.125)] {
            t[i..i + 8].copy_from_slice(&v.to_le_bytes());
        }
        r
    }

    #[test]
    fn independent_top_spans_knee_space_and_replaces_the_case_cap() {
        let r = record();
        let mut inside = Interior::default();
        inside.worktops(&[(109, &r)], &layers::Layers::default());
        assert_eq!(inside.top_ids, [314; 12]);
        assert_eq!(inside.tops.0.len(), 36);
        let axis = Line {
            origin: vec2(0., -42.),
            dir: Vec2::unit_x(),
            len: 24.,
        };
        assert_eq!(inside.cover_thickness(axis, 16., 144.625), Some(1.5));
        assert_eq!(inside.cover_thickness(axis, 17., 144.625), None);
        assert_eq!(inside.cover_thickness(axis, 16., 150.625), None);
        for v in &inside.tops.0 {
            assert!([143.125 * 0.0254, 144.625 * 0.0254].contains(&v.y));
        }
    }

    #[test]
    fn leave_caps_with_sink_cutouts_alone() {
        let r = record();
        let mut cabinet = PLACEMENT_MARKER.to_vec();
        cabinet.extend([0; 16]);
        for v in [0f64, -42., 1., 0., 24., 16., 29.5, 29.5] {
            cabinet.extend(v.to_le_bytes());
        }
        cabinet.extend([0; 4]);
        cabinet.extend(115.125f64.to_le_bytes());
        let mut first = Interior::default();
        first.worktops(&[(15, &cabinet), (109, &r)], &layers::Layers::default());
        assert_eq!(first.top_ids.len(), 12);
        cabinet.extend([0xcd, 0xab, 123, 0, 8, 0, 0, 0, 0, 0, 0, 0]);
        let mut second = Interior::default();
        second.worktops(&[(109, &r), (15, &cabinet)], &layers::Layers::default());
        assert!(second.top_ids.is_empty());
    }

    #[test]
    fn reject_incomplete_open_and_conflicting_tops() {
        let r = record();
        for n in 0..1368 {
            assert!(Worktop::read(&r[..n]).is_none());
        }
        for i in [42, 667, 761 + 7, 941 + 55, 941 + 415] {
            let mut bad = r.clone();
            bad[i] ^= 1;
            assert!(Worktop::read(&bad).is_none());
        }
        let mut inside = Interior::default();
        inside.worktops(&[(109, &r), (109, &r)], &layers::Layers::default());
        assert!(inside.tops.0.is_empty());
    }
}
