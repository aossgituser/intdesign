//! A single X18 attic lid can span several inherited ceiling elevations.
use super::*;
use i_overlay::{
    core::{fill_rule::FillRule, overlay_rule::OverlayRule},
    float::single::SingleFloatOverlay,
};
use std::collections::BTreeMap;

type Key = [u8; 16];
type Rings = Vec<Vec<[f64; 2]>>;

struct Region {
    keys: Vec<Key>,
    height: f32,
    rings: Rings,
    faces: std::ops::Range<usize>,
}

#[derive(Default)]
pub(super) struct Level {
    offsets: BTreeMap<Key, f32>,
    rooms: BTreeMap<Key, RoomExtent>,
    decks: Vec<Region>,
    lids: Vec<Region>,
}

struct RoomExtent {
    center: Vec2,
    size: Vec2,
    opening: bool,
    ceiling: Option<f32>,
}

impl RoomExtent {
    // A shallow landing centred on the edge of a narrower open stair
    // well can retain the lower ceiling across the step.
    fn landing(&self, opening: &Self) -> bool {
        if self.opening || !opening.opening {
            return false;
        }
        let d = self.center - opening.center;
        (0..2).any(|axis| {
            let cross = 1 - axis;
            (d[axis].abs() - (self.size[axis] + opening.size[axis]) * 0.5).abs() < 0.05
                && d[cross].abs() < 0.05
                && self.size[cross] > opening.size[cross]
                && self.size[axis] < self.size[cross] * 0.5
        })
    }

    fn outline(&self) -> Vec<[f64; 2]> {
        let a = self.center - self.size * 0.5;
        let b = self.center + self.size * 0.5;
        [[a.x, a.y], [b.x, a.y], [b.x, b.y], [a.x, b.y]]
            .map(|p| p.map(f64::from))
            .to_vec()
    }
}

// R is the first room extent. The ceiling has to inherit the storey
// setting. An explicit ceiling elevation must not receive a second offset.
fn inherited(d: Data) -> Option<f32> {
    if *d.get(276)? != 1 || dimension(d, 277) != 0. {
        return None;
    }
    let z = f(d, 268);
    match d[267] {
        1 if z == 0. => Some(0.),
        0 if z.is_finite() && z.abs() <= 120. => Some(z),
        _ => None,
    }
}

impl Region {
    // Bounding rectangles of neighbouring rooms can overlap at a ridge.
    // Test the actual deck outline including any stair openings.
    fn contains(&self, at: Vec2) -> bool {
        let [x, y] = [at.x as f64, at.y as f64];
        let mut inside = false;
        for ring in &self.rings {
            for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                if (a[1] > y) != (b[1] > y) && x < a[0] + (y - a[1]) * (b[0] - a[0]) / (b[1] - a[1])
                {
                    inside = !inside;
                }
            }
        }
        inside
    }
}

impl Level {
    pub fn room(&mut self, room: Data, opening: bool) {
        let Some((_, id)) = rooms::label(room, Revision::X18, true) else {
            return;
        };
        let at = match room.get(id + 17) {
            Some(0) => id + 34,
            Some(1) => id + 50,
            _ => return,
        };
        let Some(d) = room.get(at..) else { return };
        let key = room[8..24].try_into().unwrap();
        if let Some(offset) = inherited(d) {
            self.offsets.insert(key, offset);
        }
        if let Some(b) = rooms::bounds(room, Revision::X18) {
            let h = f(d, 277);
            let ceiling = (d.get(276) == Some(&0) && (36.0..=360.).contains(&h)).then_some(h);
            self.rooms.insert(
                key,
                RoomExtent {
                    center: b.center,
                    size: b.size,
                    opening,
                    ceiling,
                },
            );
        }
    }

    pub fn explicit(&self, at: Vec2) -> Option<f32> {
        let mut hits = self.rooms.values().filter_map(|r| {
            let delta = at - r.center;
            (delta.x.abs() <= r.size.x * 0.5 && delta.y.abs() <= r.size.y * 0.5)
                .then_some(r.ceiling?)
        });
        let h = hits.next()?;
        hits.all(|v| v == h).then_some(h)
    }

    pub fn record(
        &mut self,
        keys: Data,
        height: f32,
        points: &[Vec2],
        holes: &[usize],
        lid: Option<std::ops::Range<usize>>,
    ) {
        if keys.is_empty() {
            return;
        }
        let mut start = 0;
        let rings = holes
            .iter()
            .copied()
            .chain([points.len()])
            .map(|end| {
                let ring = points[start..end]
                    .iter()
                    .map(|p| [p.x as f64, p.y as f64])
                    .collect();
                start = end;
                ring
            })
            .collect();
        let region = Region {
            keys: keys.as_chunks::<16>().0.to_vec(),
            height,
            rings,
            faces: lid.clone().unwrap_or_default(),
        };
        if lid.is_some() {
            self.lids.push(region)
        } else {
            self.decks.push(region)
        }
    }

    fn offset(&self, region: &Region) -> Option<f32> {
        let first = *self.offsets.get(region.keys.first()?)?;
        region
            .keys
            .iter()
            .all(|k| self.offsets.get(k) == Some(&first))
            .then_some(first)
    }

    // Require both a measured deck step and independent room offsets.
    // A single rise is usable at the eave. A ridge mount also needs a
    // raised deck at the actual fixture centre.
    pub fn rise(&self, at: Option<Vec2>) -> Option<f32> {
        let mut base = self.decks.iter().filter(|d| self.offset(d) == Some(0.));
        let z = base.next()?.height;
        if base.any(|d| (d.height - z).abs() > 0.001) {
            return None;
        }
        let mut steps = self.decks.iter().filter_map(|d| {
            let delta = self.offset(d)?;
            (delta != 0.).then_some((d, delta))
        });
        let (deck, rise) = steps.next()?;
        if steps.next().is_some() || rise <= 0. || (deck.height - z - rise).abs() > 0.001 {
            return None;
        }
        if let Some(at) = at {
            let mut hits = self.decks.iter().filter(|d| d.contains(at));
            if self.offset(hits.next()?) != Some(rise) || hits.next().is_some() {
                return None;
            }
        }
        Some(rise)
    }

    fn split(&self, lid: &Region) -> Option<Vec<Vec3>> {
        // Require the stored room delta to agree with the actual deck step
        // and the same lid to reference rooms on both sides of the step.
        let mut linked = self
            .decks
            .iter()
            .filter(|d| d.keys.iter().any(|k| lid.keys.contains(k)));
        let base = linked.clone().find(|d| self.offset(d) == Some(0.))?;
        let mut moved = linked.by_ref().filter_map(|d| {
            let delta = self.offset(d)?;
            (delta != 0. && (d.height - base.height - delta).abs() < 0.001).then_some((d, delta))
        });
        let (deck, delta) = moved.next()?;
        if moved.next().is_some() {
            return None;
        }
        let mut mask = deck.rings.clone();
        for k in &deck.keys {
            let Some(room) = self.rooms.get(k) else {
                continue;
            };
            if lid.keys.iter().any(|other| {
                self.offsets.get(other) == Some(&delta)
                    && self.rooms.get(other).is_some_and(|r| room.landing(r))
            }) {
                let mut cut =
                    mask.overlay(&room.outline(), OverlayRule::Difference, FillRule::EvenOdd);
                if cut.len() != 1 {
                    return None;
                }
                mask = cut.pop()?;
            }
        }
        split_faces(&lid.rings, &mask, lid.height, delta)
    }

    pub fn correct(
        &self,
        below: &Self,
        faces: &mut Vec<Vec3>,
    ) -> Option<(usize, AxisAlignedBoundingBox)> {
        let mut original = None;
        for lid in self.lids.iter().rev() {
            if let Some(replacement) = below.split(lid) {
                original.get_or_insert_with(|| {
                    (
                        faces.len() / 3,
                        AxisAlignedBoundingBox::new_with_positions(faces),
                    )
                });
                faces.splice(lid.faces.clone(), replacement);
            }
        }
        original
    }
}

fn split_faces(lid: &Rings, deck: &Rings, height: f32, delta: f32) -> Option<Vec<Vec3>> {
    let mut result = vec![];
    for (rule, z) in [
        (OverlayRule::Intersect, height + delta),
        (OverlayRule::Difference, height),
    ] {
        let shapes = lid.overlay(deck, rule, FillRule::EvenOdd);
        if shapes.is_empty() {
            return None;
        }
        for shape in shapes {
            let mut xy = vec![];
            let mut holes = vec![];
            for ring in shape {
                if !xy.is_empty() {
                    holes.push(xy.len() / 2);
                }
                xy.extend(ring.into_iter().flatten());
            }
            let indices = earcutr::earcut(&xy, &holes, 2).ok()?;
            if indices.is_empty() || result.len() + indices.len() > 65536 {
                return None;
            }
            for &[a, b, c] in indices.as_chunks::<3>().0 {
                result.extend(
                    [c, b, a].map(|i| world(vec2(xy[2 * i] as f32, xy[2 * i + 1] as f32), z)),
                );
            }
        }
    }
    Some(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_inherited_ceilings_follow_the_floor_offset() {
        let mut d = [0u8; 285];
        d[276] = 1;
        d[268..276].copy_from_slice(&6f64.to_le_bytes());
        assert_eq!(inherited(&d), Some(6.));
        assert_eq!(inherited(&d[..284]), None);
        d[267] = 1;
        assert_eq!(inherited(&d), None);
        d[267] = 0;
        d[276] = 0;
        assert_eq!(inherited(&d), None);
    }

    #[test]
    fn split_requires_linked_deck_step_and_preserves_the_opening() {
        let mut level = Level::default();
        level.offsets.extend([([1; 16], 0.), ([2; 16], 6.)]);
        let rect = |a, b| vec![vec2(a, 0.), vec2(b, 0.), vec2(b, 10.), vec2(a, 10.)];
        level.record(&[1; 16], 110., &rect(0., 10.), &[], None);
        level.record(&[2; 16], 116., &rect(10., 20.), &[], None);
        let lid = Region {
            keys: vec![[1; 16], [2; 16]],
            height: 210.,
            faces: 0..0,
            rings: vec![
                vec![[0., 0.], [20., 0.], [20., 10.], [0., 10.]],
                vec![[12., 2.], [12., 6.], [16., 6.], [16., 2.]],
            ],
        };
        assert_eq!(level.rise(None), Some(6.));
        assert_eq!(level.rise(Some(vec2(15., 5.))), Some(6.));
        assert_eq!(level.rise(Some(vec2(5., 5.))), None);
        level.decks[1].rings.push(lid.rings[1].clone());
        assert_eq!(level.rise(Some(vec2(15., 5.))), None);
        level.decks[1].rings.pop();
        let faces = level.split(&lid).unwrap();
        let mut area = [0.; 2];
        for &[a, b, c] in faces.as_chunks::<3>().0 {
            assert_eq!(a.y, b.y);
            assert_eq!(b.y, c.y);
            let raised = a.y > 211. * 0.0254;
            let normal = (b - a).cross(c - a);
            assert!(normal.y < 0.);
            area[usize::from(raised)] -= normal.y / (2. * 0.0254 * 0.0254);
        }
        assert!((area[0] - 100.).abs() < 0.001 && (area[1] - 84.).abs() < 0.001);
        level.decks[1].height = 115.;
        assert_eq!(level.rise(None), None);
        assert!(level.split(&lid).is_none());
        level.decks[1].height = 116.;
        level.offsets.remove(&[2; 16]);
        assert_eq!(level.rise(None), None);
        assert!(level.split(&lid).is_none());
    }
}
