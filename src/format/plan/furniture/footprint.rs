//! Orthographic CAD linework in definition space, before type 114 scaling.
use anyhow::{Result, ensure};
use i_overlay::{
    core::fill_rule::FillRule,
    float::{clip::FloatClip, simplify::SimplifyShape},
    string::clip::ClipRule,
};
use std::collections::BTreeSet;

type Point = [f64; 2];
type Paths = Vec<Vec<Point>>;
pub(super) type Line = [Point; 2];

#[derive(Default)]
pub(super) struct Drawing {
    parts: Vec<Projection>,
}

struct Projection {
    top: f64,
    paths: Paths,
    solid: bool,
}

impl Drawing {
    // Indices and coordinates have already passed the mesh writer's checks.
    pub fn add(&mut self, vertices: &[[f64; 3]], indices: &[u32]) {
        let mut paths = Paths::new();
        for chunk in indices.chunks(3 * 512) {
            let mut triangles = Vec::new();
            for face in chunk.as_chunks::<3>().0 {
                let [a, b, c] = face.map(|i| {
                    let [x, y, _] = vertices[i as usize];
                    [x, y]
                });
                let cross = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
                if cross.abs() > 1e-10 {
                    // Both sides contribute, regardless of the source winding.
                    triangles.push(if cross > 0. {
                        vec![a, b, c]
                    } else {
                        vec![a, c, b]
                    });
                }
            }
            if !triangles.is_empty() {
                paths.extend(union(&triangles));
            }
        }
        let top = vertices
            .iter()
            .map(|p| p[2])
            .fold(f64::NEG_INFINITY, f64::max);
        let solid = !paths.is_empty();
        let paths = if solid {
            union(&paths)
        } else {
            // Even a purely vertical sheet has visible edges when viewed
            // from above. A collapsed triangle spans its two extreme points.
            indices
                .as_chunks::<3>()
                .0
                .iter()
                .map(|face| {
                    let mut points = face.map(|i| {
                        let [x, y, _] = vertices[i as usize];
                        [x, y]
                    });
                    points.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
                    vec![points[0], points[2]]
                })
                .collect()
        };
        self.parts.push(Projection { top, paths, solid });
    }

    pub fn lines(mut self, min: [f64; 3], max: [f64; 3]) -> Result<Vec<Line>> {
        let origin = [(min[0] + max[0]) * 0.5, min[1]];
        self.parts.sort_by(|a, b| b.top.total_cmp(&a.top));
        let mut seen = BTreeSet::new();
        let mut edges = Vec::new();
        let mut covered = Paths::new();
        for Projection {
            mut paths, solid, ..
        } in self.parts
        {
            let mut visible = if solid {
                let mut closed = paths.clone();
                for ring in &mut closed {
                    ring.push(ring[0]);
                }
                closed
            } else {
                std::mem::take(&mut paths)
            };
            if !covered.is_empty() {
                // Clip the linework itself. Subtracting filled areas would
                // redraw portions of the upper piece along shared edges.
                visible = visible.clip_by(
                    &covered,
                    FillRule::NonZero,
                    ClipRule {
                        invert: true,
                        boundary_included: true,
                    },
                );
            }
            for run in visible {
                for &[a, b] in run.array_windows::<2>() {
                    let edge = [a, b].map(|p| [p[0] - origin[0], p[1] - origin[1]]);
                    let mut key = edge.map(|p| p.map(|v| (v * 1e5).round() as i64));
                    key.sort_unstable();
                    if key[0] != key[1] && seen.insert(key) {
                        ensure!(
                            edges.len() < 100_000,
                            "Furniture CAD outline is too complex"
                        );
                        edges.push(edge);
                    }
                }
            }
            if solid {
                covered.extend(paths);
                covered = union(&covered);
            }
        }
        ensure!(!edges.is_empty(), "Empty furniture CAD outline");
        Ok(edges)
    }
}
fn union(paths: &Paths) -> Paths {
    paths
        .simplify_shape(FillRule::NonZero)
        .into_iter()
        .flatten()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f64, y: f64, w: f64, h: f64, z: f64) -> [[f64; 3]; 4] {
        [[x, y, z], [x + w, y, z], [x + w, y + h, z], [x, y + h, z]]
    }

    #[test]
    fn unions_triangles_with_holes_and_disjoint_concave_pieces() -> Result<()> {
        let mut drawing = Drawing::default();
        let vertices = [
            rect(0., -3., 3., 1., 1.),
            rect(0., -1., 3., 1., 1.),
            rect(0., -2., 1., 1., 1.),
            rect(2., -2., 1., 1., 1.),
            rect(4., -3., 1., 3., 1.),
            rect(5., -3., 1., 1., 1.),
        ]
        .concat();
        let indices = (0..6)
            .flat_map(|i| [0, 1, 2, 3, 2, 0].map(|j| 4 * i + j))
            .collect::<Vec<_>>();
        drawing.add(&vertices, &indices);
        let lines = drawing.lines([0., -3., 0.], [6., 0., 1.])?;
        assert_eq!(lines.len(), 4 + 4 + 6);
        assert!(lines.iter().any(|edge| edge.contains(&[2., 1.])));
        assert!(lines.iter().any(|edge| edge.contains(&[-2., 2.])));
        Ok(())
    }

    #[test]
    fn vertical_sheet_keeps_just_its_visible_span() -> Result<()> {
        let mut drawing = Drawing::default();
        drawing.add(&[[0., 2., 0.], [3., 2., 0.], [0., 2., 1.]], &[0, 1, 2]);
        drawing.add(&rect(1., 1., 1., 1., 3.), &[0, 1, 2, 2, 3, 0]);
        let lines = drawing.lines([0., 1., 0.], [3., 2., 3.])?;
        assert_eq!(lines.len(), 6);
        Ok(())
    }

    #[test]
    fn top_hides_legs_but_keeps_visible_trim() -> Result<()> {
        let mut drawing = Drawing::default();
        for part in [
            rect(1., 1., 1., 1., 2.),
            rect(0., 0., 4., 4., 3.),
            rect(0., 3., 4., 1., 4.),
        ] {
            drawing.add(&part, &[0, 1, 2, 2, 3, 0]);
        }
        let lines = drawing.lines([0.; 3], [4.; 3])?;
        assert_eq!(lines.len(), 7);
        assert!(
            lines
                .iter()
                .all(|line| line.iter().all(|p| p[0].abs() == 2.))
        );
        Ok(())
    }
}
