//! The older opening tuple stores a relative head but no absolute datum.
use super::*;

// Framed slab tail. A finish and a structural layer follow the elevation.
fn elevation(d: Data) -> Option<f32> {
    let t = d.get(d.len().checked_sub(344)?..)?;
    let z = f(t, 0);
    (z.abs() < 2000.
        && u(t, 8) == 2
        && u(t, 12) == 0
        && (0.01..8.).contains(&f(t, 16))
        && (0.1..48.).contains(&f(t, 51)))
    .then_some(z)
}

pub(super) fn floor(parts: &[(usize, Data)]) -> Option<f32> {
    let mut levels = parts
        .iter()
        .filter(|p| p.0 == 52)
        .filter_map(|(_, d)| elevation(d));
    let first = levels.next()?;
    levels.all(|z| (z - first).abs() < 0.01).then_some(first)
}

// Legacy contour records have a variable option word between the edge
// signature and line type. Require every ring to join and close, including
// holes, so a truncated outline cannot silently cover an open stairwell.
fn deck(d: Data, floor: usize) -> Option<Deck> {
    let z = elevation(d)?;
    let body = &d[..d.len() - 344];
    let mut points = Vec::new();
    let mut holes = Vec::new();
    let mut end: Option<Vec2> = None;
    let mut start = 0;
    for pos in memmem::find_iter(body, b"\xc9\xff\xff\xff") {
        if body.get(pos + 6..pos + 9) != Some(b"\x20\x20\x00") {
            continue;
        }
        // The contour header shares this prefix but carries a definition
        // reference instead of a line. It occurs only between complete rings.
        let Some(line) = Line::read(body.get(pos + 9..)?) else {
            if end.is_some() {
                return None;
            }
            continue;
        };
        if let Some(last) = end {
            if (line.origin - last).magnitude() > 0.02 {
                return None;
            }
        } else if !points.is_empty() {
            start = points.len();
            holes.push(start);
        }
        points.push(line.origin);
        if points.len() > 4096 {
            return None;
        }
        let next = line.at(line.len, 0.);
        end = if (next - points[start]).magnitude() < 0.02 {
            if points.len() - start < 3 {
                return None;
            }
            None
        } else {
            Some(next)
        };
    }
    if end.is_some() || points.is_empty() {
        return None;
    }
    let flat: Vec<_> = points
        .iter()
        .flat_map(|p| [p.x as f64, p.y as f64])
        .collect();
    let indices = earcutr::earcut(&flat, &holes, 2).ok()?;
    Some(Deck {
        floor,
        height: z,
        triangles: indices
            .as_chunks::<3>()
            .0
            .iter()
            .map(|face| face.map(|i| [points[i].x, points[i].y]))
            .collect(),
    })
}

pub(super) fn walk_surfaces(parts: &[(usize, Data)], level: usize, z: f32, project: &mut Project) {
    let mut shell = Shell::default();
    for &(tag, data) in parts {
        match tag {
            52 => {
                if let Some(slab) = deck(data, level) {
                    // Walking, picking and placement share the same contours
                    // and stair openings, including on split levels.
                    shell.slab.0.extend(
                        slab.triangles
                            .iter()
                            .flatten()
                            .map(|&[x, y]| world(vec2(x, y), slab.height)),
                    );
                    project.decks.push(slab);
                }
            }
            46 => {
                if let Some(flight) = stairs::Flight::legacy(data) {
                    shell.stair(flight, z);
                }
            }
            _ => {}
        }
    }
    for (stairs, points) in [(false, shell.slab.0), (true, shell.stairs.0)] {
        if !points.is_empty() {
            project.walk_surfaces.push(WalkSurface {
                floor: level,
                stairs,
                points,
            });
        }
    }
}

pub(super) fn head(
    profiles: &[(Vec2, Vec2)],
    x: f32,
    height: f32,
    relative: f32,
    datum: Option<f32>,
) -> Option<f32> {
    // Split levels can have a different floor under one opening. Prefer
    // the slab when the whole opening fits its local wall profile.
    let mut bottom = f32::INFINITY;
    let mut top = f32::NEG_INFINITY;
    for &(range, h) in profiles {
        if x < range.x || x > range.y {
            continue;
        }
        let z = h.x + (h.y - h.x) * ((x - range.x) / (range.y - range.x));
        bottom = bottom.min(z);
        top = top.max(z);
    }
    let fits = |head: f32| head - height >= bottom - 0.1 && head <= top + 0.1;
    if let Some(z) = datum
        && fits(z + relative)
    {
        return Some(z + relative);
    }
    profiles
        .iter()
        .filter(|(range, h)| range.x <= x && range.y >= x && (h.x - h.y).abs() < 0.01)
        .map(|(_, h)| h.x + relative)
        .filter(|&head| fits(head))
        .max_by(f32::total_cmp)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn framed_legacy_slab_keeps_the_open_stairwell() {
        let mut d = Vec::new();
        for (x, y, w) in [(0f64, 0f64, 120f64), (30., 30., 60.)] {
            for (n, (a, b, u, v)) in [
                (x, y, 1., 0.),
                (x + w, y, 0., 1.),
                (x + w, y + w, -1., 0.),
                (x, y + w, 0., -1.),
            ]
            .into_iter()
            .enumerate()
            {
                d.extend(b"\xc9\xff\xff\xff");
                d.extend((n as u16 + 1).to_le_bytes());
                d.extend(b"\x20\x20\x00");
                for scalar in [a, b, u, v, w] {
                    d.extend(scalar.to_le_bytes());
                }
            }
        }
        let mut tail = [0; 344];
        tail[8] = 2;
        tail[16..24].copy_from_slice(&0.75f64.to_le_bytes());
        tail[51..59].copy_from_slice(&10f64.to_le_bytes());
        d.extend(tail);
        let slab = deck(&d, 2).unwrap();
        assert_eq!(slab.floor, 2);
        let area: f32 = slab
            .triangles
            .iter()
            .map(|tri| {
                let [a, b, c] = tri.map(|[x, y]| vec2(x, y));
                (b - a).perp_dot(c - a).abs() * 0.5
            })
            .sum();
        assert!((area - (120. * 120. - 60. * 60.)).abs() < 0.001);
        d[41..49].copy_from_slice(&110f64.to_le_bytes());
        assert!(deck(&d, 2).is_none());
    }

    #[test]
    fn relative_heads_follow_local_wall_bounds() {
        let profiles = [94., 108., 206.].map(|z| (vec2(0., 60.), vec2(z, z)));
        assert_eq!(head(&profiles, 20., 42., 92., Some(108.)), Some(200.));
        assert_eq!(head(&profiles, 20., 42., 106., Some(108.)), Some(200.));
        assert_eq!(head(&profiles, 20., 42., 106., None), Some(200.));
        assert_eq!(head(&profiles, 20., 130., 130., None), None);
        assert_eq!(head(&profiles, 70., 42., 92., None), None);
    }
    #[test]
    fn check_both_layers_before_using_a_slab_datum() {
        let mut d = [0; 344];
        d[..8].copy_from_slice(&108f64.to_le_bytes());
        d[8] = 2;
        d[16..24].copy_from_slice(&0.75f64.to_le_bytes());
        assert_eq!(floor(&[(52, &d)]), None);
        d[51..59].copy_from_slice(&10f64.to_le_bytes());
        assert_eq!(floor(&[(52, &d)]), Some(108.));
        assert_eq!(floor(&[(52, &d[1..])]), None);
    }
}
