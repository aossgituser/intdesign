//! Dimensioned, multi-material models. Local X faces forward, Y points up.
//! White parts take the schedule swatch. Other parts keep their own finishes.
use super::*;
use std::{
    collections::BTreeMap,
    f32::consts::{PI, TAU},
};
const BASE: u32 = 0xffffff;
const DARK: u32 = 0x432b1c;
const CLAY: u32 = 0xa47250;
const GOLD: u32 = 0xb48a4a;

#[derive(Default)]
struct Shape(BTreeMap<u32, Vec<Vec3>>);
fn power(x: f32, n: f32) -> f32 {
    x.signum() * x.abs().powf(n)
}
impl Shape {
    fn grid(&mut self, c: u32, m: usize, n: usize, f: impl Fn(f32, f32) -> Vec3) {
        let dst = self.0.entry(c).or_default();
        for j in 0..n {
            for i in 0..m {
                let at = |a: usize, b: usize| f(a as f32 / m as f32, b as f32 / n as f32);
                let (a, b, d, e) = (at(i, j), at(i + 1, j), at(i, j + 1), at(i + 1, j + 1));
                for [p, q, r] in [[a, b, e], [a, e, d]] {
                    if (q - p).cross(r - p).magnitude2() > 1e-19 {
                        dst.extend([p, q, r]);
                    }
                }
            }
        }
    }
    fn tube(&mut self, c: u32, a: Vec3, b: Vec3, r: f32, end: f32) {
        let axis = (b - a).normalize();
        let x = axis
            .cross(if axis.y.abs() > 0.94 {
                Vec3::unit_x()
            } else {
                Vec3::unit_y()
            })
            .normalize();
        let y = axis.cross(x);
        self.grid(c, 8, 1, |u, v| {
            a + (b - a) * v + (x * (TAU * u).cos() + y * (TAU * u).sin()) * (r + (end - r) * v)
        });
    }
    fn turn(&mut self, c: u32, profile: &[(f32, f32)]) {
        for pair in profile.windows(2) {
            self.grid(c, 40, 1, |u, v| {
                let (r, y) = pair[v as usize];
                vec3(r * (TAU * u).cos(), y, -r * (TAU * u).sin())
            });
        }
    }
    fn block(&mut self, c: u32, pos: Vec3, size: Vec3) {
        for i in 0..3 {
            for side in [-1., 1.] {
                self.grid(c, 1, 1, |u, v| {
                    let mut p = pos;
                    p[i] += side * size[i] * 0.5;
                    p[(i + 1) % 3] += side * (u - 0.5) * size[(i + 1) % 3];
                    p[(i + 2) % 3] += (v - 0.5) * size[(i + 2) % 3];
                    p
                });
            }
        }
    }
    fn pad(&mut self, pos: Vec3, size: Vec3, round: f32, lean: f32) {
        self.grid(BASE, 32, 16, |u, v| {
            let a = u * TAU;
            let b = (v - 0.5) * PI;
            let y = power(b.sin(), round) * size.y * 0.5;
            let x = power(a.cos() * b.cos().max(0.), round) * size.x * 0.5;
            let z = power(a.sin() * b.cos().max(0.), round) * size.z * 0.5;
            pos + vec3(x - y * lean, y, -z)
        });
    }
    fn wood(&mut self, d: f32, h: f32, w: f32, leg: f32) {
        self.block(BASE, vec3(0., h - 0.024, 0.), vec3(d, 0.048, w));
        for s in [-1., 1.] {
            for t in [-1., 1.] {
                self.block(
                    BASE,
                    vec3(s * (d - leg) * 0.5, (h - 0.048) / 2., t * (w - leg) * 0.5),
                    vec3(leg, h - 0.048, leg),
                );
            }
            self.block(
                BASE,
                vec3(s * (d / 2. - 0.035), h - 0.084, 0.),
                vec3(0.025, 0.072, w - 2. * leg),
            );
            self.block(
                BASE,
                vec3(0., h - 0.084, s * (w / 2. - 0.035)),
                vec3(d - 2. * leg, 0.072, 0.025),
            );
        }
    }
    fn plant(&mut self, tree: bool) {
        if tree {
            self.turn(
                CLAY,
                &[
                    (0., 0.),
                    (0.15, 0.),
                    (0.208, 0.12),
                    (0.23, 0.27),
                    (0.205, 0.38),
                    (0.16, 0.43),
                    (0.169, 0.45),
                    (0.163, 0.46),
                    (0.149, 0.46),
                    (0.145, 0.42),
                ],
            );
            self.turn(DARK, &[(0.145, 0.42), (0., 0.42)]);
        } else {
            self.turn(
                BASE,
                &[
                    (0., 0.),
                    (0.05, 0.),
                    (0.078, 0.06),
                    (0.081, 0.12),
                    (0.065, 0.16),
                    (0.033, 0.186),
                    (0.035, 0.21),
                    (0.028, 0.21),
                    (0.027, 0.18),
                ],
            );
        }
        let mut state = 47u32;
        let mut rand = || {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            (state >> 8) as f32 / 16777216.
        };
        let mut a = vec3(0., 0.40, 0.);
        if tree {
            for b in [
                vec3(-0.045, 0.83, 0.014),
                vec3(0.039, 1.18, -0.025),
                vec3(0.008, 1.62, 0.052),
            ] {
                self.tube(0x684933, a, b, 0.031 / a.y.max(1.), 0.022 / b.y);
                a = b;
            }
        }
        for i in 0..if tree { 17 } else { 11 } {
            let theta = i as f32 * 2.39996;
            let radial = vec3(theta.cos(), 0., theta.sin());
            let start = if tree {
                vec3(0., 1.12 + 0.027 * i as f32, 0.)
            } else {
                vec3(0., 0.18, 0.)
            };
            let tip = start
                + radial * (0.19 + 0.24 * rand()) * if tree { 1. } else { 0.32 }
                + Vec3::unit_y() * (0.34 + 0.33 * rand()) * if tree { 1. } else { 0.43 };
            self.tube(
                0x65482e,
                start,
                tip,
                if tree { 0.013 } else { 0.003 },
                0.002,
            );
            for j in 0..5 {
                let base = start + (tip - start) * (0.36 + j as f32 * 0.145);
                let b = theta + rand() * 4. - 2.;
                let dir = vec3(b.sin(), 0.4 + rand(), b.cos());
                let end = base + dir * if tree { 0.19 } else { 0.043 };
                self.tube(
                    0x765334,
                    base,
                    end,
                    if tree { 0.004 } else { 0.0015 },
                    0.0009,
                );
                for k in 0..10 {
                    let p = base + (end - base) * (k as f32 / 10.);
                    let az = rand() * TAU;
                    let len = if tree { 0.07 } else { 0.026 } * (0.75 + 0.6 * rand());
                    let along = vec3(az.sin(), rand() - 0.25, az.cos()) * len;
                    let across = vec3(az.cos(), 0., -az.sin()) * len * 0.155;
                    let col = if !tree && k > 6 {
                        0xc79653
                    } else {
                        [BASE, 0x626337, 0x82804c, 0x464d26][(4. * rand()) as usize]
                    };
                    self.grid(col, 4, 2, |u, v| {
                        p + along * u
                            + (across * (v * 2. - 1.)
                                + Vec3::unit_y() * len * (0.14 - 0.07 * (v * 2. - 1.).abs()))
                                * (PI * u).sin()
                    });
                }
            }
        }
    }
}

fn rug() -> CpuTexture {
    let mut data = vec![];
    for j in 0..768 {
        for i in 0..576 {
            let x = (i as f32 + 0.5) / 576.;
            let y = (j as f32 + 0.5) / 768.;
            let edge = x.min(1. - x).min(y.min(1. - y) * 1.33);
            let u = x * 12.;
            let v = y * 16.;
            let dx = u - u.round();
            let dy = v - v.round();
            let a = dy.atan2(dx);
            let r = dx.hypot(dy);
            let c = if edge < 0.008 || (edge - 0.078).abs() < 0.006 || (edge - 0.102).abs() < 0.004
            {
                230
            } else if edge < 0.09 {
                if ((u + v) * TAU).cos() * 0.012 + (edge - 0.042).abs() < 0.014 {
                    212
                } else {
                    116
                }
            } else if (r - 0.23 - 0.075 * (a * 8.).cos()).abs() < 0.044 || r < 0.088 {
                213
            } else if (dx.abs() + dy.abs() - 0.5).abs() < 0.023 {
                190
            } else {
                132
            };
            let grain = ((i * 23 + j * 47 + i * j * 13) % 39) - 19;
            let tone = (c + grain) as u8;
            data.push([tone, tone, if c > 150 { tone - 21 } else { tone + 10 }]);
        }
    }
    CpuTexture {
        width: 576,
        height: 768,
        data: TextureData::RgbU8(data),
        ..Default::default()
    }
}
pub(super) fn model(kind: Furniture) -> CpuModel {
    use Furniture::*;
    let [d, h, w] = kind.size().map(|x| x as f32);
    let mut s = Shape::default();
    match kind {
        Lounge => {
            for a in [-1., 1.] {
                for b in [-1., 1.] {
                    s.block(
                        DARK,
                        vec3(a * 0.384, 0.028, b * 1.084),
                        vec3(0.116, 0.056, 0.118),
                    );
                }
                s.pad(vec3(0., 0.35, a * 1.109), vec3(d, 0.59, 0.142), 0.09, 0.);
                s.pad(
                    vec3(0.079, 0.357, a * 0.515),
                    vec3(0.782, 0.17, 1.028),
                    0.21,
                    0.,
                );
                s.pad(
                    vec3(-0.283, 0.627, a * 0.515),
                    vec3(0.235, 0.44, 1.035),
                    0.3,
                    0.22,
                );
            }
            s.pad(vec3(0., 0.169, 0.), vec3(d, 0.228, 2.094), 0.075, 0.);
            s.pad(vec3(-0.405, 0.424, 0.), vec3(0.13, 0.734, 2.12), 0.1, 0.);
        }
        Joinery | Side => s.wood(d, h, w, if kind == Side { 0.044 } else { 0.103 }),
        Olive | Florals => s.plant(kind == Olive),
        BrassLamp => {
            s.turn(
                BASE,
                &[
                    (0., 0.),
                    (0.148, 0.),
                    (0.148, 0.015),
                    (0.13, 0.035),
                    (0.045, 0.05),
                    (0.026, 0.075),
                    (0.013, 0.08),
                    (0.012, 1.32),
                    (0.03, 1.33),
                    (0.03, 1.347),
                    (0.014, 1.35),
                    (0.01, 1.64),
                ],
            );
            s.turn(
                0xf4dfb9,
                &[
                    (0.20, 1.37),
                    (0.184, 1.627),
                    (0.181, 1.627),
                    (0.197, 1.37),
                    (0.20, 1.37),
                ],
            );
            for (r, y) in [(0.201, 1.37), (0.185, 1.626)] {
                s.turn(GOLD, &[(r, y), (r, y + 0.005)]);
            }
        }
        Pillow => {
            s.pad(Vec3::zero(), vec3(d, h, w), 0.39, 0.25);
            for i in 0..64 {
                let at = |j: f32| {
                    let a = j * TAU / 64.;
                    let y = power(a.cos(), 0.39) * h / 2.;
                    vec3(-0.25 * y, y, power(a.sin(), 0.39) * w / 2.)
                };
                s.tube(BASE, at(i as f32), at((i + 1) as f32), 0.003, 0.003);
            }
        }
        Curtain => s.grid(BASE, 96, 24, |u, v| {
            let a = TAU * (7. * u + 0.07 * (u * 16. + v * 5.).sin() * (1. - v));
            vec3(
                (a.sin() + 0.16 * (2. * a).sin()) * (0.05 - 0.013 * v),
                h * v + 0.01 * a.cos() * (1. - v),
                w * (u - 0.5) * (1. - 0.14 * v),
            )
        }),
        Throw => {
            let path = |u: f32, v: f32| {
                let theta = (v * 2. - 0.5).clamp(0., 1.) * PI / 2.;
                let wave = (u * TAU * 4.5 + v).sin() * 0.014;
                vec3(
                    (u - 0.5) * d,
                    0.45 - (0.055 + wave) * (1. - theta.cos()) - 0.36 * (v * 4. - 3.).max(0.)
                        + wave,
                    0.22 * (v * 4.).min(1.) + (0.055 + wave) * theta.sin(),
                )
            };
            s.grid(BASE, 60, 32, path);
            for i in 0..55 {
                let a = path(i as f32 / 54., 1.);
                s.tube(BASE, a, a + vec3(0.003, -0.068, 0.002), 0.003, 0.001);
            }
        }
        Folio => {
            for y in [0.002, h - 0.002] {
                s.block(BASE, vec3(0., y, 0.), vec3(d, 0.004, w));
            }
            s.block(
                0xdcc9a8,
                vec3(0., h / 2., 0.),
                vec3(d - 0.008, h - 0.008, w - 0.008),
            );
            s.block(BASE, vec3(d / 2. - 0.002, h / 2., 0.), vec3(0.004, h, w));
        }
        Carpet => s.block(BASE, vec3(0., h / 2., 0.), vec3(d, h, w)),
        _ => unreachable!(),
    }
    let mut lo = vec3(99f32, 99., 99.);
    let mut hi = -lo;
    for p in s.0.values().flatten() {
        for i in 0..3 {
            lo[i] = lo[i].min(p[i]);
            hi[i] = hi[i].max(p[i]);
        }
    }
    let mut model = CpuModel {
        name: kind.label().into(),
        materials: vec![],
        geometries: vec![],
    };
    for (color, mut pts) in s.0 {
        for p in &mut pts {
            for i in 0..3 {
                p[i] = ((p[i] - lo[i]) / (hi[i] - lo[i]) - if i == 1 { 0. } else { 0.5 })
                    * [d, h, w][i];
            }
        }
        let mut mesh = CpuMesh {
            uvs: (kind == Carpet).then(|| {
                pts.iter()
                    .map(|p| vec2(p.x / d + 0.5, p.z / w + 0.5))
                    .collect()
            }),
            positions: Positions::F32(pts),
            ..Default::default()
        };
        mesh.compute_normals();
        let [_, r, g, b] = color.to_be_bytes();
        model.geometries.push(three_d_asset::Primitive {
            name: kind.label().into(),
            transformation: Mat4::identity(),
            animations: vec![],
            geometry: CpuGeometry::Triangles(mesh),
            material_index: Some(model.materials.len()),
        });
        model.materials.push(CpuMaterial {
            albedo: Srgba::new_opaque(r, g, b),
            albedo_texture: (kind == Carpet).then(rug),
            ..Default::default()
        });
    }
    model
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn distinct_finishes_and_usable_geometry() {
        for k in Furniture::ALL.into_iter().filter(|k| k.studio()) {
            let m = model(k);
            if matches!(
                k,
                Furniture::Olive | Furniture::BrassLamp | Furniture::Lounge | Furniture::Folio
            ) {
                assert!(m.materials.len() > 1)
            }
            for g in m.geometries {
                let CpuGeometry::Triangles(mesh) = g.geometry else {
                    panic!()
                };
                assert!(
                    mesh.normals
                        .unwrap()
                        .iter()
                        .all(|v| v.magnitude2().is_finite()),
                    "{k:?}"
                );
                if k == Furniture::Carpet {
                    assert!(mesh.uvs.is_some() && m.materials[0].albedo_texture.is_some())
                }
            }
        }
    }
}
