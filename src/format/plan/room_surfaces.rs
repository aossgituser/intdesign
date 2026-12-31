//! Design layout 7 partitions existing surfaces before material batching.
//! Only the display mesh changes. Source walls, holes and decks remain intact.
use super::{
    flooring::{self, Covering},
    *,
};

pub(super) fn regions(level: &Floor) -> Vec<Covering> {
    let mut regions: Vec<_> = level
        .rooms
        .iter()
        .enumerate()
        .filter(|(_, room)| rooms::has_floor(&room.name))
        .map(|(id, room)| Covering {
            key: [0; 16],
            size: room.extent.into(),
            center: vec2(room.center.x, room.center.z),
            area: room.extent[0] * room.extent[1],
            id,
        })
        .collect();
    // A small enclosed space takes precedence over a larger overlapping one.
    regions.sort_by(|a, b| a.area.total_cmp(&b.area));
    regions
}

pub(super) fn split(
    tri: [Vec3; 3],
    wall: bool,
    regions: &[Covering],
    mut emit: impl FnMut([Vec3; 3], Option<usize>),
) {
    let [a, b, c] = tri;
    let normal = (b - a).cross(c - a);
    if normal.magnitude2() < 1e-16 || (!wall && (a.y != b.y || b.y != c.y)) {
        return emit(tri, None);
    }
    let mut facing = Vec::new();
    let regions = if wall {
        // Test slightly in front of this face. The other side of a
        // partition belongs to its own room, even with identical paint.
        let n = normal.normalize();
        if n.y.abs() > 0.001 {
            return emit(tri, None);
        }
        let direction = vec2(n.x, n.z);
        let origin = vec2(a.x, a.z);
        for r in regions {
            if (r.center - origin).dot(direction) <= 0. {
                continue;
            }
            facing.push(Covering {
                center: r.center - direction * 0.09,
                ..*r
            });
        }
        &facing[..]
    } else {
        regions
    };
    // The same rectangular clip as the slab importer, now in model metres.
    let swap = |p: Vec3| vec3(p.x, p.z, p.y);
    flooring::polygons(
        tri.map(swap),
        usize::MAX,
        regions,
        |[a, b, c]| (b - a).cross(c - a).magnitude2() > 1e-16,
        |face, id| {
            emit(face.map(swap), (id != usize::MAX).then_some(id));
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rooms() -> Vec<Covering> {
        regions(&Floor {
            index: 2,
            walls: vec![],
            rooms: [-1., 1.]
                .map(|x| Room {
                    name: "Study".into(),
                    center: vec3(x, 1.524, 0.),
                    extent: [2., 4.],
                    size: 20_f32.sqrt(),
                })
                .into(),
        })
    }

    #[test]
    fn one_material_has_two_independent_room_floors_without_new_area() {
        let tri = [vec3(-2., 3., -2.), vec3(2., 3., -2.), vec3(-2., 3., 2.)];
        let mut areas = [0.; 2];
        split(tri, false, &rooms(), |[a, b, c], id| {
            let area = (b - a).cross(c - a).y * -0.5;
            assert!(area > 0.);
            areas[id.unwrap()] += area;
        });
        assert_eq!(areas, [6., 2.]);
    }

    #[test]
    fn opposite_faces_and_a_wall_crossing_rooms_keep_separate_targets() {
        let mut wall = [vec3(0., 0., -2.), vec3(0., 2., -2.), vec3(0., 0., 2.)];
        for room in [1, 0] {
            let mut count = 0;
            split(wall, true, &rooms(), |_, id| {
                assert_eq!(id, Some(room));
                count += 1;
            });
            assert_eq!(count, 1);
            wall.swap(1, 2);
        }
        let wall = [vec3(-2., 0., -2.), vec3(2., 0., -2.), vec3(-2., 2., -2.)];
        let mut areas = [0.; 2];
        split(wall, true, &rooms(), |[a, b, c], id| {
            areas[id.unwrap()] += (b - a).cross(c - a).z * 0.5;
        });
        assert_eq!(areas, [3., 1.]);
    }
}
