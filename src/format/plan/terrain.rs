//! Terrain and surface features store a cached triangulation in survey coordinates.
use super::*;

fn mesh(record: Data<'_>, margin: f32) -> Option<(Data<'_>, Data<'_>, Data<'_>)> {
    // The two bounding corners and trailing zero fields precede the vertex count.
    // The contour preceding them has variable length. Check the bounds, both
    // array sizes and indices before accepting a candidate.
    for i in 52..record.len().saturating_sub(8) {
        let count = u(record, i);
        if !(3..=500_000).contains(&count) || record[i - 12..i] != [0; 12] {
            continue;
        }
        let j = i + 4 + count * 24;
        let faces = u(record, j);
        if faces < 1 || faces > count * 2 || j + 4 + faces * 46 > record.len() {
            continue;
        }
        let nw = point(record, i - 52);
        let se = point(record, i - 28);
        if !(nw.x < se.x && nw.y > se.y && nw.magnitude() < 1e6 && se.magnitude() < 1e6) {
            continue;
        }
        let triangles = &record[j + 4..j + 4 + faces * 46];
        if !triangles.as_chunks::<46>().0.iter().all(|t| {
            let [a, b, c] = indices(t);
            a != b && a != c && b != c && a.max(b).max(c) < count
        }) {
            continue;
        }
        let vertices = &record[i + 4..j];
        if vertices.as_chunks::<24>().0.iter().all(|v| {
            let p = point(v, 0);
            p.x >= nw.x - margin
                && p.x <= se.x + margin
                && p.y >= se.y - margin
                && p.y <= nw.y + margin
                && f(v, 16).abs() < 1e6
        }) {
            return Some((vertices, triangles, &record[j + 4 + faces * 46..]));
        }
    }
    None
}

fn indices(t: Data) -> [usize; 3] {
    [u(t, 0), u(t, 4), u(t, 8)]
}

pub(super) const DEFAULT_GROUND: usize = usize::MAX;

// A terrain feature has a custom or automatic description. Skip the
// length-prefixed text and reserved fields to find its surface material.
fn surface(d: Data, ground: bool) -> usize {
    let tag = if ground { 23 } else { 21 };
    memmem::find_iter(d, b"description\0")
        .find_map(|at| {
            let r = &d[at + 12..];
            let p = 4 + u(r, 0);
            let t = r.get(p..)?;
            (t.get(..22) == Some(&[0; 22]) && u(t, 24) == tag).then(|| u(t, 22) & 65535)
        })
        .unwrap_or(INHERIT)
}

pub(super) fn read(
    parts: &[(usize, Data)],
    version: Revision,
) -> (Batch, Vec<usize>, Option<Skirt>) {
    let mut ids = vec![];
    let mut site = Batch::default();
    let Some((_, base)) = parts.iter().find(|(k, _)| *k == 95) else {
        return (site, ids, None);
    };
    let datum = f(base, base.len() - 8);
    if !datum.is_finite() || datum.abs() > 1e6 {
        return (site, ids, None);
    }
    for &(kind, record) in parts {
        // 95 is the ground. The other records are paved areas, paths and landscaping.
        let color = match kind {
            95 => [107, 136, 89],
            205 => [179, 173, 161],
            202 => [167, 162, 151],
            209 => [156, 157, 155],
            _ => continue,
        };
        // Road edge samples can sit just over one inch outside the
        // stored rectangle. Do not relax validation for the ground mesh.
        let Some((vertices, triangles, _)) = mesh(record, if kind == 209 { 2. } else { 1. }) else {
            continue;
        };
        // A driveway can share the ground elevation. Offset the finish
        // by 1/8 inch to avoid depth fighting without cutting holes in the site.
        let bias = if kind == 95 { 0. } else { 0.125 };
        let points: Vec<_> = vertices
            .as_chunks::<24>()
            .0
            .iter()
            .map(|v| world(point(v, 0), f(v, 16) - datum + bias))
            .collect();
        if points.iter().any(|p| p.y.abs() > 500.) {
            continue;
        }
        let id = surface(record, kind == 95);
        let id = if kind == 95 && id == INHERIT {
            DEFAULT_GROUND
        } else {
            id
        };
        ids.resize(ids.len() + triangles.len() / 46, id);
        for t in triangles.as_chunks::<46>().0 {
            let [a, mut b, mut c] = indices(t).map(|i| points[i]);
            if (b - a).cross(c - a).y < 0. {
                std::mem::swap(&mut b, &mut c);
            }
            site.0.extend([a, b, c]);
            site.1
                .extend([Srgba::new_opaque(color[0], color[1], color[2]); 3]);
        }
    }
    let mut adjustment = None;
    if let Some((vertices, triangles, tail)) = mesh(base, 1.) {
        let start = site.0.len();
        if let Some(bounds) = skirt(vertices, triangles, datum, &mut site)
            && version == Revision::X18
            && site.0.len() > start
        {
            let low = bounds.min().y;
            let high = bounds.max().y;
            if let Some(depth) = soil_depth(tail, low / 0.0254 + datum, high / 0.0254 + datum) {
                adjustment = Some(Skirt {
                    vertices: site.0.len() - start,
                    old: low - 3.,
                    bottom: low - depth * 0.0254,
                });
            }
        }
        ids.resize(site.0.len() / 3, INHERIT);
    }
    (site, ids, adjustment)
}

// This X18 settings block also repeats the survey extrema. Check them
// against the actual triangulation before interpreting the depth in inches.
fn soil_depth(tail: Data, low: f32, high: f32) -> Option<f32> {
    let mut matches = memmem::find_iter(tail, &const { i32::MIN.to_le_bytes() }).filter_map(|i| {
        let r = tail.get(i.checked_sub(16)?..)?;
        let depth = f(r, 8);
        (f(r, 0) == 1.
            && u(r, 20) == 0
            && u(r, 24) == 0
            && r.get(63..65)? == [1, 1]
            && (f(r, 65) - low).abs() < 0.05
            && (f(r, 73) - high).abs() < 0.05
            && (1.0..=1200.).contains(&depth))
        .then_some(depth)
    });
    let depth = matches.next()?;
    matches.next().is_none().then_some(depth)
}

pub(super) struct Skirt {
    vertices: usize,
    old: f32,
    bottom: f32,
}

impl Skirt {
    // The outer quads remain together at the end of the unpainted batch.
    // Retain the old bounds through material grouping for saved designs.
    pub fn apply(&self, floor: usize, model: &mut CpuModel, maps: &mut textures::Textures) {
        let name = format!("{floor}/terrain");
        for (part, primitive) in model.geometries.iter_mut().enumerate() {
            if primitive.name == name
                && let CpuGeometry::Triangles(mesh) = &mut primitive.geometry
                && let Positions::F32(points) = &mut mesh.positions
                && points.len() >= self.vertices
            {
                let start = points.len() - self.vertices;
                if !points[start..]
                    .chunks_exact(6)
                    .all(|q| [2, 4, 5].iter().all(|&i| q[i].y == self.old))
                {
                    continue;
                }
                maps.original_bounds
                    .insert(part, AxisAlignedBoundingBox::new_with_positions(points));
                for quad in points[start..].chunks_exact_mut(6) {
                    for i in [2, 4, 5] {
                        quad[i].y = self.bottom;
                    }
                }
                return;
            }
        }
    }
}

// Leave all interior cutouts, light wells and paving alone.
fn skirt(
    vertices: Data,
    triangles: Data,
    datum: f32,
    site: &mut Batch,
) -> Option<AxisAlignedBoundingBox> {
    let positions: Vec<_> = vertices
        .as_chunks::<24>()
        .0
        .iter()
        .map(|v| world(point(v, 0), f(v, 16) - datum))
        .collect();
    if positions.is_empty() || positions.iter().any(|p| p.y.abs() > 500.) {
        return None;
    }
    let mut edges = std::collections::BTreeMap::new();
    for t in triangles.as_chunks::<46>().0 {
        let [a, b, c] = indices(t);
        for (u, v) in [(a, b), (b, c), (c, a)] {
            *edges.entry((u.min(v), u.max(v))).or_insert(0usize) += 1;
        }
    }
    let bounds = AxisAlignedBoundingBox::new_with_positions(&positions);
    let bottom = bounds.min().y - 3.;
    for ((i, j), count) in edges {
        if count != 1 {
            continue;
        }
        let (a, b) = (positions[i], positions[j]);
        if [bounds.min(), bounds.max()].iter().any(|p| {
            [0, 2]
                .iter()
                .any(|&k| (p[k] - a[k]).abs() < 0.002 && (p[k] - b[k]).abs() < 0.002)
        }) {
            site.quad(a, b, vec3(b.x, bottom, b.z), vec3(a.x, bottom, a.z));
            site.1.extend([Srgba::new_opaque(102, 104, 78); 6]);
        }
    }
    Some(bounds)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn depth_needs_one_settings_block_matching_both_survey_heights() {
        let mut d = [0u8; 81];
        d[..8].copy_from_slice(&1f64.to_le_bytes());
        d[8..16].copy_from_slice(&72f64.to_le_bytes());
        d[16..20].copy_from_slice(&i32::MIN.to_le_bytes());
        d[63..65].fill(1);
        d[65..73].copy_from_slice(&(-20f64).to_le_bytes());
        d[73..].copy_from_slice(&4f64.to_le_bytes());
        assert_eq!(soil_depth(&d, -20.01, 4.), Some(72.));
        assert_eq!(soil_depth(&d, -21., 4.), None);
        assert_eq!(soil_depth(&d, -20., 5.), None);
        assert_eq!(soil_depth(&d[..80], -20., 4.), None);
        assert_eq!(soil_depth(&d.repeat(2), -20., 4.), None);
        d[8..16].copy_from_slice(&f64::NAN.to_le_bytes());
        assert_eq!(soil_depth(&d, -20., 4.), None);
    }

    #[test]
    fn road_margin_and_exterior_soil_edges_are_bounded() {
        let mut d = vec![0; 52];
        d[8..16].copy_from_slice(&100f64.to_le_bytes());
        d[24..32].copy_from_slice(&100f64.to_le_bytes());
        d.extend(4u32.to_le_bytes());
        for x in [
            -1.1f64, 0., 0., 100., 0., 0., 100., 100., 0., -1.1, 100., 0.,
        ] {
            d.extend(x.to_le_bytes());
        }
        d.extend(2u32.to_le_bytes());
        for i in [[0u32, 1, 2], [0, 2, 3]] {
            for index in i {
                d.extend(index.to_le_bytes());
            }
            d.extend([0; 34]);
        }
        assert!(mesh(&d, 1.).is_none());
        let (v, t, _) = mesh(&d, 2.).unwrap();
        let mut site = Batch::default();
        skirt(v, t, 0., &mut site).unwrap();
        assert_eq!(site.0.len(), 24);
        assert_eq!(site.1.len(), 24);
        d[56..64].copy_from_slice(&(-3f64).to_le_bytes());
        assert!(mesh(&d, 2.).is_none());
    }
    #[test]
    fn custom_descriptions_keep_explicit_site_materials() {
        for (name, id, ground) in [("path", 729u16, false), ("custom lot", 53, true)] {
            let mut data = b"description\0".to_vec();
            data.extend((name.len() as u32).to_le_bytes());
            data.extend(name.bytes());
            data.extend([0; 22]);
            data.extend(id.to_le_bytes());
            data.extend(if ground { 23u32 } else { 21u32 }.to_le_bytes());
            assert_eq!(surface(&data, ground), id as usize);
            assert_eq!(surface(&data, !ground), INHERIT);
            data.pop();
            assert_eq!(surface(&data, ground), INHERIT);
        }
    }
}
