//! Join the cladding of perpendicular exterior walls. Profile extensions
//! describe the original assembly, which can be thicker than our solid.
use super::*;

#[derive(Clone, Copy)]
struct End {
    owner: ObjectId,
    center: Vec3,
    along: Vec3,
    outside: Vec3,
    radius: f32,
    reach: f32,
    low: f32,
    high: f32,
}

#[derive(Default)]
pub(super) struct Corners {
    starts: Vec<End>,
    ends: Vec<End>,
}

impl Corners {
    pub fn collect(&mut self, wall: &crate::model::Wall, batch: &WallBatches) {
        let [dx, dy] = wall.direction;
        let dir = vec3(dx as f32, 0., -dy as f32);
        let outside = vec3(-dy as f32, 0., -dx as f32);
        for (x, sign, list) in [
            (0., -1., &mut self.starts),
            (wall.length, 1., &mut self.ends),
        ] {
            // Shallow slab recesses can run to a foundation corner.
            // They have no frame to move and remain cut out of the solid.
            if wall.openings.iter().any(|o| {
                let recess =
                    o.kind == OpeningKind::Void && o.sections.iter().all(|s| s[2] - s[1] <= 16.);
                !recess && o.sections.iter().any(|s| (s[0] - x) * sign >= 0.)
            }) {
                continue;
            }
            let center = world(
                vec2(
                    (wall.origin[0] + dx * x) as f32,
                    (wall.origin[1] + dy * x) as f32,
                ),
                0.,
            );
            let along = dir * sign as f32;
            let mut reach = 0.;
            let mut low = f32::INFINITY;
            let mut high = f32::NEG_INFINITY;
            for &p in &batch.body.0 {
                let distance = (p - center).dot(along);
                if distance > reach + 0.0001 {
                    reach = distance;
                    low = p.y;
                    high = p.y;
                } else if (distance - reach).abs() <= 0.0001 {
                    low = low.min(p.y);
                    high = high.max(p.y);
                }
            }
            if reach > 0. && reach <= 12. * 0.0254 + 0.0001 && high > low {
                list.push(End {
                    owner: batch.owner,
                    center,
                    along,
                    outside,
                    radius: wall.depth as f32 * 0.0254 / 2.,
                    reach,
                    low,
                    high,
                });
            }
        }
    }

    pub fn join(self, maps: &mut textures::Textures) {
        // At a convex turn each wall runs towards the other's outside.
        let matches = |a: &End, b: &End| {
            a.owner != b.owner
                && (a.center - b.center).magnitude() < 0.0005
                && a.along.dot(b.along).abs() < 0.001
                && a.along.dot(b.outside) > 0.
                && a.low.max(b.low) < a.high.min(b.high)
                && a.reach + 0.0005 >= b.radius
                && b.reach + 0.0005 >= a.radius
        };
        for a in &self.ends {
            let mut candidates = self.starts.iter().filter(|b| matches(a, b));
            let Some(b) = candidates.next() else { continue };
            if candidates.next().is_some()
                || self.ends.iter().filter(|other| matches(other, b)).count() != 1
            {
                continue;
            }
            let tip = a.center + a.outside * a.radius + b.outside * b.radius;
            for (end, other) in [(a, b), (b, a)] {
                maps.corners.entry(end.owner).or_default().push(Join {
                    end: *end,
                    tip,
                    radius: other.radius,
                });
            }
        }
    }
}

pub(super) struct Join {
    end: End,
    tip: Vec3,
    radius: f32,
}

impl Join {
    pub fn apply(&self, points: &mut [Vec3]) {
        let end = self.end;
        for p in points {
            let v = *p - end.center;
            let distance = v.dot(end.along);
            if distance <= 0. {
                continue;
            }
            // Keep every strip boundary in order, including the extra cut
            // at half depth. Tuck the inside edge halfway into the other
            // solid so no cap is coplanar with the visible cladding.
            let t = (distance / end.reach).min(1.);
            if v.dot(end.outside) > 0. {
                let base = end.center + end.outside * end.radius;
                let q = base + (self.tip - base) * t;
                p.x = q.x;
                p.z = q.z;
            } else {
                *p += end.along * (self.radius * 0.5 * t - distance);
            }
        }
    }
}
