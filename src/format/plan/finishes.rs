//! X18 placed-room assemblies. Keep structural slab elevations during
//! reconstruction, then move visible faces and placement surfaces together.
use super::*;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Depths {
    floor: f32,
    ceiling: f32,
}

// Room layers have a 400-byte pitch, unlike the 401-byte slab variant.
// A zero-depth final paint layer contributes no additional thickness.
fn assembly(d: Data) -> Option<(f32, Data)> {
    surface_layer(d)?;
    let count = u(d, 0);
    let end = 1 + count * 400;
    let rest = d.get(end..)?;
    let mut sum = 0.;
    for i in 0..count {
        let layer = &d[400 * i..];
        let h = f(layer, 24);
        if u(layer, 20) != i || layer[51] != 1 || !(0.0..=12.).contains(&h) {
            return None;
        }
        sum += h;
    }
    (sum <= 12.).then_some((sum, rest))
}

fn paired(room: Data) -> Option<(Depths, usize, Option<usize>)> {
    let mut matches = memmem::find_iter(room, &const { 2u32.to_le_bytes() }).filter_map(|i| {
        let (floor, tail) = assembly(&room[i + 4..])?;
        if tail.get(..4)? != [1, 0, 0, 0] {
            return None;
        }
        let (ceiling, _) = assembly(&tail[4..])?;
        let lid = &tail[4..];
        let paint = room.len() - lid.len() + 400 * (u(lid, 0) - 1);
        Some((
            Depths { floor, ceiling },
            i + 36,
            (f(room, paint + 24) == 0.).then_some(paint + 32),
        ))
    });
    let depths = matches.next()?;
    matches.next().is_none().then_some(depths)
}

fn pair(room: Data) -> Option<Depths> {
    Some(paired(room)?.0)
}

// The exposed floor is first. Only a zero-depth final ceiling layer
// represents paint. Never replace the backing or structural assembly.
pub(super) fn exposed(room: Data) -> Option<[Option<usize>; 2]> {
    let (_, floor, lid) = paired(room)?;
    Some([Some(floor), lid])
}

#[derive(Default)]
pub(super) struct Level {
    pub split: split::Level,
    rooms: BTreeMap<[u8; 16], Depths>,
    decks: Vec<(f32, Option<f32>)>,
}

fn unanimous(mut values: impl Iterator<Item = Option<f32>>) -> Option<f32> {
    let first = values.next()??;
    values.all(|h| h == Some(first)).then_some(first)
}

impl Level {
    pub fn read(
        parts: &[(usize, Data)],
        version: Revision,
        openings: &std::collections::HashSet<Data>,
    ) -> Self {
        let mut out = Self::default();
        if version == Revision::X18 {
            for &(_, room) in parts.iter().filter(|(k, _)| *k == 23) {
                out.split
                    .room(room, room.get(8..24).is_some_and(|k| openings.contains(k)));
                // Narrow infill can share a slab even when too small to label.
                if rooms::label(room, version, true).is_some()
                    && let Some(d) = pair(room)
                {
                    out.rooms.insert(room[8..24].try_into().unwrap(), d);
                }
            }
        }
        out
    }

    pub fn deck(&mut self, height: f32, keys: Data) {
        let depth = unanimous(
            keys.as_chunks::<16>()
                .0
                .iter()
                .map(|k| self.rooms.get(k).map(|v| v.floor)),
        );
        self.decks.push((height, depth));
    }

    pub fn ceiling(&self) -> Option<f32> {
        unanimous(self.rooms.values().map(|r| Some(r.ceiling)))
    }

    fn floor(&self, z: f32) -> Option<f32> {
        unanimous(
            self.decks
                .iter()
                .filter(|(h, _)| (*h - z).abs() < 0.001)
                .map(|(_, d)| *d),
        )
    }
}

// Move horizontal display faces only after batching and UV generation. Never
// raise the vertical rim or alter the footprint of a navigation triangle.
pub(super) fn apply(project: &mut Project, levels: &BTreeMap<usize, Level>, end: usize) {
    for deck in &mut project.decks {
        if let Some(h) = levels.get(&deck.floor).and_then(|l| l.floor(deck.height)) {
            deck.height += h;
        }
    }
    for (index, primitive) in project.model.geometries.iter_mut().take(end).enumerate() {
        let Some((floor, kind)) = primitive.name.split_once('/') else {
            continue;
        };
        if !matches!(kind, "floor" | "ceiling") {
            continue;
        }
        let Some(level) = floor.parse::<usize>().ok().and_then(|f| levels.get(&f)) else {
            continue;
        };
        if level.rooms.is_empty() {
            continue;
        }
        let CpuGeometry::Triangles(mesh) = &mut primitive.geometry else {
            continue;
        };
        let Positions::F32(points) = &mut mesh.positions else {
            continue;
        };
        let ceiling = level.ceiling();
        let original = AxisAlignedBoundingBox::new_with_positions(points);
        let mut changed = false;
        for face in points.as_chunks_mut::<3>().0 {
            let y = face[0].y;
            if face[1].y != y || face[2].y != y {
                continue;
            }
            let offset = if kind == "ceiling" {
                ceiling.map(|v| -v)
            } else {
                level.floor(y / 0.0254)
            };
            if let Some(h) = offset {
                for p in face {
                    p.y += h * 0.0254;
                }
                changed = true;
            }
        }
        if changed {
            project
                .interior
                .original_bounds
                .entry(index)
                .or_insert(original);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layers(tag: u32, heights: &[f64]) -> Vec<u8> {
        let mut data = vec![0; 5 + heights.len() * 400];
        data[..4].copy_from_slice(&tag.to_le_bytes());
        data[4..8].copy_from_slice(&(heights.len() as u32).to_le_bytes());
        for (i, h) in heights.iter().enumerate() {
            let layer = &mut data[4 + i * 400..];
            layer[20..24].copy_from_slice(&(i as u32).to_le_bytes());
            layer[24..32].copy_from_slice(&h.to_le_bytes());
            layer[51] = 1;
        }
        data
    }

    #[test]
    fn paired_room_layers_have_a_different_pitch_from_slabs() {
        let floor = layers(2, &[0.75, 0.125]);
        let ceiling = layers(1, &[0.625, 0.]);
        let room = [floor.clone(), ceiling.clone()].concat();
        assert_eq!(
            pair(&room),
            Some(Depths {
                floor: 0.875,
                ceiling: 0.625
            })
        );
        assert_eq!(
            pair(&[layers(2, &[0.5]), ceiling].concat()).unwrap().floor,
            0.5
        );
        assert_eq!(exposed(&room), Some([Some(36), Some(1241)]));
        assert_eq!(
            exposed(&[floor.clone(), layers(1, &[0.625])].concat()),
            Some([Some(36), None])
        );
        assert_eq!(exposed(&room.repeat(2)), None);
        assert_eq!(pair(&floor), None);
        assert_eq!(pair(&room[..room.len() - 1]), None);
        assert_eq!(pair(&room.repeat(2)), None);
        for at in [4 + 420, 4 + 451, floor.len()] {
            let mut bad = room.clone();
            bad[at] = 0;
            assert_eq!(pair(&bad), None);
        }
        assert_eq!(pair(&[floor, layers(1, &[0.5, f64::NAN])].concat()), None);
    }

    #[test]
    fn visible_finish_and_placement_match_without_changing_saved_bounds() {
        let mut level = Level::default();
        level.rooms.insert(
            [1; 16],
            Depths {
                floor: 0.875,
                ceiling: 0.625,
            },
        );
        level.deck(0., &[1; 16]);
        let mut model = CpuModel {
            name: String::new(),
            geometries: vec![],
            materials: vec![],
        };
        let tri = |y| [vec3(0., y, 0.), vec3(0., y, 1.), vec3(1., y, 0.)];
        let mut floor = Batch::default();
        floor.0.extend(tri(0.));
        floor
            .0
            .extend([Vec3::zero(), Vec3::unit_x(), -Vec3::unit_y()]);
        floor.finish(&mut model, 1, "floor", [255; 4]);
        let mut ceiling = Batch::default();
        ceiling.0.extend(tri(3.));
        ceiling.finish(&mut model, 1, "ceiling", [255; 4]);
        let mut project = Project::from(model);
        project.decks.push(Deck {
            floor: 1,
            height: 0.,
            triangles: vec![],
        });
        apply(&mut project, &BTreeMap::from([(1, level)]), 2);
        let points = |i: usize| {
            let CpuGeometry::Triangles(mesh) = &project.model.geometries[i].geometry else {
                panic!()
            };
            mesh.positions.to_f32()
        };
        assert_eq!(points(0)[..3], tri(0.875 * 0.0254));
        assert_eq!(points(0)[3].y, 0.);
        assert_eq!(points(1), tri(3. - 0.625 * 0.0254));
        assert_eq!(project.decks[0].height, 0.875);
        assert_eq!(project.interior.original_bounds[&0].max().y, 0.);
        assert_eq!(project.interior.original_bounds[&1].min().y, 3.);
    }

    #[test]
    fn missing_or_mixed_room_links_leave_the_structure_alone() {
        let mut level = Level::default();
        level.rooms.insert(
            [1; 16],
            Depths {
                floor: 0.875,
                ceiling: 0.625,
            },
        );
        level.rooms.insert(
            [2; 16],
            Depths {
                floor: 0.5,
                ceiling: 1.,
            },
        );
        level.deck(0., &[[1; 16], [2; 16]].concat());
        level.deck(10., &[1; 16]);
        level.deck(10., &[3; 16]);
        assert_eq!(level.floor(0.), None);
        assert_eq!(level.floor(10.), None);
        assert_eq!(level.ceiling(), None);
    }
}
