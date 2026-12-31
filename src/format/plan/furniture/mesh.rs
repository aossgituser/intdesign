//! Encode geometry in the plan's own keyed type 116 table.
use super::*;
use std::collections::HashMap;

pub(super) struct Mesh {
    pub lines: Vec<footprint::Line>,
    pub size: [f64; 3],
    pub materials: Vec<usize>,
    pub labels: Vec<u8>,
    pub triangles: usize,
}

struct Mapping<'a> {
    positions: &'a [Vec3],
    normals: Option<&'a [Vec3]>,
    uvs: Option<&'a [Vec2]>,
}
impl Mapping<'_> {
    fn corners(&self, face: [u32; 3]) -> [Vec2; 3] {
        if let Some(uvs) = self.uvs {
            return face.map(|i| uvs[i as usize]);
        }
        // Same dominant-normal projection used by desktop::texture::mapped.
        let [a, b, c] = face.map(|i| self.positions[i as usize]);
        let normal = (b - a).cross(c - a);
        face.map(|i| {
            let v = self.positions[i as usize];
            let n = self.normals.map_or(normal, |ns| ns[i as usize]);
            let (x, y, z) = (n.x.abs(), n.y.abs(), n.z.abs());
            if y >= x && y >= z {
                vec2(v.x, v.z)
            } else if x >= z {
                vec2(v.z, -v.y)
            } else {
                vec2(v.x, -v.y)
            }
        })
    }
}

// A neighbour index is local to its part and refers to the edge beginning
// at that corner. Unmatched edges, including seams, keep the -1 sentinel.
fn faces(
    out: &mut Vec<u8>,
    indices: &[u32],
    vertices: usize,
    mapping: Option<Mapping>,
) -> Result<()> {
    ensure!(indices.len().is_multiple_of(3), "Incomplete triangle");
    push32(out, indices.len() / 3)?;
    let mut open = HashMap::new();
    let mut mapped = false;
    for (i, &[a, b, c]) in indices.as_chunks::<3>().0.iter().enumerate() {
        let winding = [a, c, b];
        for index in winding {
            ensure!((index as usize) < vertices, "Invalid furniture vertex");
            out.extend(index.to_le_bytes());
        }
        for (x, y) in [(a, c), (c, b), (b, a)] {
            let key = (x.min(y), x.max(y));
            if let Some((other, at)) = open.remove(&key) {
                ensure!(other != i, "Degenerate furniture edge");
                out[at..at + 4].copy_from_slice(&(i as u32).to_le_bytes());
                push32(out, other)?;
            } else {
                open.insert(key, (i, out.len()));
                out.extend((-1i32).to_le_bytes());
            }
        }
        if let Some(map) = &mapping {
            let uv = map.corners(winding);
            let [a, b, c] = uv;
            mapped |= (b - a).perp_dot(c - a).abs() > 1e-10;
            for p in uv {
                for v in [p.x, p.y] {
                    ensure!(v.is_finite(), "Invalid texture coordinates");
                    out.extend((f64::from(v) * paint::TILE).to_le_bytes());
                }
            }
            out.extend([0; 8]);
        } else {
            out.extend([0; 56]);
        }
    }
    ensure!(
        mapping.is_none() || mapped,
        "Furniture texture has no usable UV triangles"
    );
    Ok(())
}

pub(super) fn encode(
    out: &mut Vec<u8>,
    entry: &Addition,
    paints: &mut paint::Paints,
    key: usize,
    revision: &[u8],
    budget: usize,
) -> Result<Mesh> {
    let model = entry.item.scaled_model()?;
    let count = model.geometries.len();
    ensure!(
        (1..=512).contains(&count) && count == entry.item.parts,
        "Invalid furniture mesh count"
    );
    let mut labels = vec![];
    push32(&mut labels, count)?;
    let mut materials = vec![];
    let mut triangles = 0;
    let mut drawing = footprint::Drawing::default();
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    push32(out, key)?;
    out.push(1);
    let start = out.len();
    out.extend([0xcd, 0xab, 116, 0, 0, 0, 0, 0]);
    out.extend(revision);
    push32(out, count)?;
    let depth = entry.item.dimensions[0] / 0.0254;
    for (slot, g) in model.geometries.into_iter().enumerate() {
        let CpuGeometry::Triangles(m) = g.geometry else {
            anyhow::bail!("Expected a triangle mesh")
        };
        let source = g.material_index.map(|i| &model.materials[i]);
        let (id, mapped) = paints.assign(source, entry.finishes.get(slot).copied())?;
        materials.push(id);
        counted(&mut labels, &format!("Part {}", slot + 1))?;
        let positions = m.positions.into_f32();
        let n = positions.len();
        let indices = m
            .indices
            .into_u32()
            .unwrap_or_else(|| (0..n as u32).collect());
        ensure!(
            n > 0
                && !indices.is_empty()
                && n <= 5_000_000
                && out.len() + 48 * n + 80 * (indices.len() / 3) + 23 <= budget,
            "Furniture exceeds the native plan size limit"
        );
        push32(out, n)?;
        let mut vertices = Vec::with_capacity(n);
        for p in &positions {
            let xyz = [
                -f64::from(p.z) / 0.0254,
                -f64::from(p.x) / 0.0254 - depth * 0.5,
                f64::from(p.y) / 0.0254,
            ];
            for (axis, v) in xyz.into_iter().enumerate() {
                ensure!(v.is_finite(), "Invalid furniture coordinate");
                min[axis] = min[axis].min(v);
                max[axis] = max[axis].max(v);
                out.extend(v.to_le_bytes());
            }
            vertices.push(xyz);
            out.extend([0; 24]);
        }
        let mapping = mapped.then_some(Mapping {
            positions: &positions,
            uvs: m.uvs.as_deref(),
            normals: m.normals.as_deref(),
        });
        ensure!(
            m.uvs.as_ref().is_none_or(|v| v.len() == n)
                && m.normals.as_ref().is_none_or(|v| v.len() == n),
            "Incomplete mesh attributes"
        );
        faces(out, &indices, n, mapping)?;
        drawing.add(&vertices, &indices);
        triangles += indices.len() / 3;
        out.extend([0; 11]); // No explicit edges, class zero and six reserved bytes.
        push32(out, slot)?;
    }
    out.extend(&labels);
    out.push(1);
    out.extend(45f64.to_le_bytes());
    out.extend([0, 0]);
    size_record(&mut out[start..])?;
    let size = std::array::from_fn(|i| max[i] - min[i]);
    ensure!(
        size.iter().all(|s| (0.001..2000.).contains(s)),
        "Invalid furniture dimensions"
    );
    Ok(Mesh {
        lines: drawing.lines(min, max)?,
        size,
        materials,
        labels,
        triangles,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{document::Document, library::Item};

    #[test]
    fn chair_uses_scaled_inches_and_a_new_solid_colour() -> Result<()> {
        let mut doc = Document::default();
        let kind = crate::library::Furniture::Chair;
        let source = Item::furniture(kind);
        let triangles = source.triangles;
        doc.insert_item(source, 1, [0.; 3], 0.0254)?;
        let item = &doc.items[0];
        let entry = Addition {
            finishes: vec![Finish::default(); item.parts],
            item,
            floor: 1,
            name: "Chair",
            frame: Frame::furniture(item.origin, item.dimensions, 0.),
        };
        let mut paints = paint::fixture(Revision::X18, None)?;
        assert!(encode(&mut vec![], &entry, &mut paints, 23, &[26, 16], 32).is_err());
        let mut out = vec![];
        let mesh = encode(&mut out, &entry, &mut paints, 23, &[26, 16], 65536)?;
        assert_eq!(mesh.triangles, triangles);
        assert!(!mesh.lines.is_empty());
        assert_eq!(mesh.materials.len(), item.parts);
        for (dimension, expected) in
            mesh.size
                .into_iter()
                .zip([kind.size()[2], kind.size()[0], kind.size()[1]])
        {
            assert!((dimension - expected).abs() < 1e-5);
        }
        assert_eq!(u(&out, 0), 23);
        assert_eq!(u(&out, 9), out.len() - 9);
        assert_eq!(&out[4..9], &[1, 0xcd, 0xab, 116, 0]);
        Ok(())
    }

    #[test]
    fn swatches_project_unmapped_faces_in_metres() -> Result<()> {
        let points = [vec3(1., 2., 3.), vec3(2., 2., 3.), vec3(1., 2., 5.)];
        let mapping = Mapping {
            positions: &points,
            normals: None,
            uvs: None,
        };
        let mut data = vec![];
        faces(&mut data, &[0, 1, 2], 3, Some(mapping))?;
        for (i, v) in [1., 3., 1., 5., 2., 3.].into_iter().enumerate() {
            assert!((dimension(&data, 28 + i * 8) * 0.0254 - v).abs() < 1e-6);
        }
        Ok(())
    }

    #[test]
    fn edges_are_reciprocal_after_converting_winding() -> Result<()> {
        let mut out = vec![];
        faces(&mut out, &[0, 1, 2, 2, 1, 3], 4, None)?;
        assert_eq!(out.len(), 164);
        assert_eq!([u(&out, 4), u(&out, 8), u(&out, 12)], [0, 2, 1]);
        assert_eq!(
            [u(&out, 16), u(&out, 20), u(&out, 24)],
            [u32::MAX as usize, 1, u32::MAX as usize]
        );
        assert_eq!(u(&out, 104), 0);
        assert!(faces(&mut out, &[0, 1, 4], 4, None).is_err());
        Ok(())
    }
}
