//! Upper and lower wall assemblies. The lower layer list has its own
//! style ID and lateral offset, independent of the upper wall finish.
use super::*;

// A short return ending at the origin can precede the two full
// wall profiles. Its length describes a corner, not the face offset.
pub(super) fn return_depth(wall: &crate::model::Wall) -> Option<f64> {
    let [cap, a, b, ..] = wall.profiles.as_slice() else {
        return None;
    };
    let half = -a.along[0];
    (wall.openings.is_empty()
        && cap.along[1] == 0.
        && cap.along[0] < -half
        && a.along == b.along
        && a.heights == b.heights
        && (2.0..6.).contains(&half)
        && (a.along[1] - wall.length - half).abs() < 0.001
        && half * 2. < wall.depth)
        .then_some(half * 2.)
}

// Keep the original batches through material and room grouping, then
// bring the two wall faces and their trim in to the measured width.
pub(super) fn correct_returns(project: &mut Project) {
    let mut changes = std::collections::HashMap::new();
    for floor in &mut project.floors {
        for (index, wall) in floor.walls.iter_mut().enumerate() {
            if let Some(depth) = return_depth(wall) {
                let [x, y] = wall.origin;
                let [dx, dy] = wall.direction;
                let center = world(vec2(x as f32, y as f32), 0.);
                let normal = vec3(-dy as f32, 0., -dx as f32);
                let inset = ((wall.depth - depth) * 0.5) as f32 * 0.0254;
                let radius = wall.depth as f32 * 0.5 * 0.0254;
                changes.insert(
                    ObjectId::Wall {
                        floor: floor.index,
                        index,
                    },
                    (center, normal, inset, radius),
                );
                wall.depth = depth;
            }
        }
    }
    if changes.is_empty() {
        return;
    }
    for (&part, owner) in &project.owners {
        let Some(&(center, normal, inset, radius)) = changes.get(owner) else {
            continue;
        };
        let primitive = &mut project.model.geometries[part];
        if (primitive.name.ends_with("/walls") || primitive.name.ends_with("/frames"))
            && let CpuGeometry::Triangles(mesh) = &mut primitive.geometry
            && let Positions::F32(points) = &mut mesh.positions
        {
            project
                .interior
                .original_bounds
                .entry(part)
                .or_insert_with(|| AxisAlignedBoundingBox::new_with_positions(points));
            for v in points {
                let side = ((*v - center).dot(normal) / radius).clamp(-1., 1.);
                *v -= normal * (side * inset);
            }
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Lower {
    pub z: f32,
    pub id: usize,
    pub offset: f32,
}

pub(super) fn lower(
    r: Data,
    profiles: usize,
    count: usize,
    table: usize,
    stride: usize,
    len: f32,
) -> Option<Lower> {
    if stride == 0 || !(1..=32).contains(&u(r, table.checked_sub(32)?)) {
        return None;
    }
    let base = table + (u(r, table - 32) - 1) * stride + 20;
    let tail = r.get(base..)?;
    let q = base + memmem::find(tail, b"\xc9\xff\xff\xff\x01\x01")? + 54;
    let n = u(r, q - 32);
    let offset = f(r, q - 40);
    if !(1..=32).contains(&n)
        || u(r, q - 12) != 0
        || f(r, q - 8) != 1.
        || r.get(q + 19) != Some(&1)
        || offset.abs() > 12.
        || !offset.is_finite()
        || r.get(q + (n - 1) * stride + 19).is_none()
    {
        return None;
    }
    let id = u(r, q) & 65535;
    if id == INHERIT || id == u(r, table) & 65535 {
        return None;
    }
    let mut split = None;
    for i in 0..count {
        let p = profiles + i * 89;
        let z = f(r, p);
        let x = point(r, p + 16);
        let indices = u(r, p + 32);
        if indices & 65535 == 0
            && (1..=32).contains(&(indices >> 16))
            && z.abs() < 3000.
            && (z - f(r, p + 8)).abs() < 0.01
            && x.x.abs() < 12.
            && (x.y - len).abs() < 12.
        {
            if split.is_some_and(|h: f32| (h - z).abs() > 0.01) {
                return None;
            }
            split = Some(z);
        }
    }
    Some(Lower {
        z: split?,
        id,
        offset,
    })
}

#[derive(Clone, Copy)]
pub(super) struct Finish {
    pub id: usize,
    pub color: Srgba,
}

pub(super) struct Wall {
    pub axis: Line,
    pub depth: f32,
    pub inside: Finish,
    pub outside: Finish,
    pub lower: Option<(Lower, Finish)>,
}

// The single-depth wall mesh has no separate siding layer. Preserve
// cladding across a shallow full-width recess at the foot of a wall,
// otherwise a floor rim (or sky at a gable) shows through the facade.
fn rim_recess(
    wall: &Wall,
    profiles: &[(Vec2, Vec2)],
    x: f32,
    width: f32,
    head: f32,
    height: f32,
) -> bool {
    wall.inside.id != wall.outside.id
        && (3.0..=16.).contains(&height)
        && width >= 0.8 * wall.axis.len
        && x - width * 0.5 <= wall.depth
        && x + width * 0.5 >= wall.axis.len - wall.depth
        && profiles.iter().any(|(_, h)| h.x.max(h.y) > head + 8.)
}

// One floor rim can have a separate void per adjoining room.
// A change in floor level is allowed only if both sills follow
// the corresponding local base profiles and the thickness is constant.
// Leave the other openings in their original order for grouped trim.
pub(super) fn preserve_rims(wall: &Wall, profiles: &[(Vec2, Vec2)], holes: &mut Vec<Opening>) {
    if wall.inside.id == wall.outside.id {
        return;
    }
    let mut spans: Vec<_> = holes
        .iter()
        .enumerate()
        .filter(|(_, o)| o.kind == 54 && (3.0..=16.).contains(&(o.high - o.low)))
        .collect();
    if spans.is_empty() {
        return;
    }
    spans.retain(|(_, o)| {
        let x = (o.left + o.right) * 0.5;
        let base = profiles
            .iter()
            .filter(|(range, _)| range.x <= x && x <= range.y)
            .map(|(_, h)| h.x.min(h.y))
            .fold(f32::INFINITY, f32::min);
        (o.low - base).abs() < 0.1
    });
    spans.sort_by(|(_, a), (_, b)| a.left.total_cmp(&b.left));
    let mut remove = vec![false; holes.len()];
    let mut i = 0;
    while i < spans.len() {
        let first = spans[i].1;
        let mut right = first.right;
        let mut next = i + 1;
        while let Some(&(_, o)) = spans.get(next) {
            if ((o.high - o.low) - (first.high - first.low)).abs() > 0.01 || o.left > right + 0.02 {
                break;
            }
            right = right.max(o.right);
            next += 1;
        }
        if rim_recess(
            wall,
            profiles,
            (first.left + right) * 0.5,
            right - first.left,
            first.high,
            first.high - first.low,
        ) {
            for &(j, _) in &spans[i..next] {
                remove[j] = true;
            }
        }
        i = next;
    }
    let mut mask = remove.into_iter();
    holes.retain(|_| !mask.next().unwrap());
}
pub(super) struct Rim {
    axis: Line,
    radius: f32,
    low: f32,
    high: f32,
    finish: usize,
}

impl Shell {
    // A framed deck can occupy a shallow cut in an interior wall. Keep
    // the opening intact and match its actual vertical extent at slab time.
    pub(super) fn collect_wall_rims(&mut self, wall: &Wall, holes: &[Opening]) {
        if wall.inside.id != wall.outside.id || wall.inside.id == INHERIT {
            return;
        }
        for o in holes {
            if o.kind == 54 && (3.0..=16.).contains(&(o.high - o.low)) {
                self.wall_rims.push(Rim {
                    axis: Line {
                        origin: wall.axis.at(o.left, 0.),
                        len: o.right - o.left,
                        ..wall.axis
                    },
                    radius: wall.depth / 2.,
                    low: o.low,
                    high: o.high,
                    finish: wall.inside.id,
                });
            }
        }
    }

    pub(super) fn wall_rim_finish(&self, a: Vec2, b: Vec2, bottom: f32, top: f32) -> usize {
        let mut id = INHERIT;
        for rim in &self.wall_rims {
            let axis = rim.axis;
            if (rim.low - bottom).abs() > 0.05
                || (rim.high - top).abs() > 0.05
                || (b - a).perp_dot(axis.dir).abs() > 0.05
            {
                continue;
            }
            if [a, b].into_iter().all(|p| {
                let v = p - axis.origin;
                v.perp_dot(axis.dir).abs() <= rim.radius + 0.05
                    && (-0.05..=axis.len + 0.05).contains(&v.dot(axis.dir))
            }) {
                if id != INHERIT && id != rim.finish {
                    return INHERIT;
                }
                id = rim.finish;
            }
        }
        id
    }

    pub(super) fn strip(&mut self, wall: &Wall, x: [f32; 2], bottom: [f32; 2], top: [f32; 2]) {
        // Overlapping openings can clip one end of a sloped strip.
        let top = [top[0].max(bottom[0]), top[1].max(bottom[1])];
        let mut draw = |low: [f32; 2], high: [f32; 2], face: Finish, offset: f32| {
            if low[0] >= high[0] && low[1] >= high[1] {
                return;
            }
            let line = Line {
                origin: wall.axis.at(0., -offset / 2.),
                ..wall.axis
            };
            self.walls.solid(line, wall.depth - offset, x, low, high);
            // The first two triangles are inside, the next two outside.
            self.wall_ids.extend([wall.inside.id; 2]);
            self.wall_ids.extend([face.id; 2]);
            self.wall_ids.extend([wall.inside.id; 8]);
            self.walls.1.extend([wall.inside.color; 6]);
            self.walls.1.extend([face.color; 6]);
            self.walls.1.extend([wall.inside.color; 24]);
        };
        if let Some((layer, finish)) = wall.lower {
            let mid = [0, 1].map(|i| layer.z.clamp(bottom[i], top[i]));
            draw(bottom, mid, finish, layer.offset.min(wall.depth - 1.));
            draw(mid, top, wall.outside, 0.);
        } else {
            draw(bottom, top, wall.outside, 0.);
        }
    }
}

// A short passage in a low porch wall can leave a finish-thickness
// sliver between the door head and the void above the whole wall.
pub(super) fn entry_gap(
    holes: &[Opening],
    length: f32,
    x: [f32; 2],
    bottom: [f32; 2],
    top: [f32; 2],
) -> Option<[f32; 2]> {
    let [lo, hi] = [bottom[0], top[0]];
    if bottom[1] != lo || top[1] != hi || !(0.01..=1.).contains(&(hi - lo)) {
        return None;
    }
    holes.iter().find(|v| {
        v.kind == 54
            && v.left <= 0.
            && v.right >= length
            && (v.low - hi).abs() < 0.01
            && v.high - hi >= 60.
    })?;
    let door = holes.iter().find(|door| {
        door.kind == 9
            && door.left <= x[0] + 0.01
            && door.right >= x[1] - 0.01
            && (door.high - lo).abs() < 0.01
            && (6.0..=42.).contains(&(door.high - door.low))
    })?;
    let v = holes.iter().find(|v| {
        v.kind == 54
            && v.left <= door.left
            && v.right >= door.right
            && (v.high - door.low).abs() < 0.01
    })?;
    Some([v.low, v.high])
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn removes_only_the_strip_above_a_low_passage_between_voids() {
        let hole = |kind, left, right, low, high| Opening {
            kind,
            left,
            right,
            low,
            high,
            spec: &[],
            style: Default::default(),
        };
        let holes = [
            hole(9, 20., 80., 0., 24.),
            hole(54, 2., 98., -5., 0.),
            hole(54, -1., 101., 24.75, 110.),
        ];
        let gap = |h: &[Opening], x| entry_gap(h, 100., x, [24.; 2], [24.75; 2]).is_some();
        assert!(gap(&holes, [20., 80.]));
        assert!(gap(&holes, [25., 50.]));
        assert!(!gap(&holes, [0., 20.]));
        assert!(!gap(&holes[1..], [20., 80.]));
        assert!(!gap(&holes[..2], [20., 80.]));
        assert!(entry_gap(&holes, 100., [20., 80.], [24.; 2], [24.75, 25.]).is_none());
        let mut holes = holes;
        holes[2].low = 26.;
        assert!(entry_gap(&holes, 100., [20., 80.], [24.; 2], [26.; 2]).is_none());
        holes[2].low = 24.75;
        holes[0].kind = 10;
        assert!(!gap(&holes, [20., 80.]));
    }

    #[test]
    fn wall_paint_needs_a_matching_deck_recess_on_both_sides() {
        let mut wall = Wall {
            axis: Line {
                origin: vec2(72., 120.),
                dir: -Vec2::unit_y(),
                len: 100.,
            },
            depth: 7.,
            inside: Finish {
                id: 3,
                color: Srgba::WHITE,
            },
            outside: Finish {
                id: 4,
                color: Srgba::WHITE,
            },
            lower: None,
        };
        let mut cuts = [Opening {
            kind: 54,
            spec: &[],
            style: Default::default(),
            low: 96.,
            high: 107.,
            left: 10.,
            right: 80.,
        }];
        let (a, b) = (vec2(74.5, 40.), vec2(74.5, 110.));
        let mut shell = Shell::default();
        shell.collect_wall_rims(&wall, &cuts);
        wall.inside = wall.outside;
        cuts[0].kind = 10;
        shell.collect_wall_rims(&wall, &cuts);
        assert!(shell.wall_rims.is_empty());
        cuts[0].kind = 54;
        shell.collect_wall_rims(&wall, &cuts);
        assert_eq!(shell.wall_rim_finish(a, b, 96., 107.), 4);
        assert_eq!(shell.wall_rim_finish(b, a, 96., 107.), 4);
        assert_eq!(shell.wall_rim_finish(a, b, 95., 107.), INHERIT);
        assert_eq!(shell.wall_rim_finish(a, b, 96., 108.), INHERIT);
        assert_eq!(
            shell.wall_rim_finish(a, b + vec2(0., 2.), 96., 107.),
            INHERIT
        );
        assert_eq!(
            shell.wall_rim_finish(a, b - vec2(1., 0.), 96., 107.),
            INHERIT
        );
        assert_eq!(
            shell.wall_rim_finish(a + vec2(2., 0.), b + vec2(2., 0.), 96., 107.),
            INHERIT
        );
        wall.inside.id = 9;
        wall.outside = wall.inside;
        shell.collect_wall_rims(&wall, &cuts);
        assert_eq!(shell.wall_rim_finish(a, b, 96., 107.), INHERIT);
    }

    #[test]
    fn only_shallow_full_width_base_recesses_preserve_cladding() {
        let finish = |id| Finish {
            id,
            color: Srgba::WHITE,
        };
        let mut wall = Wall {
            axis: Line {
                origin: vec2(0., 0.),
                dir: Vec2::unit_x(),
                len: 125.,
            },
            inside: finish(9),
            outside: finish(12),
            lower: None,
            depth: 8.,
        };
        let profiles = [
            (vec2(0., 125.), vec2(110., 110.)),
            (vec2(0., 54.), vec2(176., 202.)),
        ];
        let check = |wall: &Wall, x, width, head, h| rim_recess(wall, &profiles, x, width, head, h);
        assert!(check(&wall, 62., 120., 121., 11.));
        assert!(check(&wall, 62., 144., 115.5, 5.5));
        assert!(!check(&wall, 62., 40., 121., 11.));
        let mut cuts = vec![Opening {
            kind: 54,
            spec: &[],
            style: Default::default(),
            low: 145.,
            high: 156.,
            left: 2.,
            right: 122.,
        }];
        preserve_rims(&wall, &profiles, &mut cuts);
        assert_eq!(cuts.len(), 1);
        assert!(!check(&wall, 62., 120., 183., 73.));
        assert!(!check(&wall, 15., 120., 121., 11.));
        wall.inside = wall.outside;
        assert!(!check(&wall, 62., 120., 121., 11.));
    }
    #[test]
    fn adjacent_rim_cuts_can_be_split_by_room_but_never_cross_a_break() {
        let finish = |id| Finish {
            id,
            color: Srgba::WHITE,
        };
        let wall = Wall {
            axis: Line {
                origin: vec2(0., 0.),
                dir: Vec2::unit_x(),
                len: 160.,
            },
            inside: finish(1),
            outside: finish(3),
            lower: None,
            depth: 6.,
        };
        let profiles = [
            (vec2(0., 160.), vec2(120., 120.)),
            (vec2(0., 160.), vec2(210., 210.)),
        ];
        let hole = |kind, left, right, high| Opening {
            spec: &[],
            style: Default::default(),
            left,
            right,
            low: 120.,
            high,
            kind,
        };
        for (join, top, count) in [(80.001, 130., 1), (81., 130., 3), (80., 132., 3)] {
            let mut holes = vec![
                hole(54, join, 157., top),
                hole(10, 20., 51., 130.),
                hole(54, 1., 80., 130.),
            ];
            preserve_rims(&wall, &profiles, &mut holes);
            assert_eq!(holes.len(), count);
            assert!(holes.iter().any(|o| o.kind == 10));
        }
    }

    #[test]
    fn stepped_rim_requires_matching_local_base_profiles() {
        let finish = |id| Finish {
            id,
            color: Srgba::WHITE,
        };
        let wall = Wall {
            axis: Line {
                origin: vec2(0., 0.),
                dir: Vec2::unit_x(),
                len: 200.,
            },
            inside: finish(1),
            outside: finish(3),
            lower: None,
            depth: 6.,
        };
        let profiles = [
            (vec2(0., 84.), vec2(114., 114.)),
            (vec2(84., 200.), vec2(120., 120.)),
            (vec2(0., 200.), vec2(210., 210.)),
        ];
        let cut = |left, right, low| Opening {
            spec: &[],
            style: Default::default(),
            kind: 54,
            left,
            right,
            low,
            high: low + 10.,
        };
        for (level, count) in [(120., 0), (116., 2)] {
            let mut holes = vec![cut(0., 84., 114.), cut(84., 200., level)];
            preserve_rims(&wall, &profiles, &mut holes);
            assert_eq!(holes.len(), count);
        }
    }
    #[test]
    fn lower_table_requires_a_matching_profile() {
        for stride in [324, 434] {
            let mut r = vec![0u8; 1200];
            let table = 150;
            r[table - 32] = 1;
            let q = 300;
            r[q - 54..q - 48].copy_from_slice(b"\xc9\xff\xff\xff\x01\x01");
            r[q - 32] = 2;
            r[q - 8..q].copy_from_slice(&1f64.to_le_bytes());
            r[q + 19] = 1;
            r[q] = 75;
            r[..8].copy_from_slice(&41f64.to_le_bytes());
            r[8..16].copy_from_slice(&41f64.to_le_bytes());
            r[24..32].copy_from_slice(&125f64.to_le_bytes());
            assert!(lower(&r, 0, 1, table, stride, 125.).is_none());
            r[34] = 4;
            let layer = lower(&r, 0, 1, table, stride, 125.).unwrap();
            assert_eq!((layer.id, layer.z), (75, 41.));
            assert!(lower(&r[..q + stride], 0, 1, table, stride, 125.).is_none());
        }
    }
    #[test]
    fn split_respects_height_openings_and_outer_offset() {
        let paint = |id| Finish {
            id,
            color: Srgba::WHITE,
        };
        let wall = Wall {
            axis: Line {
                origin: vec2(0., 0.),
                dir: vec2(1., 0.),
                len: 96.,
            },
            depth: 6.,
            inside: paint(15),
            outside: paint(24),
            lower: Some((
                Lower {
                    z: 36.,
                    id: 70,
                    offset: -1.5,
                },
                paint(70),
            )),
        };
        let mut s = Shell::default();
        s.strip(&wall, [0., 24.], [0.; 2], [92.; 2]);
        s.strip(&wall, [24., 72.], [80.; 2], [92.; 2]);
        assert_eq!(s.wall_ids.len(), 36);
        assert_eq!(
            [s.wall_ids[2], s.wall_ids[14], s.wall_ids[26]],
            [70, 24, 24]
        );
        assert_eq!(s.walls.0[6], world(vec2(0., 4.5), 36.));
        assert_eq!(s.walls.0[0], world(vec2(0., -3.), 0.));
    }
}
