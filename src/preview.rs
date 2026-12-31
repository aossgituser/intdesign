// Orthographic thumbnail of the same meshes and transforms used for native insertion.
use crate::chief::{Design, Room};
use anyhow::Result;
use atelier::{document::Document, library::Item};
use image::{Rgb, RgbImage};
use three_d_asset::{Geometry, prelude::*};

struct Canvas {
    image: RgbImage,
    depth: Vec<f32>,
}
const N: u32 = 720;
impl Canvas {
    fn face(&mut self, [a, b, c]: [Vec3; 3], color: [u8; 3]) {
        let cross = |p: Vec3, q: Vec3| p.x * q.y - p.y * q.x;
        let area = cross(b - a, c - a);
        if area.abs() < 1e-5 {
            return;
        }
        let range = |a: f32, b: f32, c: f32| {
            (a.min(b).min(c) as u32)..(a.max(b).max(c).ceil() as u32).min(N)
        };
        for y in range(a.y, b.y, c.y) {
            for x in range(a.x, b.x, c.x) {
                let d = vec3(x as f32 + 0.5, y as f32 + 0.5, 0.) - a;
                let u = cross(d, c - a) / area;
                let v = cross(b - a, d) / area;
                if u.min(v) < 0. || u + v > 1. {
                    continue;
                }
                let z = a.z + u * (b.z - a.z) + v * (c.z - a.z);
                let i = (y * N + x) as usize;
                if z > self.depth[i] {
                    self.depth[i] = z;
                    self.image.put_pixel(x, y, Rgb(color));
                }
            }
        }
    }
}
pub fn render(room: &Room, d: &Design, floor: [u8; 3], angle: f32) -> Result<RgbImage> {
    let mut surface = Canvas {
        image: RgbImage::from_pixel(N, N, Rgb([242, 240, 235])),
        depth: vec![f32::NEG_INFINITY; (N * N) as usize],
    };
    let (w, l) = (room.width as f32, room.depth as f32);
    let scale = 650. / w.hypot(l).max(4.);
    let camera = Mat4::from_angle_x(Deg(35.)) * Mat4::from_angle_y(Deg(angle));
    let project = |p: Vec3| {
        let v = camera.transform_vector(p);
        vec3(360. + v.x * scale, 430. - v.y * scale, v.z)
    };
    let [a, b, c, e] =
        [(-w, -l), (w, -l), (w, l), (-w, l)].map(|(x, z)| project(vec3(x / 2., -0.001, z / 2.)));
    surface.face([a, b, c], floor);
    surface.face([a, c, e], floor);
    let mut doc = Document::default();
    for p in d.items.iter().filter(|p| p.include) {
        let Some(kind) = p.kind() else { continue };
        // Cut away panels on the camera side to keep the room visible.
        if kind == atelier::library::Furniture::Paint {
            let n = usize::from(p.turn == 90.);
            let mut normal = vec3(0., 0., 0.);
            normal[n * 2] = p.at[n].signum() as f32;
            if camera.transform_vector(normal).z > 0. {
                continue;
            }
        }
        let (_, model) = doc.insert_item(Item::furniture(kind), room.floor, [0.; 3], 1.)?;
        let size = kind.size();
        let s = |i: usize| (p.size[i] / size[i]) as f32;
        let transform = Mat4::from_translation(vec3(p.at[0] as f32, p.lift as f32, p.at[1] as f32))
            * Mat4::from_angle_y(Deg(p.turn as f32))
            * Mat4::from_nonuniform_scale(s(0), s(1), s(2));
        for part in model.geometries {
            let mut rgb = p.rgb;
            if kind.studio()
                && let Some(i) = part.material_index
            {
                let c = model.materials[i].albedo;
                if [c.r, c.g, c.b] != [255; 3] {
                    rgb = [c.r, c.g, c.b];
                }
            }
            if let Geometry::Triangles(mesh) = part.geometry {
                let verts: Vec<_> = mesh
                    .positions
                    .to_f32()
                    .iter()
                    .map(|v| ((transform * part.transformation) * v.extend(1.)).truncate())
                    .collect();
                mesh.for_each_triangle(|i, j, k| {
                    let points = [verts[i], verts[j], verts[k]];
                    let normal = (points[1] - points[0])
                        .cross(points[2] - points[0])
                        .normalize();
                    let brightness = 0.73 + 0.32 * normal.dot(vec3(-0.4, 0.85, 0.32));
                    surface.face(
                        points.map(project),
                        rgb.map(|v| (v as f32 * brightness) as u8),
                    );
                });
            }
        }
    }
    Ok(surface.image)
}
