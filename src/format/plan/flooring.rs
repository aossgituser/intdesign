//! Room finish assemblies are distinct from the structural slab layers.
use super::*;

#[derive(Clone, Copy)]
pub(super) struct Covering {
    pub(super) key: [u8; 16],
    pub(super) size: Vec2,
    pub(super) center: Vec2,
    pub(super) area: f32,
    pub(super) id: usize,
}

pub(super) fn read(room: Data, lib: &symbols::Library, version: Revision) -> Option<Covering> {
    let rooms::Bounds { center, size, .. } = rooms::bounds(room, version)?;
    let id = memmem::find_iter(room, &2u32.to_le_bytes())
        .filter_map(|p| surface_layer(&room[p + 4..]))
        .find(|&id| id != INHERIT && lib.paint(id).is_some())?;
    Some(Covering {
        key: room.get(8..24)?.try_into().ok()?,
        size,
        center,
        area: size.x * size.y,
        id,
    })
}

fn contains(points: &[Vec2], p: Vec2) -> bool {
    let mut inside = false;
    for (&a, &b) in points.iter().zip(points.iter().cycle().skip(1)) {
        if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) * (b.x - a.x) / (b.y - a.y) {
            inside = !inside;
        }
    }
    inside
}

// Some slabs span multiple rooms without separate finish polygons.
// Use the finish with the largest estimated area inside this contour.
pub(super) fn predominant(points: &[Vec2], rooms: &[Covering]) -> Option<usize> {
    let mut areas = std::collections::BTreeMap::new();
    for room in rooms {
        if contains(points, room.center) {
            *areas.entry(room.id).or_insert(0f32) += room.area;
        }
    }
    let mut best = None;
    let mut max = 0.;
    for (id, area) in areas {
        if area > max {
            max = area;
            best = Some(id);
        } else if area == max {
            best = None;
        }
    }
    best
}

// Split only existing slab triangles so an estimated room footprint
// cannot fill a void or project beyond a deck. Smaller rooms win overlaps.
pub(super) fn partition(
    tri: [Vec2; 3],
    fallback: usize,
    rooms: &[Covering],
    emit: impl FnMut([Vec2; 3], usize),
) {
    polygons(
        tri,
        fallback,
        rooms,
        |[a, b, c]| (b - a).perp_dot(c - a).abs() > 0.00001,
        emit,
    );
}

// Clip a floor triangle in XY, or a vertical wall triangle in XZ with its
// elevation as a third, interpolated coordinate. Keep source winding.
pub(super) fn polygons<V>(
    tri: [V; 3],
    fallback: usize,
    rooms: &[Covering],
    valid: impl Fn([V; 3]) -> bool,
    mut emit: impl FnMut([V; 3], usize),
) where
    V: Copy
        + std::ops::IndexMut<usize, Output = f32>
        + std::ops::Add<Output = V>
        + std::ops::Sub<Output = V>
        + std::ops::Mul<f32, Output = V>,
{
    if rooms.is_empty() || rooms.len() > 64 {
        return emit(tri, fallback);
    }
    let mut pieces = vec![tri.to_vec()];
    let mut painted = Vec::new();
    for room in rooms {
        let min = room.center - room.size * 0.5;
        let max = room.center + room.size * 0.5;
        let mut outside = Vec::new();
        for mut poly in pieces {
            if (0..2).any(|axis| {
                poly.iter().all(|v| v[axis] <= min[axis])
                    || poly.iter().all(|v| v[axis] >= max[axis])
            }) {
                outside.push(poly);
                continue;
            }
            for (axis, edge, sign) in [
                (0, min.x, 1.),
                (0, max.x, -1.),
                (1, min.y, 1.),
                (1, max.y, -1.),
            ] {
                let mut yes = vec![];
                let mut no = vec![];
                for (&a, &b) in poly.iter().zip(poly.iter().cycle().skip(1)) {
                    let da = (a[axis] - edge) * sign;
                    let db = (b[axis] - edge) * sign;
                    if da >= 0. {
                        yes.push(a);
                    }
                    if da <= 0. {
                        no.push(a);
                    }
                    if da * db < 0. {
                        let mut v = a + (b - a) * (da / (da - db));
                        v[axis] = edge;
                        yes.push(v);
                        no.push(v);
                    }
                }
                if no.len() >= 3 {
                    outside.push(no);
                }
                poly = yes;
                if poly.len() < 3 {
                    break;
                }
            }
            if poly.len() >= 3 {
                painted.push((poly, room.id));
            }
            if painted.len() + outside.len() > 128 {
                return emit(tri, fallback);
            }
        }
        pieces = outside;
    }
    for (poly, id) in painted
        .into_iter()
        .chain(pieces.into_iter().map(|p| (p, fallback)))
    {
        for w in poly[1..].windows(2) {
            let face = [poly[0], w[0], w[1]];
            if valid(face) {
                emit(face, id);
            }
        }
    }
}
// Room label centers can shift along a hall. If two linked rooms with
// one material have matching side edges, fill a short intervening strip.
// These candidates rank after every explicit room. The slab tessellation
// still controls the outer boundary, holes and changes of level.
fn continuation(a: Covering, b: Covering) -> Option<Covering> {
    if a.id != b.id {
        return None;
    }
    for axis in 0..2 {
        let cross = 1 - axis;
        let width = a.size[cross].min(b.size[cross]);
        if (a.center[cross] - b.center[cross]).abs() > 0.05
            || (a.size[cross] - b.size[cross]).abs() > 0.05
        {
            continue;
        }
        let (first, last) = if a.center[axis] < b.center[axis] {
            (a, b)
        } else {
            (b, a)
        };
        let start = first.center[axis] + first.size[axis] * 0.5;
        let end = last.center[axis] - last.size[axis] * 0.5;
        let gap = end - start;
        if gap > 0.05 && gap <= 60f32.min(width * 0.5) {
            let mut center = (a.center + b.center) * 0.5;
            let mut size = a.size;
            center[axis] = (start + end) * 0.5;
            size[axis] = gap;
            size[cross] = width;
            return Some(Covering {
                center,
                size,
                area: width * gap,
                ..a
            });
        }
    }
    None
}

pub(super) fn linked(rooms: &[Covering], keys: Data) -> Vec<Covering> {
    if keys.len() > 64 * 16 {
        return vec![];
    }
    let mut result: Vec<_> = rooms
        .iter()
        .filter(|r| keys.as_chunks::<16>().0.contains(&r.key))
        .copied()
        .collect();
    result.sort_by(|a, b| a.area.total_cmp(&b.area));
    let count = result.len();
    if count >= 64 {
        return result;
    }
    for i in 0..count {
        for j in i + 1..count {
            if let Some(strip) = continuation(result[i], result[j]) {
                result.push(strip);
                if result.len() == 64 {
                    return result;
                }
            }
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aligned_finishes_fill_only_unclaimed_space_on_the_same_deck() {
        let a = Covering {
            key: [1; 16],
            size: vec2(80., 70.),
            center: vec2(0., 0.),
            area: 5600.,
            id: 33,
        };
        let b = Covering {
            key: [2; 16],
            center: vec2(0., 100.),
            ..a
        };
        let c = Covering {
            key: [3; 16],
            center: vec2(0., 50.),
            size: vec2(12., 12.),
            area: 144.,
            id: 19,
        };
        assert!(continuation(a, Covering { id: 99, ..b }).is_none());
        assert!(
            continuation(
                a,
                Covering {
                    center: vec2(3., 100.),
                    ..b
                }
            )
            .is_none()
        );
        assert!(
            continuation(
                a,
                Covering {
                    center: vec2(0., 140.),
                    ..b
                }
            )
            .is_none()
        );
        let keys = [[3; 16], [1; 16], [2; 16]].concat();
        let rooms = [b, c, a];
        assert_eq!(linked(&rooms, &keys[..32]).len(), 2);
        let list = linked(&rooms, &keys);
        assert_eq!(list.len(), 4);
        let mut area = [0f32; 3];
        partition(
            [vec2(-30., 50.), vec2(30., 50.), vec2(0., 60.)],
            0,
            &list,
            |[a, b, c], id| {
                let i = match id {
                    19 => 1,
                    33 => 2,
                    _ => 0,
                };
                area[i] += (b - a).perp_dot(c - a) * 0.5;
            },
        );
        assert_eq!(area, [0., 72., 228.]);
    }
    #[test]
    fn linked_finishes_preserve_triangle_area_and_winding() {
        let room = |id, key, size| Covering {
            key: [key; 16],
            center: vec2(2., 2.),
            size: vec2(size, size),
            area: size * size,
            id,
        };
        let rooms = [room(1, 1, 4.), room(2, 2, 2.), room(3, 3, 1.)];
        let keys = [[1; 16], [2; 16]].concat();
        let list = linked(&rooms, &keys);
        let mut area = [0.; 4];
        partition(
            [vec2(0., 0.), vec2(10., 0.), vec2(0., 10.)],
            0,
            &list,
            |[a, b, c], id| {
                let delta = (b - a).perp_dot(c - a) * 0.5;
                assert!(delta > 0.);
                area[id] += delta;
            },
        );
        assert_eq!(area, [34., 12., 4., 0.]);
    }

    #[test]
    fn area_estimate_excludes_rooms_outside_a_concave_slab() {
        let slab = [
            vec2(0., 0.),
            vec2(6., 0.),
            vec2(6., 2.),
            vec2(3., 2.),
            vec2(3., 6.),
            vec2(0., 6.),
        ];
        let rooms = [
            Covering {
                key: [0; 16],
                size: vec2(1., 1.),
                center: vec2(4., 4.),
                area: 200.,
                id: 87,
            },
            Covering {
                key: [0; 16],
                size: vec2(1., 1.),
                center: vec2(1., 4.),
                area: 8.,
                id: 44,
            },
            Covering {
                key: [0; 16],
                size: vec2(1., 1.),
                center: vec2(1., 1.),
                area: 8.,
                id: 53,
            },
            Covering {
                key: [0; 16],
                size: vec2(1., 1.),
                center: vec2(5., 1.),
                area: 2.,
                id: 53,
            },
        ];
        assert_eq!(predominant(&slab, &rooms[..1]), None);
        assert_eq!(predominant(&slab, &rooms[..2]), Some(44));
        assert_eq!(predominant(&slab, &rooms[..3]), None);
        assert_eq!(predominant(&slab, &rooms), Some(53));
    }
}
