//! Shared outlines for wall cutouts, sash rails and glazing.
use super::*;

#[derive(Clone, Copy, Default)]
pub(super) enum Head {
    #[default]
    Flat,
    Circle,
    Raked([f32; 2]),
    Peak {
        edges: [f32; 2],
        apex: f32,
        at: f32,
    },
    Segment {
        rise: f32,
    },
}

impl Head {
    pub(super) fn read(t: Data, version: Revision) -> Self {
        let offset = shape_offset(version);
        let w = f(t, 8);
        let h = f(t, 26);
        let Some(s) = t.get(offset..offset + 58) else {
            return Self::Flat;
        };
        if !(1.0..500.).contains(&w) || !(1.0..400.).contains(&h) {
            return Self::Flat;
        }
        let rise = f(s, 4);
        match u(s, 0) {
            1 if (2. * rise - w).abs() < 0.05 && (h - w).abs() < 0.05 => Self::Circle,
            2 if rise >= 0.25 && rise <= w * 0.5 && rise < h - 1. => Self::Segment { rise },
            0 => {
                // Offsets follow the outside view, opposite increasing wall distance.
                let (right, middle, left) = (f(s, 18), f(s, 26), f(s, 34));
                let valid = |z: f32| z <= 0.05 && h + z >= 1.;
                let at = w - f(s, 50);
                match s[17] {
                    2 if valid(right) && valid(middle) && right.max(middle).abs() < 0.05 => {
                        Self::Raked([middle, right])
                    }
                    3 if valid(right)
                        && valid(left)
                        && middle.abs() < 0.05
                        && at > 0.25
                        && at < w - 0.25 =>
                    {
                        Self::Peak {
                            edges: [left, right],
                            apex: middle,
                            at,
                        }
                    }
                    _ => Self::Flat,
                }
            }
            _ => Self::Flat,
        }
    }
}

impl Opening<'_> {
    pub(in crate::plan) fn add_profile_cuts(&self, cuts: &mut Vec<f32>) {
        match self.style.head {
            Head::Circle | Head::Segment { .. } => {
                for i in 1..SEGMENTS / 2 {
                    let cos = (i as f32 * std::f32::consts::TAU / SEGMENTS as f32).cos();
                    cuts.push(self.left + (self.right - self.left) * (1. - cos) * 0.5);
                }
            }
            Head::Peak { at, .. } => cuts.push(self.left + at),
            _ => {}
        }
    }

    pub(in crate::plan) fn span(&self, x: f32) -> [f32; 2] {
        let w = self.right - self.left;
        let s = (x - self.left).clamp(0., w);
        let offset = match self.style.head {
            Head::Flat => 0.,
            Head::Circle => {
                let dy =
                    (self.high - self.low) * 0.5 * (1. - (s * 2. / w - 1.).powi(2)).max(0.).sqrt();
                let mid = (self.high + self.low) * 0.5;
                return [mid - dy, mid + dy];
            }
            Head::Raked([l, r]) => l + (r - l) * s / w,
            Head::Peak {
                edges: [l, r],
                apex,
                at,
            } => {
                if s < at {
                    l + (apex - l) * s / at
                } else {
                    apex + (r - apex) * (s - at) / (w - at)
                }
            }
            Head::Segment { rise } => {
                let radius = w * w / (8. * rise) + rise * 0.5;
                let dx = s - 0.5 * w;
                // Rationalize sqrt(R²−x²)−R for shallow arches.
                -dx * dx / (radius + (radius * radius - dx * dx).max(0.).sqrt())
            }
        };
        [self.low, self.high + offset]
    }
}

// Cut the casing, sash and glass on exactly the same stations as the wall.
// The bottom of a head rail follows the slope. Other bars end at the rail.
pub(super) struct Profile<'a> {
    rail: f32,
    opening: &'a Opening<'a>,
    stations: Vec<f32>,
}

impl<'a> Profile<'a> {
    pub(super) fn new(opening: &'a Opening, rail: f32) -> Self {
        let mut stations = Vec::new();
        opening.add_profile_cuts(&mut stations);
        Self {
            opening,
            stations,
            rail,
        }
    }
    pub(super) fn solid(
        &self,
        batch: &mut Batch,
        line: Line,
        depth: f32,
        [x0, x1]: [f32; 2],
        [z0, z1]: [f32; 2],
        follow: bool,
    ) {
        if x1 <= x0 || z1 <= z0 {
            return;
        }
        let o = self.opening;
        if matches!(o.style.head, Head::Flat | Head::Circle) {
            batch.solid(line, depth, [x0, x1], [z0; 2], [z1; 2]);
            return;
        }
        let inset = if z1 >= o.high { 0. } else { self.rail };
        let mut a = x0;
        for b in self
            .stations
            .iter()
            .copied()
            .filter(|&x| x > x0 && x < x1)
            .chain([x1])
        {
            let offsets = [a, b].map(|x| o.span(x)[1] - o.high);
            let bottom = offsets.map(|dy| if follow { z0 + dy } else { z0 });
            let top = offsets.map(|dy| {
                if follow {
                    z1 + dy
                } else {
                    z1.min(o.high + dy - inset)
                }
            });
            if top[0] > bottom[0] || top[1] > bottom[1] {
                batch.solid(
                    line,
                    depth,
                    [a, b],
                    bottom,
                    [top[0].max(bottom[0]), top[1].max(bottom[1])],
                );
            }
            a = b;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn put(data: &mut [u8], at: usize, v: f64) {
        data[at..at + 8].copy_from_slice(&v.to_le_bytes());
    }
    fn opening(head: Head) -> Opening<'static> {
        Opening {
            left: 10.,
            right: 50.,
            low: 30.,
            high: 90.,
            kind: 10,
            spec: &[],
            style: Style {
                head,
                ..Default::default()
            },
        }
    }
    #[test]
    fn offset_order_follows_exterior_view() {
        for (revision, start) in [(Revision::X17, 57), (Revision::X18, 58)] {
            let mut data = [0; 140];
            put(&mut data, 8, 40.);
            put(&mut data, 26, 60.);
            data[start + 17] = 2;
            put(&mut data, start + 26, -10.);
            let o = opening(Head::read(&data, revision));
            assert_eq!(o.span(10.), [30., 80.]);
            assert_eq!(o.span(30.), [30., 85.]);
            assert_eq!(o.span(50.), [30., 90.]);
            for invalid in [f64::NAN, -64., 30.] {
                put(&mut data, start + 26, invalid);
                assert!(matches!(Head::read(&data, revision), Head::Flat));
            }
        }
    }
    #[test]
    fn peak_splits_wall_rail_and_glass_at_same_point() {
        let mut data = [0; 140];
        put(&mut data, 8, 40.);
        put(&mut data, 26, 60.);
        let t = &mut data[57..];
        t[17] = 3;
        put(t, 18, -9.);
        put(t, 34, -11.);
        put(t, 50, 18.);
        let o = opening(Head::read(&data, Revision::X17));
        let mut cuts = vec![];
        o.add_profile_cuts(&mut cuts);
        assert_eq!(cuts, [32.]);
        assert_eq!(o.span(10.), [30., 79.]);
        assert_eq!(o.span(32.), [30., 90.]);
        assert_eq!(o.span(50.), [30., 81.]);
        let mut shell = Shell::default();
        shell.window(
            Line {
                origin: Vec2::zero(),
                dir: Vec2::unit_x(),
                len: 100.,
            },
            6.,
            &o,
        );
        assert_eq!(shell.glass.0.len(), 72);
        let rail = 1.65;
        for v in shell.glass.0 {
            assert!(v.y / 0.0254 <= o.span(v.x / 0.0254)[1] - rail + 0.001);
        }
        assert!(
            shell
                .joinery
                .0
                .iter()
                .any(|p| (p.x / 0.0254 - 32.).abs() < 0.001 && (p.y / 0.0254 - 90.).abs() < 0.001)
        );
    }
    #[test]
    fn segmental_arch_preserves_rectangular_sill_and_spring_height() {
        let mut data = [0; 140];
        put(&mut data, 8, 40.);
        put(&mut data, 26, 60.);
        data[57] = 2;
        put(&mut data, 61, 10.);
        let o = opening(Head::read(&data, Revision::X17));
        assert_eq!(o.span(10.), [30., 80.]);
        assert_eq!(o.span(30.), [30., 90.]);
        assert_eq!(o.span(50.), [30., 80.]);
        put(&mut data, 61, 21.);
        assert!(matches!(Head::read(&data, Revision::X17), Head::Flat));
    }
}
