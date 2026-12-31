//! Roof planes use a baseline and an ordered list of edges. A plane can
//! contain multiple closed rings, including cutouts for dormers and voids.
mod skylight;
use super::*;
pub(super) use skylight::Wells;

struct Edge {
    line: Line,
    exposed: bool,
}

#[derive(Clone, Copy)]
struct Plane {
    base: Line,
    height: f32,
    pitch: f32,
}

impl Plane {
    fn read(line: Line, record: Data, version: Revision) -> Option<Self> {
        let (z, slope) = match version {
            Revision::Legacy => (47, 55),
            Revision::X17 => (55, 75),
            Revision::X18 => (55, 76),
        };
        let (height, pitch) = (f(record, z), f(record, slope));
        (height.abs() < 3000. && pitch.abs() < 1.56).then_some(Self {
            base: line,
            height,
            pitch,
        })
    }

    fn project(&self, p: Vec2) -> Vec3 {
        let normal = vec2(self.base.dir.y, -self.base.dir.x);
        world(
            p,
            self.height + (p - self.base.origin).dot(normal) * self.pitch.tan(),
        )
    }

    fn depth(&self, tail: Data, version: Revision) -> f32 {
        // A parallel lower baseline records the underside of many pitched
        // assemblies. Do not take a height from an unrelated roof or ceiling.
        if version != Revision::Legacy {
            for r in lines(tail, version).take(128) {
                if !baseline(r, version) {
                    continue;
                }
                let Some(lower) = Line::read(r).and_then(|l| Plane::read(l, r, version)) else {
                    continue;
                };
                let delta = self.height - lower.height;
                if (lower.base.origin - self.base.origin).magnitude() < 0.05
                    && (lower.base.dir - self.base.dir).magnitude() < 0.001
                    && (lower.pitch - self.pitch).abs() < 0.0001
                    && (2.0..=18.0).contains(&delta)
                {
                    return delta * 0.0254;
                }
            }
        }
        0.14
    }
}

fn lines(d: Data, version: Revision) -> impl Iterator<Item = Data> {
    // The four-byte identifier before the edge flags varies by style.
    let legacy = version == Revision::Legacy;
    let marker: &[u8] = if legacy {
        b"\xff\xff\xff\x01\0\x20\x20\0"
    } else {
        b"\x20"
    };
    // Skip complete nested skylight outlines, including their baseline-like
    // edge flags. A genuine plane baseline follows the first descriptor.
    let mut shapes = memmem::find_iter(d, b"\xcd\xab\x86\x01")
        .filter_map(|i| {
            let size = u(d, i + 4) + 4;
            (size >= 12 && size <= d.len() - i && d.get(i + 9..i + 11) == Some(b"\xcd\xab"))
                .then_some(i..i + size)
        })
        .peekable();
    memmem::find_iter(d, marker).filter_map(move |i| {
        while shapes.peek().is_some_and(|r| r.end <= i) {
            shapes.next();
        }
        if shapes.peek().is_some_and(|r| r.contains(&i)) {
            return None;
        }
        if !legacy && !matches!(d.get(i.checked_sub(3)?..i)?, [255, 255, 0 | 4]) {
            return None;
        }
        d.get(i + marker.len()..)
    })
}

fn baseline(r: Data, version: Revision) -> bool {
    if version == Revision::Legacy {
        (12.0..3000.).contains(&f(r, 47).abs()) && f(r, 55).abs() < 1.56
    } else {
        r.get(40..46) == Some(&[0, 0, 0, 0, 48, 0])
    }
}

fn triangulate(edges: &[Edge]) -> Option<(Vec<usize>, Vec<usize>)> {
    if edges.len() < 3 {
        return None;
    }
    let mut holes = vec![];
    let mut start = 0;
    let mut flat = vec![];
    for (i, e) in edges.iter().enumerate() {
        let p = e.line.origin;
        flat.extend([p.x as f64, p.y as f64]);
        if i + 1 < edges.len()
            && i >= start + 2
            && (e.line.at(e.line.len, 0.) - edges[start].line.origin).magnitude() < 0.02
        {
            start = i + 1;
            holes.push(start);
        }
    }
    if edges.len() - start < 3 {
        return None;
    }
    let triangles = earcutr::earcut(&flat, &holes, 2).ok()?;
    (!triangles.is_empty()).then_some((triangles, holes))
}

// Keep adjacent slopes from different levels in the same search. Only
// compare oppositely oriented outer edges with a positive common span.
#[derive(Clone, Copy)]
struct Side {
    plane: Plane,
    edge: Line,
    finish: usize,
}

// The X18 three-layer variant stores normal thicknesses. Only the
// framing is below the sheathing baseline used here.
fn framing(d: Data) -> Option<f32> {
    const STRIDE: usize = 457;
    if u(d, 0) != 3 || d.len() < 3 * STRIDE {
        return None;
    }
    for i in [1, 2] {
        let layer = &d[i * STRIDE..];
        let range = if i == 1 { 0.01..=4. } else { 2.0..=24. };
        if u(layer, 20) != i || layer[51] != 1 || !range.contains(&f(layer, 24)) {
            return None;
        }
    }
    Some(f(d, 2 * STRIDE + 24))
}

#[derive(Default)]
pub(super) struct Mounts {
    exposed: Vec<Side>,
    // Original soffit triangle range and vertical distance back to
    // the bottom of the framing, before room rise and finish.
    framing: Vec<(std::ops::Range<usize>, f32)>,
}

impl Mounts {
    pub fn correction(&self, triangle: usize) -> Option<f32> {
        self.framing
            .iter()
            .find(|(range, _)| range.contains(&triangle))
            .map(|v| v.1)
    }

    pub fn seams(&self, rise: f32) -> impl Iterator<Item = (Vec2, f32)> + '_ {
        self.exposed.iter().flat_map(move |low| {
            self.exposed
                .iter()
                .filter_map(move |high| low.step(high, rise))
        })
    }
}

impl Side {
    // A full, reversed hip edge offset by exactly one storey step at
    // both ends can locate an exterior soffit still on the lower datum.
    fn step(&self, high: &Side, rise: f32) -> Option<(Vec2, f32)> {
        let (a, b) = (self.edge, high.edge);
        if self.finish != high.finish
            || self.finish == INHERIT
            || a.len < 3.
            || (self.plane.pitch - high.plane.pitch).abs() > 0.0001
            || self.plane.base.dir.dot(high.plane.base.dir).abs() > 0.001
            || (a.origin - b.at(b.len, 0.)).magnitude() > 0.02
            || (b.origin - a.at(a.len, 0.)).magnitude() > 0.02
        {
            return None;
        }
        let height = |p| {
            let z = self.plane.project(p).y;
            (((high.plane.project(p).y - z) / 0.0254 - rise).abs() < 0.01).then_some(z / 0.0254)
        };
        let (za, zb) = (height(a.origin)?, height(b.origin)?);
        Some(if za > zb {
            (a.origin, zb)
        } else {
            (b.origin, za)
        })
    }
}

#[derive(Default)]
pub(super) struct Junctions(Vec<Side>);

impl Junctions {
    fn add(&mut self, shell: &mut Shell, plane: Plane, edges: &[Edge], finish: usize) {
        // Bound work for malformed plans with thousands of superimposed
        // surfaces. Keep ordinary roof geometry even if the detail budget runs out.
        if self.0.len() + edges.len() > 4096 {
            return;
        }
        let start = self.0.len();
        for edge in edges.iter().filter(|e| !e.exposed) {
            let side = Side {
                plane,
                edge: edge.line,
                finish,
            };
            for joint in self.0[..start]
                .iter()
                .filter_map(|other| side.meet(other))
                .take(32)
            {
                for (quad, material) in joint {
                    let [a, b, c, d] = quad;
                    shell.roofs.quad(a, b, c, d);
                    shell.roof_ids.extend([material; 2]);
                }
            }
            self.0.push(side);
        }
    }
}

impl Side {
    fn meet(&self, other: &Side) -> Option<[([Vec3; 4], usize); 2]> {
        let a = self.edge;
        let b = other.edge;
        if a.dir.dot(b.dir) > -0.99995 {
            return None;
        }
        let along = |p: Vec2| (p - a.origin).dot(a.dir);
        let lo = along(b.at(b.len, 0.)).max(0.);
        let hi = along(b.origin).min(a.len);
        if hi - lo < 3. {
            return None;
        }
        let at = |t: f32| {
            let p = a.at(t, 0.);
            let distance = (p - b.origin).dot(b.dir);
            let q = b.at(distance, 0.);
            let l = self.plane.project(p);
            let r = other.plane.project(q);
            if (p - q).magnitude() > 1. || (l.y - r.y).abs() > 2. * 0.0254 {
                return None;
            }
            Some((p, q, l.y.max(r.y)))
        };
        let ends = [at(lo)?, at(hi)?];
        // Clockwise outlines put the solid on the right of each edge.
        // Inward gradients distinguish hips/ridges from valleys. Equal
        // gradients across the joint are coplanar and need no cap.
        let inward = |side: &Side| {
            let e = side.edge;
            let n = side.plane.base.dir;
            n.dot(e.dir) * side.plane.pitch.tan()
        };
        let change = inward(self) + inward(other);
        if change.abs() < 0.02 {
            return None;
        }
        let ridge = change < 0.;
        let width = (if ridge { 3.5f32 } else { 2.25 }).min((hi - lo) * 0.45);
        let cap = ends.map(|(p, q, height)| {
            let mut v = world((p + q) * 0.5, 0.);
            v.y = height + if ridge { 0.014 } else { 0.004 };
            v
        });
        let wing = |side: &Side, p: Vec2| {
            let e = side.edge;
            side.plane.project(p + vec2(e.dir.y, -e.dir.x) * width) + Vec3::unit_y() * 0.002
        };
        let left = ends.map(|(p, _, _)| wing(self, p));
        let right = ends.map(|(_, q, _)| wing(other, q));
        let finish = |s: &Side| if ridge { s.finish } else { INHERIT };
        Some([
            ([left[0], left[1], cap[1], cap[0]], finish(self)),
            ([cap[0], cap[1], right[1], right[0]], finish(other)),
        ])
    }
}

impl Shell {
    fn roof_faces(&mut self, points: &[Vec3], triangles: &[usize], drop: Vec3, covering: usize) {
        for &[a, b, c] in triangles.as_chunks::<3>().0 {
            self.roofs.0.extend([points[a], points[b], points[c]]);
            self.roof_ids.push(covering);
            // Mirror the triangulation at the bottom of the fascia. Keeping
            // this separate prevents the shingle texture reaching the room.
            self.soffits.0.extend([c, b, a].map(|i| points[i] - drop));
        }
    }

    pub(super) fn roof(
        &mut self,
        d: Data,
        version: Revision,
        junctions: &mut Junctions,
    ) -> Option<()> {
        let legacy = version == Revision::Legacy;
        let mut edges = vec![];
        for r in lines(d, version) {
            let Some(line) = Line::read(r) else {
                continue;
            };
            if !baseline(r, version) {
                if legacy || r.get(40..42) == Some(&[1, 6]) {
                    edges.push(Edge {
                        line,
                        exposed: !legacy && u(r, 45) as i32 == -20,
                    });
                    if edges.len() > 4096 {
                        return None;
                    }
                }
                continue;
            }
            // Later outlines belong to individual soffits and framing.
            let plane = Plane::read(line, r, version)?;
            let (triangles, holes) = triangulate(&edges)?;
            let drop = Vec3::unit_y() * plane.depth(r, version);
            let points: Vec<_> = edges.iter().map(|e| plane.project(e.line.origin)).collect();
            let (covering, layers) =
                if legacy { None } else { roof_covering(r) }.unwrap_or((INHERIT, &[]));
            let start = self.soffits.0.len();
            self.roof_faces(&points, &triangles, drop, covering);
            // An unpitched attic baseline without a separate lower plane
            // can provide the substrate height instead of the fascia estimate.
            if version == Revision::X18 && plane.pitch == 0. && drop.y == 0.14 && holes.is_empty() {
                self.flat_undersides
                    .push((start..self.soffits.0.len(), plane.height));
            }
            if !legacy {
                let outer = holes.first().copied().unwrap_or(edges.len());
                junctions.add(self, plane, &edges[..outer], covering);
                if version == Revision::X18
                    && plane.pitch > 0.
                    && covering != INHERIT
                    && let Some(depth) = framing(layers)
                {
                    self.mounts.framing.push((
                        start / 3..self.soffits.0.len() / 3,
                        drop.y / 0.0254 - depth / plane.pitch.cos(),
                    ));
                    if self.mounts.exposed.len() + outer <= 2048 {
                        self.mounts.exposed.extend(
                            edges[..outer].iter().filter(|e| e.exposed).map(|e| Side {
                                plane,
                                edge: e.line,
                                finish: covering,
                            }),
                        );
                    }
                }
            }
            let mut lights = if legacy || holes.is_empty() {
                vec![]
            } else {
                skylight::Light::collect(d)
            };
            let mut start = 0;
            for end in holes.into_iter().chain([edges.len()]) {
                if start > 0 {
                    let ring = &points[start..end];
                    let light = skylight::glaze(self, ring, &mut lights);
                    self.wells.add(ring, drop, light);
                    start = end;
                    continue;
                }
                for i in start..end {
                    let a = points[i];
                    let b = points[if i + 1 < end { i + 1 } else { start }];
                    self.roofs.quad(a, b, b - drop, a - drop);
                    if edges[i].exposed {
                        // Narrow projecting lip and soffit return along free
                        // eaves and rakes only. Dimensions are estimates.
                        let dir = edges[i].line.dir;
                        let out = vec3(-dir.y, 0., -dir.x);
                        let lip = out * 0.02;
                        let rim = Vec3::unit_y() * 0.026;
                        self.roofs.quad(a, b, b + lip, a + lip);
                        self.roofs
                            .quad(a + lip, b + lip, b + lip - rim, a + lip - rim);
                        let back = out * 0.16;
                        self.roofs
                            .quad(a - drop, b - drop, b - drop - back, a - drop - back);
                    }
                }
                start = end;
            }
            self.roof_ids.resize(self.roofs.0.len() / 3, INHERIT);
            return Some(());
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn slope(dir: f32, x: f32, y: f32, z: f32, pitch: f32) -> Side {
        let edge = Line {
            origin: vec2(x, y),
            dir: vec2(dir, 0.),
            len: 100.,
        };
        Side {
            plane: Plane {
                base: edge,
                height: z,
                pitch,
            },
            edge,
            finish: 123,
        }
    }
    #[test]
    fn framing_requires_three_complete_ordered_layers() {
        let mut d = [0u8; 3 * 457];
        d[0] = 3;
        for (i, h) in [0.25_f64, 0.5, 8.25].into_iter().enumerate() {
            let r = &mut d[i * 457..];
            r[20] = i as u8;
            r[24..32].copy_from_slice(&h.to_le_bytes());
            r[51] = 1;
        }
        let (_, list) = roof_covering(&d).unwrap();
        assert_eq!(framing(list), Some(8.25));
        assert_eq!(framing(&list[..list.len() - 1]), None);
        d[457 + 20] = 2;
        assert_eq!(framing(&d), None);
        d[457 + 20] = 1;
        d[914 + 51] = 0;
        assert_eq!(framing(&d), None);
    }

    #[test]
    fn exposed_hip_requires_the_same_step_at_both_ends() {
        let mut low = slope(1., 0., 0., 100., std::f32::consts::FRAC_PI_4);
        low.edge.dir = vec2(1., 1.).normalize();
        low.edge.len = 10. * 2f32.sqrt();
        let mut high = low;
        high.edge.origin = vec2(10., 10.);
        high.edge.dir = -low.edge.dir;
        high.plane.height += 4.;
        high.plane.base.dir = -Vec2::unit_y();
        let (anchor, eave) = low.step(&high, 4.).unwrap();
        assert_eq!(anchor, Vec2::zero());
        assert!((eave - 90.).abs() < 0.001);
        assert!(low.step(&high, 5.).is_none());
        high.plane.base.dir = Vec2::unit_y();
        assert!(low.step(&high, 4.).is_none());
        high.plane.base.dir = -Vec2::unit_y();
        high.edge.len -= 1.;
        assert!(low.step(&high, 4.).is_none());
        high.edge.len = low.edge.len;
        high.finish += 1;
        assert!(low.step(&high, 4.).is_none());
    }

    #[test]
    fn partial_ridge_is_clipped_and_follows_both_slopes() {
        let a = slope(1., 0., 0., 90., -0.5);
        let b = slope(-1., 140., 0.4, 90.5, -0.25);
        let [(l, id), (r, _)] = a.meet(&b).unwrap();
        assert_eq!(id, 123);
        assert_eq!([l[3], l[2]], [r[0], r[1]]);
        assert!(l[0].y < l[3].y && r[3].y < r[0].y);
        assert!((l[0].x - 40. * 0.0254).abs() < 1e-5 && (l[1].x - 100. * 0.0254).abs() < 1e-5);
        assert!(a.meet(&slope(-1., 140., 0., 110., -0.25)).is_none());
        assert!(a.meet(&slope(-1., 140., 3., 90., -0.25)).is_none());
        assert!(a.meet(&slope(-1., 140., 0., 90., 0.5)).is_none());
        assert!(a.meet(&a).is_none());
    }
    #[test]
    fn valley_is_recessed_and_uses_flashing() {
        let a = slope(1., 0., 0., 90., 0.5);
        let b = slope(-1., 100., 0., 90., 0.5);
        let [(l, id), (r, _)] = a.meet(&b).unwrap();
        assert_eq!(id, INHERIT);
        assert!(l[0].y > l[3].y && r[3].y > r[0].y);
    }
    #[test]
    fn cutout_keeps_the_inner_ring_open() {
        let mut edges = vec![];
        for ring in [
            [(0., 0.), (0., 10.), (10., 10.), (10., 0.)],
            [(2., 2.), (6., 2.), (6., 6.), (2., 6.)],
        ] {
            for i in 0..4 {
                let origin = Vec2::from(ring[i]);
                let delta: Vec2 = Vec2::from(ring[(i + 1) % 4]) - origin;
                edges.push(Edge {
                    line: Line {
                        origin,
                        dir: delta.normalize(),
                        len: delta.magnitude(),
                    },
                    exposed: false,
                });
            }
        }
        let (tris, holes) = triangulate(&edges).unwrap();
        assert_eq!(holes, [4]);
        let mut shell = Shell::default();
        let points: Vec<_> = edges
            .iter()
            .map(|e| world(e.line.origin, e.line.origin.y))
            .collect();
        let drop = Vec3::unit_y() * 0.14;
        shell.roof_faces(&points, &tris, drop, 123);
        assert_eq!(shell.roof_ids, vec![123; tris.len() / 3]);
        assert_eq!(shell.soffits.0.len(), tris.len());
        for (top, bottom) in shell
            .roofs
            .0
            .as_chunks::<3>()
            .0
            .iter()
            .zip(shell.soffits.0.as_chunks::<3>().0)
        {
            assert!(top.iter().rev().zip(bottom).all(|(a, b)| *a - drop == *b));
        }
        let area: f32 = tris
            .as_chunks::<3>()
            .0
            .iter()
            .map(|t| {
                let [a, b, c] = t.map(|i| edges[i].line.origin);
                (b - a).perp_dot(c - a).abs() / 2.
            })
            .sum();
        assert_eq!(area, 84.);
    }
    #[test]
    fn layer_ids_and_display_flags_do_not_hide_roof_edges() {
        for id in [0xffff_ffc9u32, 161, 9803] {
            for flags in [0, 4] {
                let mut data = id.to_le_bytes().to_vec();
                data.extend([255, 255, flags, 32, 76, 31]);
                assert_eq!(lines(&data, Revision::X17).next(), Some(&data[8..]));
            }
        }
    }
}
