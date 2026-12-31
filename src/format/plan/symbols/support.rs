//! Horizontal contact surfaces for X18 electrical placements, in plan inches.
use super::*;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Kind {
    Soffit,
    Cabinet,
    Furniture,
}

pub(super) struct Support {
    kind: Kind,
    axis: Line,
    width: f32,
    bottom: f32,
    top: f32,
    datum: f32,
    spans: [std::ops::Range<usize>; 3],
}

impl Support {
    pub(super) fn read(record: Data, furniture: bool) -> Option<Self> {
        let placement = unique_placement(record)?;
        let (axis, width, height, top) = dimensions(placement)?;
        let kind = if furniture {
            Kind::Furniture
        } else if memmem::find(record, b"=soffit_material_").is_some() {
            Kind::Soffit
        } else {
            Kind::Cabinet
        };
        Some(Self {
            kind,
            axis,
            width,
            bottom: top - height,
            datum: f(placement, 68),
            spans: Default::default(),
            top,
        })
    }

    pub(super) fn capture(&mut self, start: [usize; 3], end: [usize; 3]) {
        self.spans = std::array::from_fn(|i| start[i]..end[i]);
    }

    fn abuts(&self, other: &Self) -> bool {
        let d = other.axis.origin - self.axis.origin;
        let along = d.dot(self.axis.dir);
        other.kind == Kind::Soffit
            && self.axis.dir.dot(other.axis.dir) > 0.99999
            && (self.datum - other.datum).abs() <= 0.25
            && ((along - self.axis.len).abs() < 0.1 || (along + other.axis.len).abs() < 0.1)
            && d.perp_dot(self.axis.dir).abs() + other.width * 0.5 <= self.width * 0.5 + 0.1
            && (self.top - other.top).abs() < 2.
    }

    fn covers(&self, p: Vec2) -> bool {
        let delta = p - self.axis.origin;
        (0.0..=self.axis.len).contains(&delta.dot(self.axis.dir))
            && delta.perp_dot(self.axis.dir).abs() <= self.width * 0.5
    }
}

// Resolve one anchor and its direct return only. Never flood-fill a
// chain of touching cabinets or add a second step to the same support.
pub(super) fn align(
    items: &mut [Support],
    datum: f32,
    rise: f32,
    seams: impl Iterator<Item = (Vec2, f32)>,
    floor: usize,
    maps: &mut textures::Textures,
) {
    let mut moved = std::collections::BTreeSet::new();
    for (at, eave) in seams.take(64) {
        let mut anchors = items.iter().enumerate().filter(|(_, s)| {
            s.kind == Kind::Soffit
                && s.datum < datum
                && s.covers(at)
                && (0.0..12.).contains(&(eave - s.top))
        });
        let Some((i, anchor)) = anchors.next() else {
            continue;
        };
        if anchors.next().is_some() {
            continue;
        }
        moved.insert(i);
        moved.extend(
            items
                .iter()
                .enumerate()
                .filter_map(|(j, s)| anchor.abuts(s).then_some(j)),
        );
    }
    for i in moved {
        let s = &mut items[i];
        s.bottom += rise;
        s.top += rise;
        for (name, span) in ["cabinets", "fronts", "hardware"].into_iter().zip(&s.spans) {
            if !span.is_empty() {
                maps.soffit_moves
                    .entry(format!("{floor}/{name}"))
                    .or_default()
                    .push((span.clone(), rise * 0.0254));
            }
        }
    }
}

pub(super) fn contact(items: &[Support], kind: Kind, at: Vec2, datum: f32) -> Option<f32> {
    let mut matches = items
        .iter()
        .filter(|s| s.kind == kind && s.covers(at))
        .filter_map(|s| match kind {
            Kind::Soffit => ((s.bottom - datum).abs() < 48.).then_some(s.bottom),
            Kind::Cabinet => ((30.0..=100.).contains(&(s.bottom - datum))).then_some(s.bottom),
            Kind::Furniture => ((s.bottom - datum).abs() < 1.
                && (4.0..=60.).contains(&(s.top - datum)))
            .then_some(s.top),
        });
    let z = matches.next()?;
    matches.all(|h| (h - z).abs() < 0.001).then_some(z)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exterior_step_moves_only_one_anchor_and_its_direct_return_once() {
        let item = |y, width| Support {
            kind: Kind::Soffit,
            axis: Line {
                origin: vec2(0., y),
                dir: Vec2::unit_y(),
                len: 20.,
            },
            width,
            top: 90.,
            bottom: 88.,
            datum: -8.,
            spans: Default::default(),
        };
        let mut items = [
            item(0., 40.),
            item(-20.05, 20.),
            item(-40.05, 20.),
            item(20., 40.),
        ];
        items[3].kind = Kind::Cabinet;
        items[0].capture([0; 3], [6, 0, 0]);
        items[1].capture([6, 0, 0], [9, 0, 0]);
        let mut maps = textures::Textures::default();
        let seam = (vec2(0., 2.), 93.);
        align(&mut items, 0., 4., [seam, seam].into_iter(), 1, &mut maps);
        assert_eq!(items.each_ref().map(|s| s.bottom), [92., 92., 88., 88.]);
        assert_eq!(
            maps.soffit_moves["1/cabinets"],
            [(0..6, 4. * 0.0254), (6..9, 4. * 0.0254)]
        );
        let mut overlap = [item(0., 40.), item(1., 20.)];
        align(&mut overlap, 0., 4., [seam].into_iter(), 1, &mut maps);
        assert_eq!(overlap.each_ref().map(|s| s.bottom), [88., 88.]);
    }

    #[test]
    fn contact_uses_rotated_footprint_and_the_correct_side() {
        let item = |kind, bottom, top| Support {
            kind,
            axis: Line {
                origin: vec2(40., 20.),
                dir: -Vec2::unit_y(),
                len: 12.,
            },
            width: 60.,
            bottom,
            datum: 0.,
            spans: Default::default(),
            top,
        };
        let mut items = vec![
            item(Kind::Cabinet, 64., 96.),
            item(Kind::Soffit, 96., 102.),
            item(Kind::Furniture, 0., 30.),
        ];
        let at = vec2(61., 15.);
        assert_eq!(contact(&items, Kind::Cabinet, at, 0.), Some(64.));
        assert_eq!(contact(&items, Kind::Soffit, at, 102.), Some(96.));
        assert_eq!(contact(&items, Kind::Furniture, at, 0.), Some(30.));
        assert_eq!(contact(&items, Kind::Soffit, vec2(40., 21.), 102.), None);
        assert_eq!(contact(&items, Kind::Furniture, at, 6.), None);
        items.push(item(Kind::Cabinet, 74., 96.));
        assert_eq!(contact(&items, Kind::Cabinet, at, 0.), None);
    }
}
