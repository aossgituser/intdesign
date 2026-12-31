//! Procedural approximations for botanical records with no library triangle mesh.
//! Crown size, trunk location, species and base elevation come from the plan.
use super::*;

struct Seed(u32);
impl Seed {
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(1664525).wrapping_add(1013904223);
        (self.0 >> 8) as f32 / 16777216.
    }
}
fn tinted(rgb: [u8; 3], light: f32) -> Srgba {
    let [r, g, b] = rgb.map(|c| (c as f32 * light) as u8);
    Srgba::new_opaque(r, g, b)
}
fn radial(angle: f32) -> Vec3 {
    vec3(angle.cos(), 0., angle.sin())
}
fn branch(out: &mut Batch, a: Vec3, b: Vec3, r: f32) {
    let axis = (b - a).normalize();
    let u = axis.cross(Vec3::unit_x()).normalize() * r;
    let v = axis.cross(u);
    let offset = |i: usize| {
        let t = i as f32 * std::f32::consts::TAU / 6.;
        u * t.cos() + v * t.sin()
    };
    for i in 0..6 {
        let (p, q) = (offset(i), offset(i + 1));
        out.quad(a + p, a + q, b + q * 0.44, b + p * 0.44);
    }
    out.1.resize(out.0.len(), Srgba::new_opaque(92, 72, 56));
}

pub(super) fn grow(
    out: &mut Batch,
    species: &str,
    (axis, w, h, top): (Line, f32, f32, f32),
) -> Option<()> {
    if out.0.len() > 3_000_000 || h < 1. || w < 1. || axis.len < 1. {
        return None;
    }
    let base = world(axis.at(axis.len * 0.5, 0.), top - h);
    let mut seed = Seed(base.x.to_bits().rotate_left(11) ^ base.z.to_bits());
    let unit = Vec3::unit_y();
    let height = h * 0.0254;
    let width = w * 0.0254;
    let depth = axis.len * 0.0254;
    let scale = |v: Vec3| vec3(v.x * width, v.y * height, v.z * depth);
    let grass = species.starts_with("Calamagrostis")
        || species.to_ascii_lowercase().contains("grass")
        || species.starts_with("Yucca")
        || species.starts_with("Agave");
    let pine = matches!(
        species.split_whitespace().next(),
        Some("Pinus" | "Picea" | "Abies" | "Sequoia")
    );
    let tree = h > 122.;
    let flower = match species.split_whitespace().next()? {
        "Potentilla" | "Hypericum" | "Cornus" | "Ruta" => Some([251, 196, 39]),
        "Gypsophila" => Some([249, 247, 230]),
        "Kalmia" | "Rhododendron" => Some([225, 152, 173]),
        _ => None,
    };
    if grass {
        for i in 0..160 {
            let angle = i as f32 * 2.4;
            let side = scale(radial(angle + 1.57) * 0.013);
            let reach = seed.next();
            let start = base + scale(radial(angle) * 0.1 * reach);
            let mid = start + scale(radial(angle) * 0.14 * reach + unit * 0.43);
            let tip = start + scale(radial(angle) * 0.26 * reach + unit * (0.98 - reach * 0.45));
            out.quad(start - side, start + side, mid + side, mid - side);
            out.0.extend([mid - side, mid + side, tip]);
            out.1.resize(
                out.0.len(),
                tinted([144, 149, 74], 0.65 + seed.next() * 0.55),
            );
        }
        return Some(());
    }
    let color = if pine {
        [49, 86, 55]
    } else if tree {
        [87, 116, 57]
    } else {
        [86, 124, 60]
    };
    let radius = width.min(depth).min(height);
    if tree {
        branch(out, base, base + unit * height * 0.76, radius * 0.038);
    }
    let clusters = if tree { 58 } else { 22 };
    let leaf_count = if tree { 114 } else { 36 };
    for i in 0..clusters {
        let y = (i as f32 + 0.5) / clusters as f32;
        let r = if pine {
            (1. - y) * 0.42
        } else {
            (y * (1. - y)).sqrt() * 0.8
        };
        let dir = radial(2.39996 * i as f32 + seed.next() * 0.25);
        let level = if pine && tree {
            0.41 + y * 0.49
        } else if tree {
            0.31 + y * 0.59
        } else {
            0.13 + y * 0.73
        };
        let center = base + scale(dir * r * (0.6 + seed.next() * 0.4) + unit * level);
        let start = base + unit * height * (level * 0.7);
        if tree {
            branch(out, start, center, radius * 0.011);
        }
        let light = 0.67 + seed.next() * 0.37 + y * 0.22;
        for j in 0..leaf_count {
            let angle = j as f32 * 2.4 + seed.next() * 0.24;
            let t = seed.next() * 2. - 1.;
            let normal = radial(angle) * (1. - t * t).sqrt() + unit * t;
            let p = center + scale(normal) * (0.05 + seed.next() * 0.09);
            let size = if tree { 0.032 } else { 0.065 };
            let u = scale(radial(angle + 1.57)) * size;
            let v = scale(normal.cross(radial(angle + 1.57))) * size;
            let bloom = flower.is_some() && t > 0. && seed.next() < 0.55;
            let c = if bloom {
                flower.unwrap_or(color)
            } else {
                color
            };
            let shade = tinted(c, light * (0.72 + seed.next() * 0.5));
            out.quad(p - u, p + v, p + u, p - v);
            out.1.resize(out.0.len(), shade);
        }
    }
    Some(())
}
