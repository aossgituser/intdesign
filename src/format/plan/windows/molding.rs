//! Scaled casing, header and sill sections in the opening's six molding slots.
use super::*;
use std::sync::Arc;

pub(super) type Slots = [Option<Arc<Section>>; 6];

pub(super) fn read(t: Data, version: Revision, defaults: &Slots) -> Slots {
    let at = shape_offset(version) + 144;
    if u(t, at) != 6 {
        return defaults.clone();
    }
    let mut slots = Slots::default();
    let mut pos = at + 4;
    for slot in &mut slots {
        match t.get(pos) {
            Some(0) => pos += 1,
            Some(1) => {
                pos += 9;
                let end = pos + 4 + u(t, pos + 4);
                let Some(r) = t
                    .get(pos..end)
                    .filter(|r| r.starts_with(b"\xcd\xab\x5d\0") && r.len() >= 12)
                else {
                    break;
                };
                *slot = records(&r[8..])
                    .find(|(k, _)| *k == 122)
                    .and_then(|(_, shape)| Section::parse(shape, version))
                    .map(Arc::new);
                pos = end;
            }
            _ => break,
        }
    }
    slots
}

pub(super) struct Section {
    points: Vec<Vec2>,
    caps: Vec<usize>,
    size: Vec2,
}

impl Section {
    fn parse(shape: Data, version: Revision) -> Option<Self> {
        // The counted inline edges omit the tag and size of a CAD record.
        // Find the list using its first edge and validate the whole loop.
        let start = shape.windows(50).position(|w| {
            (3..=64).contains(&u(w, 0))
                && matches!(&w[4..6], [31 | 40, 0])
                && matches!(&w[44..48], [255, 255, 4, 0 | 32])
        })?;
        let mut offset = start + 4;
        let mut points: Vec<Vec2> = vec![];
        for _ in 0..u(shape, start) {
            let arc = match shape.get(offset..offset + 2)? {
                [31, 0] => false,
                [40, 0] => true,
                _ => return None,
            };
            let extra = match (shape.get(offset + 89)?, version) {
                (0, _) => 0,
                (1, Revision::X17) => 292,
                (1, Revision::X18) => 298,
                _ => return None,
            };
            let end = offset + extra + if arc { 142 } else { 90 };
            let edge = drawing::edge(shape.get(offset + 44..end)?, arc)?;
            if let Some(p) = points.last() {
                if (*p - edge[0]).magnitude() > 0.01 {
                    return None;
                }
            } else {
                points.push(edge[0]);
            }
            points.extend_from_slice(&edge[1..]);
            if points.len() > 257 {
                return None;
            }
            offset = end;
        }
        if (points.pop()? - points[0]).magnitude() > 0.01 {
            return None;
        }
        let mut min = points[0];
        let mut max = min;
        for p in &points {
            min = vec2(min.x.min(p.x), min.y.min(p.y));
            max = vec2(max.x.max(p.x), max.y.max(p.y));
        }
        let size = max - min;
        if !(0.01..=24.).contains(&size.x) || !(0.01..=36.).contains(&size.y) {
            return None;
        }
        for p in &mut points {
            *p = vec2((p.x - min.x) / size.x, (p.y - min.y) / size.y);
        }
        // A reversed section with a full-height back on the right and a
        // relieved left face must still put its flat edge against the wall.
        let back = |x: f32| {
            points
                .iter()
                .zip(points.iter().cycle().skip(1))
                .any(|(a, b)| {
                    (a.x - x).abs() < 1e-4 && (b.x - x).abs() < 1e-4 && (a.y - b.y).abs() > 0.999
                })
        };
        if back(1.) && !back(0.) {
            for p in &mut points {
                p.x = 1. - p.x;
            }
        }
        let coords: Vec<f64> = points
            .iter()
            .flat_map(|p| [p.x as f64, p.y as f64])
            .collect();
        let caps = earcutr::earcut(&coords, &[], 2).ok()?;
        (!caps.is_empty()).then_some(Self { points, caps, size })
    }

    fn sweep<T: Copy>(&self, batch: &mut Batch, path: &[T], point: impl Fn(T, Vec2) -> Vec3) {
        let face = |t| self.points.iter().map(|&p| point(t, p)).collect::<Vec<_>>();
        let mut prev = face(path[0]);
        // Mirroring between wall faces and jambs changes handedness.
        // Orient cap triangles and the perimeter independently of the CAD
        // winding. The triangulator can reverse a clockwise input loop.
        let advance = point(path[1], Vec2::zero()) - point(path[0], Vec2::zero());
        let normal = (1..prev.len() - 1).fold(Vec3::zero(), |sum, i| {
            sum + (prev[i] - prev[0]).cross(prev[i + 1] - prev[0])
        });
        let reverse = normal.dot(advance) < 0.;
        let cap = |batch: &mut Batch, vertices: &[Vec3], out: Vec3| {
            for &[i, j, k] in self.caps.as_chunks::<3>().0 {
                let (a, b, c) = (vertices[i], vertices[j], vertices[k]);
                batch.0.extend(if (b - a).cross(c - a).dot(out) < 0. {
                    [a, c, b]
                } else {
                    [a, b, c]
                });
            }
        };
        cap(batch, &prev, -advance);
        for &t in &path[1..] {
            let next = face(t);
            for i in 0..prev.len() {
                let j = (i + 1) % prev.len();
                let (i, j) = if reverse { (j, i) } else { (i, j) };
                batch.quad(prev[i], prev[j], next[j], next[i]);
            }
            prev = next;
        }
        let n = path.len();
        cap(
            batch,
            &prev,
            point(path[n - 1], Vec2::zero()) - point(path[n - 2], Vec2::zero()),
        );
    }
}

pub(super) fn trim(
    batch: &mut Batch,
    line: Line,
    depth: f32,
    o: &Opening,
    profile: &Profile,
    side: usize,
    dims: (f32, f32, f32, f32),
) {
    let (width, header, projection, sign) = dims;
    let (l, r, b, t) = (o.left, o.right, o.low, o.high);
    let [left, right] = o.style.joint.map(|joint| joint.unwrap_or(width));
    let [sl, sr] = o.style.joint.map(|joint| joint.unwrap_or(width + 0.5));
    let axis = Line {
        origin: line.at(0., sign * (depth + projection) * 0.5),
        ..line
    };
    let locate = |x, y, z| world(line.at(x, sign * (depth * 0.5 + y)), z);
    let sections = &o.style.moldings;
    let jamb = sections[side].as_deref();
    let cap = sections[side + 2].as_deref();
    // Carry every station of the casing through both corner miters.
    // Separate lintels retain their own cross section and square ends.
    if let Some(section) = jamb
        && matches!(o.style.head, Head::Flat)
        && cap.is_none()
        && left > 0.
        && right > 0.
    {
        let path = [
            (l, b, -left, 0.),
            (l, t, -left, header),
            (r, t, right, header),
            (r, b, right, 0.),
        ];
        section.sweep(batch, &path, |(x, z, dx, dz), p| {
            locate(x + p.y * dx, p.x * projection, z + p.y * dz)
        });
    } else {
        if let Some(section) = cap.or(jamb) {
            let size = cap.map_or(vec2(projection, header), |s| s.size);
            let mut path = vec![l - left, l];
            o.add_profile_cuts(&mut path);
            path.extend([r, r + right]);
            path.dedup();
            section.sweep(batch, &path, |x, p| {
                locate(x, p.x * size.x, o.span(x)[1] + p.y * size.y)
            });
        } else {
            profile.solid(
                batch,
                axis,
                projection,
                [l - left, r + right],
                [t, t + header],
                true,
            );
        }
        for (x, w) in [(l, -left), (r, right)] {
            if w == 0. {
                continue;
            }
            if let Some(section) = jamb {
                section.sweep(batch, &[b, o.span(x)[1]], |z, p| {
                    locate(x + w * p.y, p.x * projection, z)
                });
            } else {
                profile.solid(
                    batch,
                    axis,
                    projection,
                    [x + w.min(0.), x + w.max(0.)],
                    [b, t],
                    false,
                );
            }
        }
    }
    if let Some(section) = &sections[side + 4] {
        section.sweep(batch, &[l - sl, r + sr], |x, p| {
            locate(x, p.x * section.size.x, b + (p.y - 1.) * section.size.y)
        });
    } else {
        profile.solid(
            batch,
            axis,
            projection + 1.,
            [l - sl, r + sr],
            [b - o.rail_width(), b],
            false,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(kind: u16, body: &[u8]) -> Vec<u8> {
        let mut r = b"\xcd\xab".to_vec();
        r.extend(kind.to_le_bytes());
        r.extend((body.len() as u32 + 4).to_le_bytes());
        r.extend(body);
        r
    }

    #[test]
    fn closed_chamfer_is_normalized_and_inherited_by_slot() {
        let mut path = 5u32.to_le_bytes().to_vec();
        let vertices = [(4f64, 3f64), (4., 7.), (4.5, 7.), (5., 6.5), (5., 3.)];
        for (&(x, y), &(a, b)) in vertices.iter().zip(vertices.iter().cycle().skip(1)) {
            let len = (a - x).hypot(b - y);
            let mut edge = vec![0; 44];
            edge[0] = 31;
            edge[40..44].copy_from_slice(&[255, 255, 4, 32]);
            for v in [x, y, (a - x) / len, (b - y) / len, len] {
                edge.extend(v.to_le_bytes());
            }
            edge.extend([0, 0, 0, 0, 48, 0]);
            path.extend(edge);
        }
        let mut t = vec![0; shape_offset(Revision::X17) + 144];
        t.extend(6u32.to_le_bytes());
        t.extend([0, 1]);
        t.extend(33u64.to_le_bytes());
        t.extend(record(93, &record(122, &path)));
        t.extend([0; 4]);
        let slots = read(&t, Revision::X17, &Default::default());
        assert!(slots[0].is_none());
        let inherited = read(&[0; 220], Revision::X17, &slots);
        let section = inherited[1].as_ref().unwrap();
        assert_eq!(section.size, vec2(1., 4.));
        assert_eq!(section.points[2], vec2(0.5, 1.));
        let mut batch = Batch::default();
        section.sweep(&mut batch, &[0., 12.], |x, p| vec3(x, p.x, p.y));
        assert_eq!(batch.0.len(), 48);
        // The same authored section turns two corners on opposite wall
        // faces. Check outward normals even after mirroring the sweep.
        for sign in [-1., 1.] {
            let mut batch = Batch::default();
            section.sweep(
                &mut batch,
                &[
                    (0., 0., -1., 0.),
                    (0., 4., -1., 1.),
                    (5., 4., 1., 1.),
                    (5., 0., 1., 0.),
                ],
                |(x, y, dx, dy), p| vec3(x + p.y * dx, y + p.y * dy, sign * p.x),
            );
            assert_eq!(batch.0.len(), 3 * 5 * 6 + 2 * 3 * 3);
            for &[a, b, c] in batch.0.as_chunks::<3>().0 {
                let n = (b - a).cross(c - a);
                if [a, b, c].iter().all(|p| p.z == 0.) {
                    assert!(n.z * sign < 0.);
                }
                if [a, b, c].iter().all(|p| p.y == 0.) {
                    assert!(n.y < 0.);
                }
            }
        }
        assert!(read(&t[..t.len() - 5], Revision::X17, &slots)[1].is_none());
        let mut extended = path.clone();
        extended[4 + 89] = 1;
        extended.splice(94..94, vec![0x55; 298]);
        assert_eq!(
            Section::parse(&extended, Revision::X18).unwrap().points,
            section.points
        );
        assert!(Section::parse(&extended, Revision::X17).is_none());
        let end = path.len() - 14;
        path[end..end + 8].copy_from_slice(&2f64.to_le_bytes());
        assert!(Section::parse(&path, Revision::X17).is_none());
    }
}
