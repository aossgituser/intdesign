//! Roof openings with a corresponding sloped outline in a type 390 record.
use super::*;

#[derive(Clone, Copy)]
pub(super) struct Light {
    round: bool,
    size: [f32; 2],
}

impl Light {
    fn read(d: Data) -> Option<Self> {
        let (kind, shape) = records(d.get(9..)?).next()?;
        let mut size = match kind {
            48 => {
                // The nested polyline is in roof coordinates. Its individual
                // edges also look like baselines if read in plan coordinates.
                let sides: Vec<_> = lines(shape, Revision::X17)
                    .filter_map(Line::read)
                    .take(5)
                    .collect();
                if sides.len() != 4
                    || !sides
                        .iter()
                        .zip(sides.iter().cycle().skip(1))
                        .all(|(a, b)| {
                            a.dir.dot(b.dir).abs() < 0.001
                                && (a.at(a.len, 0.) - b.origin).magnitude() < 0.05
                        })
                {
                    return None;
                }
                [sides[0].len, sides[1].len]
            }
            35 => [f(shape, 202), f(shape, 210)],
            _ => return None,
        };
        size.sort_by(f32::total_cmp);
        size.iter()
            .all(|x| (4.0..=480.).contains(x))
            .then_some(Self {
                round: kind == 35,
                size,
            })
    }

    pub(super) fn collect(d: Data) -> Vec<Self> {
        records(d.get(8..).unwrap_or_default())
            .filter(|(k, _)| *k == 390)
            .filter_map(|(_, r)| Self::read(r))
            .take(1024)
            .collect()
    }

    fn fits(self, ring: &[Vec3], center: Vec3) -> bool {
        if self.round {
            // A circular shaft produces short edges on a pitched plane.
            return ring.len() >= 8
                && ring.iter().all(|p| {
                    let diameter = (*p - center).magnitude() * 2. / 0.0254;
                    horizontal(*p - center).magnitude() > 0.001
                        && diameter >= self.size[0] * 0.92
                        && diameter <= self.size[1] * 1.08
                });
        }
        if ring.len() != 4 {
            return false;
        }
        let mut lengths = [0.; 4];
        for i in 0..4 {
            let edge = ring[(i + 1) % 4] - ring[i];
            let next = ring[(i + 2) % 4] - ring[(i + 1) % 4];
            if edge.dot(next).abs() > 0.01 * edge.magnitude() * next.magnitude() {
                return false;
            }
            lengths[i] = edge.magnitude() / 0.0254;
        }
        lengths.sort_by(f32::total_cmp);
        lengths
            .iter()
            .enumerate()
            .all(|(i, x)| (x - self.size[i / 2]).abs() < 0.15)
    }
}

pub(super) fn glaze(shell: &mut Shell, ring: &[Vec3], lights: &mut Vec<Light>) -> Option<Light> {
    if lights.is_empty() || ring.len() < 4 {
        return None;
    }
    let center = ring.iter().copied().sum::<Vec3>() / ring.len() as f32;
    let i = lights.iter().position(|l| l.fits(ring, center))?;
    let light = lights.swap_remove(i);
    if light.round {
        dome(shell, ring, center, light.size[0] * 0.0254 * 0.5);
        return Some(light);
    }
    let up = Vec3::unit_y();
    let lift = up * 0.085;
    // Miter the raised curb corners. The ring is the clear aperture.
    let outer = |j: usize| {
        let p = ring[j];
        let dir = |k: usize| (p - ring[k]).normalize();
        p + (dir((j + 1) % 4) + dir((j + 3) % 4)) * 0.046
    };
    for j in 0..ring.len() {
        let k = (j + 1) % ring.len();
        let (a, b) = (ring[j], ring[k]);
        let (c, d) = (outer(k), outer(j));
        shell.curbs.quad(a, b, b + lift, a + lift);
        shell.curbs.quad(c, d, d + lift, c + lift);
        shell.curbs.quad(a + lift, b + lift, c + lift, d + lift);
        shell
            .skylights
            .0
            .extend([center, a, b].map(|p| p + up * 0.073));
    }
    Some(light)
}

// A circular collector sits level above a pitched opening. The roof ring
// determines the azimuths and the highest point that the curb must clear.
fn dome(shell: &mut Shell, ring: &[Vec3], center: Vec3, radius: f32) {
    let up = Vec3::unit_y();
    // Dimensionless proportions estimated from a tunnel section. The bore
    // follows the nominal opening. The collector overhangs it on all sides.
    let outside = 1.24 * radius;
    let high = ring.iter().map(|p| p.y).fold(center.y, f32::max);
    // Extend each radial line to the flashing skirt on the same roof plane.
    let foot = |p: Vec3| {
        let v = p - center;
        center + v * (1.45 * radius / horizontal(v).magnitude()) + up * 0.002
    };
    let clearance = ring.iter().map(|&p| foot(p).y).fold(high, f32::max);
    let top = (high + 0.46 * radius).max(clearance + 0.10 * radius);
    let origin = vec3(center.x, top, center.z);
    let radial = |p: Vec3| vec3(p.x - center.x, 0., p.z - center.z).normalize();
    // A short cylindrical lip leads into a rounded shoulder and crown.
    // Coordinates are (radius, rise) in units of the bore radius.
    let section = [
        (1.24, 0.),
        (1.23, 0.13),
        (1.20, 0.22),
        (1.14, 0.30),
        (1.02, 0.40),
        (0.84, 0.52),
        (0.64, 0.62),
        (0.43, 0.69),
        (0.22, 0.735),
    ];
    let apex = origin + up * (0.75 * radius);
    for (&a, &b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
        let (u, v) = (radial(a), radial(b));
        let rim = |dir: Vec3| origin + dir * radius;
        let outer = |dir: Vec3| origin + dir * outside;
        shell.liners.quad(a, b, rim(v), rim(u));
        shell.liners.quad(rim(u), rim(v), outer(v), outer(u));
        shell.curbs.quad(foot(a), foot(b), outer(v), outer(u));
        let cap = |dir: Vec3, (r, h)| origin + (dir * r + up * h) * radius;
        for &[lo, hi] in section.array_windows() {
            shell
                .skylights
                .quad(cap(u, lo), cap(v, lo), cap(v, hi), cap(u, hi));
        }
        let last = *section.last().unwrap();
        shell.skylights.0.extend([cap(u, last), cap(v, last), apex]);
    }
}

struct Hole {
    ring: Vec<Vec3>,
    center: Vec3,
    drop: Vec3,
    light: Option<Light>,
}

#[derive(Default)]
pub(in crate::plan) struct Wells(Vec<Hole>);

fn horizontal(p: Vec3) -> Vec2 {
    vec2(p.x, p.z)
}

impl Hole {
    // Compare the corners in plan, independently of starting vertex and
    // winding. A splayed well can change one dimension between planes.
    fn below(&self, lower: &Self) -> Option<(f32, Vec<usize>)> {
        let n = self.ring.len();
        if lower.light.is_some() || lower.ring.len() != n || !(4..=128).contains(&n) {
            return None;
        }
        let shift = self.center - lower.center;
        let offset = horizontal(shift).magnitude();
        let light = self.light?;
        if !(0.0254..=3.).contains(&shift.y) || offset > light.size[1] * 0.0254 * 0.4 {
            return None;
        }
        let unit = |p: Vec3| horizontal(p).normalize();
        let base = unit(self.ring[0] - self.center);
        let first = (0..n).max_by(|&a, &b| {
            let score = |i: usize| base.dot(unit(lower.ring[i] - lower.center));
            score(a).total_cmp(&score(b))
        })?;
        for step in [1, n - 1] {
            let index = |j: usize| (first + j * step) % n;
            let mut equal = 0;
            let ok = (0..n).all(|j| {
                let a = self.ring[j];
                let b = lower.ring[index(j)];
                let x = horizontal(self.ring[(j + 1) % n] - a);
                let y = horizontal(lower.ring[index(j + 1)] - b);
                let ratio = y.magnitude() / x.magnitude();
                if (ratio - 1.).abs() < 0.05 {
                    equal += 1;
                }
                a.y > b.y + 0.005
                    && x.normalize().dot(y.normalize()) > 0.98
                    && (0.4..=2.5).contains(&ratio)
            });
            if ok && equal >= if light.round { n } else { 2 } {
                return Some((shift.y + offset, (0..n).map(index).collect()));
            }
        }
        None
    }
}

impl Wells {
    pub(super) fn add(&mut self, ring: &[Vec3], drop: Vec3, light: Option<Light>) {
        let center = ring.iter().copied().sum::<Vec3>() / ring.len() as f32;
        self.0.push(Hole {
            ring: ring.to_vec(),
            center,
            drop,
            light,
        });
    }

    pub(in crate::plan) fn finish(
        self,
        roof: &mut Batch,
        liner: &mut Batch,
        diffusers: &mut Batch,
    ) {
        let mut taken = vec![false; self.0.len()];
        let mut paired = vec![false; self.0.len()];
        for (idx, upper) in self.0.iter().enumerate().filter(|(_, h)| h.light.is_some()) {
            let Some((i, _, indices)) = self
                .0
                .iter()
                .enumerate()
                .take(4096)
                .filter(|(i, _)| !taken[*i])
                .filter_map(|(i, h)| upper.below(h).map(|(score, order)| (i, score, order)))
                .min_by(|a, b| a.1.total_cmp(&b.1))
            else {
                continue;
            };
            paired[idx] = true;
            taken[i] = true;
            let lower = &self.0[i];
            let round = upper.light.is_some_and(|l| l.round);
            for j in 0..indices.len() {
                let k = (j + 1) % indices.len();
                let (a, b) = (lower.ring[indices[j]], lower.ring[indices[k]]);
                liner.quad(upper.ring[j], upper.ring[k], b, a);
                if round {
                    diffusers
                        .0
                        .extend([lower.center - lower.drop, a - lower.drop, b - lower.drop]);
                }
            }
        }
        for (i, hole) in self.0.iter().enumerate() {
            if paired[i] {
                continue;
            }
            let batch = if taken[i] || hole.light.is_some() {
                &mut *liner
            } else {
                &mut *roof
            };
            for (&a, &b) in hole.ring.iter().zip(hole.ring.iter().cycle().skip(1)) {
                batch.quad(a, b, b - hole.drop, a - hole.drop);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dome_scales_with_bore_and_keeps_a_level_lip_on_steep_roofs() {
        for r in [0.12, 0.4] {
            let ring = [
                vec3(r, r, 0.),
                vec3(0., 0., r),
                vec3(-r, -r, 0.),
                vec3(0., 0., -r),
            ];
            let mut shell = Shell::default();
            dome(&mut shell, &ring, Vec3::zero(), r);
            let vertices = &shell.skylights.0;
            let rim = vertices.iter().map(|p| p.y).fold(f32::MAX, f32::min);
            let peak = vertices.iter().map(|p| p.y).fold(f32::MIN, f32::max);
            assert!((peak - rim - 0.75 * r).abs() < 1e-5);
            assert!(rim > 1.45 * r);
            let lip: Vec<_> = vertices.iter().filter(|p| p.y == rim).collect();
            assert!(lip.len() >= 8);
            assert!(
                lip.iter()
                    .all(|&&p| (horizontal(p).magnitude() - 1.24 * r).abs() < 1e-5)
            );
        }
    }

    #[test]
    fn paired_well_handles_reversed_lower_contour_and_keeps_other_holes_open() {
        let ring = |y, dx| {
            (0..12)
                .map(|i| {
                    let a = std::f32::consts::TAU * i as f32 / 12.;
                    vec3(dx + 0.254 * a.cos(), y + 0.02 * a.cos(), 0.254 * a.sin())
                })
                .collect::<Vec<_>>()
        };
        let mut shell = Shell::default();
        let top = ring(4., 0.);
        let mut lower = ring(3.5, 0.025);
        lower.reverse();
        lower.rotate_left(3);
        let mut lights = vec![Light {
            round: true,
            size: [20.; 2],
        }];
        let light = glaze(&mut shell, &top, &mut lights).unwrap();
        assert!(shell.skylights.0.iter().any(|p| p.y > 4.15));
        let drop = Vec3::unit_y() * 0.1;
        shell.wells.add(&lower, drop, None);
        shell.wells.add(&ring(3.95, 1.), drop, None);
        shell.wells.add(&top, drop, Some(light));
        shell
            .wells
            .finish(&mut shell.roofs, &mut shell.liners, &mut shell.diffusers);
        assert_eq!(shell.diffusers.0.len(), 36);
        assert!(shell.diffusers.0.iter().all(|p| (p.y - 3.4).abs() < 0.021));
        assert_eq!(shell.roofs.0.len(), 72);
        assert!(shell.roofs.0.iter().all(|p| p.x > 0.7));
    }

    #[test]
    fn lining_connects_a_narrower_ceiling_once() {
        let ring = |x: f32, y| {
            [
                vec3(-x, y, 0.),
                vec3(x, y, 0.),
                vec3(x, y, 0.5),
                vec3(-x, y, 0.5),
            ]
        };
        let mut shell = Shell::default();
        let drop = Vec3::unit_y() * 0.05;
        shell.wells.add(&ring(0.25, 1.), drop, None);
        for y in [1.2, 1.4] {
            shell.wells.add(
                &ring(0.5, y),
                drop,
                Some(Light {
                    round: false,
                    size: [20., 40.],
                }),
            );
        }
        shell
            .wells
            .finish(&mut shell.roofs, &mut shell.liners, &mut shell.diffusers);
        assert!(shell.diffusers.0.is_empty());
        assert_eq!(shell.liners.0.len(), 72);
        assert!(
            shell
                .liners
                .0
                .as_chunks::<6>()
                .0
                .iter()
                .any(|q| q[0].y == 1.2 && q[2].y == 1.)
        );
    }

    #[test]
    fn nested_contour_does_not_supply_a_roof_baseline() {
        let mut d = b"\xcd\xab\x86\x01".to_vec();
        d.extend(228u32.to_le_bytes());
        d.extend(b"\x01\xcd\xab\x23\x00");
        d.extend(214u32.to_le_bytes());
        d.extend(EDGE);
        d.resize(211, 0);
        d.extend(22f64.to_le_bytes().repeat(2));
        d.resize(232, 0);
        let light = Light::read(&d).unwrap();
        assert!(light.round);
        assert_eq!(light.size, [22., 22.]);
        assert!(Light::read(&d[..226]).is_none());
        d.extend(EDGE);
        d.extend(b"plane");
        assert_eq!(lines(&d, Revision::X18).collect::<Vec<_>>(), [b"plane"]);
    }

    #[test]
    fn sloped_outline_uses_dimensions_from_a_closed_polyline() {
        let mut payload = Vec::new();
        for (x, y, dx, dy, len) in [
            (0f64, 0f64, 1f64, 0f64, 26f64),
            (26., 0., 0., 1., 54.),
            (26., 54., -1., 0., 26.),
            (0., 54., 0., -1., 54.),
        ] {
            payload.extend(EDGE);
            for v in [x, y, dx, dy, len] {
                payload.extend(v.to_le_bytes());
            }
            payload.extend([0, 0, 0, 0, 48, 0]);
        }
        let mut d = b"\xcd\xab\x86\x01".to_vec();
        d.extend((payload.len() as u32 + 13).to_le_bytes());
        d.extend(b"\x01\xcd\xab\x30\0");
        d.extend((payload.len() as u32 + 4).to_le_bytes());
        d.extend(payload);
        assert_eq!(Light::read(&d).unwrap().size, [26., 54.]);
        let last = d.len() - 14;
        d[last..last + 8].copy_from_slice(&53f64.to_le_bytes());
        assert!(Light::read(&d).is_none());
    }

    #[test]
    fn match_slope_length_once_and_leave_other_holes_clear() {
        let mut shell = Shell::default();
        let mut lights = vec![Light {
            round: false,
            size: [20., 50.],
        }];
        let ring = |rise| {
            [
                vec3(0., 0., 0.),
                vec3(20., 0., 0.),
                vec3(20., rise, 40.),
                vec3(0., rise, 40.),
            ]
            .map(|p| p * 0.0254)
        };
        glaze(&mut shell, &ring(0.), &mut lights);
        assert!(shell.skylights.0.is_empty());
        glaze(&mut shell, &ring(30.), &mut lights);
        glaze(&mut shell, &ring(30.), &mut lights);
        assert_eq!(shell.skylights.0.len(), 12);
        assert_eq!(shell.curbs.0.len(), 72);
    }
}
