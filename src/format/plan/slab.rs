use super::*;
use std::collections::HashSet;

// At an open change of level a narrow strip between two cuts can
// form the lip of the upper floor. Resolve it after reading the deck.
pub(super) struct Sill {
    line: Line,
    pub(super) z: f32,
    pub(super) first: usize,
}
impl Sill {
    pub(super) fn between_voids(
        line: Line,
        x: [f64; 2],
        low: [f32; 2],
        high: [f32; 2],
        holes: &[Opening],
        first: usize,
    ) -> Option<Self> {
        let across = x[0] <= 0.05 && x[1] >= line.len as f64 - 0.05;
        let cap = (x[1] <= 0.05 || x[0] >= line.len as f64 - 0.05) && x[1] - x[0] <= 6.01;
        if !(across || cap)
            || (low[0] - low[1]).abs() > 0.01
            || (high[0] - high[1]).abs() > 0.01
            || holes.len() > 128
        {
            return None;
        }
        let mut spans = holes
            .iter()
            .filter(|o| o.kind == 54 && o.left <= 0.05 && o.right >= line.len - 0.05);
        spans.clone().find(|o| {
            (o.low - high[0]).abs() < 0.01
                && o.high - o.low > 60.
                && o.left <= x[0] as f32 + 0.05
                && o.right >= x[1] as f32 - 0.05
        })?;
        let mut cuts = spans
            .by_ref()
            .filter(|o| o.high - o.low >= 2. && (0.25..=1.25).contains(&(high[0] - o.high)));
        let bottom = cuts.next()?;
        if cuts.next().is_some() {
            return None;
        }
        // The end beyond the lower opening can continue down into
        // the foundation. Only its top band belongs to the sill.
        let z = if (bottom.high - low[0]).abs() < 0.01 {
            low[0]
        } else if cap
            && low[0] < bottom.high
            && (x[1] as f32 <= bottom.left + 0.05 || x[0] as f32 >= bottom.right - 0.05)
        {
            bottom.high
        } else {
            return None;
        };
        Some(Self { line, z, first })
    }

    // Intersect each horizontal floor triangle with the centerline.
    // Gaps, mixed finishes or a deck on another level are inconclusive.
    fn finish(&self, shell: &Shell) -> Option<usize> {
        let mut intervals = vec![];
        let mut finish = None;
        for (tri, &id) in shell.slab.0.as_chunks::<3>().0.iter().zip(&shell.slab_ids) {
            if tri.iter().any(|p| (p.y / 0.0254 - self.z).abs() > 0.02) {
                continue;
            }
            let pts = tri.map(|p| {
                let v = vec2(p.x, -p.z) / 0.0254 - self.line.origin;
                vec2(v.dot(self.line.dir), self.line.dir.perp_dot(v))
            });
            let (mut lo, mut hi) = (self.line.len, 0f32);
            for i in 0..3 {
                let (a, b) = (pts[i], pts[(i + 1) % 3]);
                if (a.y > 0.) != (b.y > 0.) {
                    let x = a.x + (b.x - a.x) * a.y / (a.y - b.y);
                    lo = lo.min(x);
                    hi = hi.max(x);
                }
            }
            if hi - lo <= 0.001 || hi <= 0. || lo >= self.line.len {
                continue;
            }
            if id == INHERIT || finish.is_some_and(|old| old != id) {
                return None;
            }
            finish = Some(id);
            intervals.push((lo, hi));
        }
        intervals.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut end = 0f32;
        for (a, b) in intervals {
            if a > end + 0.02 {
                return None;
            }
            end = end.max(b);
        }
        finish.filter(|_| end >= self.line.len - 0.02)
    }
}
// A porch slab can stop at the inside face of a low wall. Only bridge
// a shallow recess if the landing reaches the back and a separate step
// nosing touches the opposite face for the entire width of the passage.
pub(super) struct Threshold {
    pub axis: Line,
    pub depth: f32,
    pub gap: [f32; 2],
}
impl Threshold {
    fn finish(&self, shell: &Shell) -> Option<usize> {
        let [bottom, z] = self.gap;
        if !(0.5..=8.).contains(&(z - bottom)) || self.axis.len < 1. {
            return None;
        }
        let probe = |y| {
            Sill {
                line: Line {
                    origin: self.axis.at(0., y),
                    ..self.axis
                },
                z,
                first: 0,
            }
            .finish(shell)
        };
        let half = self.depth * 0.5;
        if probe(0.).is_some() {
            return None;
        }
        let id = probe(-half - 0.05)?;
        for tri in shell.breps.0.as_chunks::<3>().0 {
            let height = tri[0].y / 0.0254;
            if !(z..=z + 1.25).contains(&height)
                || tri.iter().any(|p| (p.y / 0.0254 - height).abs() > 0.01)
            {
                continue;
            }
            let edge = tri.map(|p| {
                let v = vec2(p.x, -p.z) / 0.0254 - self.axis.origin;
                (v.dot(self.axis.dir), self.axis.dir.perp_dot(v))
            });
            if edge
                .iter()
                .all(|&(_, y)| (half - 0.02..=half + 4.).contains(&y))
            {
                // Both ends must belong to one edge, not separate end caps.
                let reaches = |a, b| {
                    edge.iter()
                        .any(|&(x, y)| (y - half).abs() < 0.02 && (a..=b).contains(&x))
                };
                if reaches(-2., 0.02) && reaches(self.axis.len - 0.02, self.axis.len + 2.) {
                    return Some(id);
                }
            }
        }
        None
    }
    pub(super) fn draw(&self, shell: &Shell, lib: &symbols::Library, out: &mut Batch) {
        let Some(color) = self.finish(shell).and_then(|id| lib.paint(id)) else {
            return;
        };
        let [lo, hi] = self.gap;
        let point = |x, y, z| world(self.axis.at(x, y), z);
        let h = self.depth * 0.5;
        let l = self.axis.len;
        out.quad(
            point(0., -h, hi),
            point(l, -h, hi),
            point(l, h, hi),
            point(0., h, hi),
        );
        out.quad(
            point(l, h, lo),
            point(0., h, lo),
            point(0., h, hi),
            point(l, h, hi),
        );
        out.1.resize(out.0.len(), color);
    }
}
impl Shell {
    pub(super) fn finish_sills(&self, a: &mut WallBatches, lib: &symbols::Library) {
        for sill in &a.sills {
            if let Some(id) = sill.finish(self)
                && let Some(color) = lib.paint(id)
            {
                // A single unlayered wall strip has twelve triangles.
                let i = sill.first;
                a.finishes[i..i + 12].fill(id);
                a.body.1[i * 3..(i + 12) * 3].fill(color);
            }
        }
    }
}

fn layer_stride(version: Revision) -> Option<usize> {
    match version {
        Revision::X17 => Some(269),
        Revision::X18 => Some(401),
        Revision::Legacy => None,
    }
}

// Open Below rooms have their own contours, even when an adjoining
// slab already cuts out that exact polygon. The flag also occurs for
// crawl spaces and patios, so require every referenced room to agree.
fn open_contour(layers: Data, version: Revision, openings: &HashSet<Data>) -> bool {
    let n = u(layers, 0);
    if openings.is_empty() || !(1..=2).contains(&n) {
        return false;
    }
    let Some(tail) = layer_stride(version).and_then(|stride| layers.get(4 + n * stride..)) else {
        return false;
    };
    let count = u(tail, 15);
    tail.get(2..4) == Some(&[2, 1])
        && count > 0
        && count <= tail.len() / 16
        && tail.len() == 87 + 16 * count
        && tail[19..19 + 16 * count]
            .as_chunks::<16>()
            .0
            .iter()
            .all(|key| openings.contains(key.as_slice()))
}

// Measured relative to the layer count. Validate the second layer's
// ordinal and marker as well as its thickness before using the stride.
fn depth(layers: Data, version: Revision) -> Option<f32> {
    surface_layer(layers)?;
    let first = f(layers, 24);
    match u(layers, 0) {
        1 if version != Revision::Legacy => Some(first),
        2 => {
            let stride = layer_stride(version)?;
            let second = layers.get(stride..)?;
            let h = f(second, 24);
            (u(second, 20) == 1 && second.get(51) == Some(&1) && (0.001..=96.).contains(&h))
                .then_some(first + h)
        }
        _ => None,
    }
}

// Some slabs repeat the description and layer list before the
// room links. A different elevation can indicate another assembly.
// Only accept a matching copy whose key table ends at the record end.
fn finish_keys(layers: Data, version: Revision, z: f32, lid: bool) -> Data {
    let Some(stride) = layer_stride(version) else {
        return &[];
    };
    let count = u(layers, 0);
    if !(1..=2).contains(&count) {
        return &[];
    }
    let start = 4 + stride * count;
    let keys = |d: Data| {
        let tail = d.get(start..)?;
        let n = u(tail, 15);
        ((tail.get(2) == Some(&2)
            || (lid && count == 1 && version == Revision::X18 && tail.get(2) == Some(&1)))
            && n <= 64
            && tail.len() == 87 + 16 * n)
            .then_some(n)
    };
    if let Some(n) = keys(layers) {
        return &layers[start + 19..start + 19 + 16 * n];
    }
    const MARK: Data = b"%automatic_description%";
    let Some(i) = memmem::rfind(layers, MARK) else {
        return &[];
    };
    let Some(extra) = layers.get(i + MARK.len() + 5..) else {
        return &[];
    };
    let Some(other) = extra.get(8..) else {
        return &[];
    };
    if i >= start
        && f(extra, 0) == z
        && u(other, 0) == count
        && surface_layer(layers).is_some()
        && surface_layer(layers) == surface_layer(other)
        && depth(layers, version) == depth(other, version)
        && let Some(n) = keys(other)
    {
        return &other[start + 19..start + 19 + 16 * n];
    }
    &[]
}

// Use closed interior contours for stair openings on both faces.
fn holes(lines: &[Line]) -> Vec<usize> {
    let mut result = vec![];
    let mut start = 0;
    for (i, line) in lines.iter().enumerate() {
        if i >= start + 2 && (line.at(line.len, 0.) - lines[start].origin).magnitude() < 0.02 {
            start = i + 1;
            if start < lines.len() {
                result.push(start);
            }
        }
    }
    if start == lines.len() { result } else { vec![] }
}

// A long floor face crossing the eye plane can disappear in an oblique
// room view on macOS. Bisect the longest edge after assigning finishes.
// Cap recursion even on unusually large or malformed decks.
fn refine_floor([a, b, c]: [Vec2; 3], remaining: u8, emit: &mut impl FnMut([Vec2; 3])) {
    let ab = (a - b).magnitude2();
    let bc = (b - c).magnitude2();
    let ca = (c - a).magnitude2();
    if remaining == 0 || ab.max(bc).max(ca) <= 72. * 72. {
        return emit([a, b, c]);
    }
    let [u, v, w] = if ab >= bc && ab >= ca {
        [a, b, c]
    } else if bc >= ca {
        [b, c, a]
    } else {
        [c, a, b]
    };
    let mid = (u + v) * 0.5;
    refine_floor([u, mid, w], remaining - 1, emit);
    refine_floor([mid, v, w], remaining - 1, emit);
}

impl Shell {
    pub(super) fn slab(
        &mut self,
        d: Data,
        index: usize,
        finishes: &[flooring::Covering],
        version: Revision,
        openings: &HashSet<Data>,
        draw_floor: bool,
    ) {
        let Some(last) = memmem::rfind(d, EDGE) else {
            return;
        };
        let Some(data) = after(&d[last..], b"%automatic_description%").and_then(|s| s.get(5..))
        else {
            return;
        };
        let z = f(data, 0);
        if !(-2000.0..3000.).contains(&z) || (index == 0 && z > 1.) {
            return;
        }
        let layers = &data[8..];
        if open_contour(layers, version, openings) {
            return;
        }
        let count = u(layers, 0);
        let thickness = depth(layers, version);
        let lid = index > 1 && count == 1 && thickness.is_some();
        let framed = index > 0 && count == 2;
        if !lid && (!draw_floor || (index > 1 && count < 2)) {
            return;
        }
        let bottom = z - thickness.unwrap_or(10.);
        let lines: Vec<_> = memmem::find_iter(d, EDGE)
            .filter_map(|i| Line::read(&d[i + 8..]))
            .take(4096)
            .collect();
        let points: Vec<_> = lines.iter().map(|line| line.origin).collect();
        let rings = holes(&lines);
        let flat: Vec<_> = points
            .iter()
            .flat_map(|p| [p.x as f64, p.y as f64])
            .collect();
        let Ok(indices) = earcutr::earcut(&flat, &rings, 2) else {
            return;
        };
        if !lid && !indices.is_empty() {
            self.decks.push(crate::model::Deck {
                floor: index,
                height: z,
                triangles: indices
                    .as_chunks::<3>()
                    .0
                    .iter()
                    .map(|tri| tri.map(|i| [points[i].x, points[i].y]))
                    .collect(),
            });
        }
        let surface = flooring::predominant(
            &points[..rings.first().copied().unwrap_or(points.len())],
            finishes,
        )
        .or_else(|| surface_layer(layers))
        .unwrap_or(INHERIT);
        let keys = finish_keys(layers, version, z, lid);
        if !lid && version == Revision::X18 {
            self.finishes.deck(z, keys);
        }
        if version == Revision::X18 && (framed || lid) && !indices.is_empty() {
            let start = self.ceiling.0.len();
            self.finishes.split.record(
                keys,
                if lid { bottom } else { z },
                &points,
                &rings,
                lid.then_some(start..start + indices.len()),
            );
        }
        let rooms = flooring::linked(finishes, keys);
        for &[a, b, c] in indices.as_chunks::<3>().0 {
            if !lid {
                flooring::partition(
                    [points[a], points[b], points[c]],
                    surface,
                    &rooms,
                    |face, id| {
                        refine_floor(face, 5, &mut |piece| {
                            self.slab_ids.push(id);
                            self.slab.0.extend(piece.map(|p| world(p, z)));
                        });
                    },
                );
            }
            if framed || lid {
                self.ceiling
                    .0
                    .extend([c, b, a].map(|i| world(points[i], bottom)));
            }
        }
        if framed {
            let mut start = 0;
            for end in rings.into_iter().chain([points.len()]) {
                let ring = &points[start..end];
                for (&a, &b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                    let mut trim = self.rim_finish(a, b, z);
                    if trim == INHERIT && thickness.is_some() {
                        trim = self.wall_rim_finish(a, b, bottom, z);
                    }
                    self.slab_ids.extend([trim; 2]);
                    self.slab
                        .quad(world(a, z), world(b, z), world(b, bottom), world(a, bottom));
                }
                start = end;
            }
            debug_assert_eq!(self.slab_ids.len(), self.slab.0.len() / 3);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn porch_threshold_requires_a_deck_and_outer_nosing() {
        let axis = Line {
            origin: vec2(20., 12.),
            dir: -Vec2::unit_x(),
            len: 65.,
        };
        let threshold = Threshold {
            axis,
            depth: 6.,
            gap: [-5., -1.],
        };
        let mut s = Shell::default();
        let p = |x, y, z| world(axis.at(x, y), z);
        s.slab.quad(
            p(-9., -12., -1.),
            p(83., -12., -1.),
            p(83., -3., -1.),
            p(-9., -3., -1.),
        );
        s.slab_ids.extend([8; 2]);
        assert_eq!(threshold.finish(&s), None);
        s.breps.quad(
            p(-1., 3., -0.5),
            p(66., 3., -0.5),
            p(66., 4., -0.5),
            p(-1., 4., -0.5),
        );
        assert_eq!(threshold.finish(&s), Some(8));
        s.slab.quad(
            p(-9., -3., -1.),
            p(83., -3., -1.),
            p(83., 3., -1.),
            p(-9., 3., -1.),
        );
        s.slab_ids.extend([8; 2]);
        assert_eq!(threshold.finish(&s), None);
    }

    #[test]
    fn open_sill_requires_one_continuous_floor_finish() {
        let line = Line {
            origin: vec2(20., -7.),
            dir: Vec2::unit_y(),
            len: 60.,
        };
        let cut = |low, high| Opening {
            kind: 54,
            left: -2.,
            right: 62.,
            low,
            high,
            spec: &[],
            style: Default::default(),
        };
        let mut holes = [cut(-10., -6.), cut(-5.125, 81.)];
        let sill = |holes: &[Opening]| {
            Sill::between_voids(line, [0., 60.], [-6.; 2], [-5.125; 2], holes, 0)
        };
        let lip = sill(&holes).unwrap();
        let end = |holes: &[Opening]| {
            Sill::between_voids(line, [60., 62.], [-20.; 2], [-5.125; 2], holes, 0)
        };
        assert!(end(&holes).is_none());
        holes[0].right = 60.;
        assert_eq!(end(&holes).unwrap().z, -6.);
        assert!(Sill::between_voids(line, [0., 60.], [-20.; 2], [-5.125; 2], &holes, 0).is_none());
        holes[0].kind = 9;
        assert!(sill(&holes).is_none());
        holes[0].kind = 54;
        holes[1].right = 58.;
        assert!(sill(&holes).is_none());
        let mut shell = Shell::default();
        let part = |s: &mut Shell, from, to, z, id| {
            let p = |x, y| world(line.at(x, y), z);
            s.slab
                .quad(p(from, -3.), p(to, -3.), p(to, 3.), p(from, 3.));
            s.slab_ids.extend([id; 2]);
        };
        part(&mut shell, 21., 61., -6., 4);
        part(&mut shell, -1., 20., -6., 4);
        part(&mut shell, 0., 60., -18., 6);
        assert_eq!(lip.finish(&shell), None);
        part(&mut shell, 20., 21., -6., 4);
        assert_eq!(lip.finish(&shell), Some(4));
        part(&mut shell, 35., 40., -6., 5);
        assert_eq!(lip.finish(&shell), None);
    }

    #[test]
    fn floor_refinement_preserves_coverage_and_winding() {
        let a = vec2(510., 10.);
        let b = a + vec2(120., 72.);
        let c = a + vec2(120., 44.);
        for face in [[a, b, c], [b, c, a], [b, a, c]] {
            let [p, q, r] = face;
            let total = (q - p).perp_dot(r - p);
            let mut area = 0.;
            let mut count = 0;
            refine_floor(face, 5, &mut |[u, v, w]| {
                let signed = (v - u).perp_dot(w - u);
                assert_eq!(signed.signum(), total.signum());
                for (p, q) in [(u, v), (v, w), (w, u)] {
                    assert!((p - q).magnitude() <= 72.);
                    let d = p - a;
                    assert!((0.0..=120.).contains(&d.x));
                    assert!(44. * d.x <= 120. * d.y && 120. * d.y <= 72. * d.x);
                }
                area += signed;
                count += 1;
            });
            assert_eq!(area, total);
            assert!(count > 1);
        }
        let small = [a, a + Vec2::unit_x(), a + Vec2::unit_y()];
        let mut result = vec![];
        refine_floor(small, 5, &mut |t| result.push(t));
        assert_eq!(result, [small]);
        result.clear();
        refine_floor([a, b * 100., c * 100.], 5, &mut |t| result.push(t));
        assert_eq!(result.len(), 32);
    }

    #[test]
    fn repeated_assembly_must_match_before_using_its_room_links() {
        for (version, stride) in [(Revision::X17, 269), (Revision::X18, 401)] {
            let mut layers = vec![0; 4 + stride];
            layers[0] = 1;
            layers[24..32].copy_from_slice(&0.75f64.to_le_bytes());
            layers[32] = 33;
            layers[51] = 1;
            let mut d = layers.clone();
            d.extend(b"%automatic_description%");
            d.extend([0; 5]);
            d.extend(125f64.to_le_bytes());
            let offset = d.len();
            d.extend(layers);
            let mut tail = [0; 103];
            tail[2] = 2;
            tail[15] = 1;
            tail[19..35].fill(78);
            d.extend(tail);
            assert_eq!(finish_keys(&d, version, 125., false), &[78; 16]);
            assert!(finish_keys(&d, version, 126., false).is_empty());
            assert!(finish_keys(&d[..d.len() - 1], version, 125., false).is_empty());
            d[offset + 32] = 87;
            assert!(finish_keys(&d, version, 125., false).is_empty());
        }
    }
    #[test]
    fn only_consistent_open_below_contours_are_excluded() {
        let a = [3u8; 16];
        let b = [4u8; 16];
        let both = HashSet::from([a.as_slice(), b.as_slice()]);
        for (version, stride) in [(Revision::X17, 269), (Revision::X18, 401)] {
            for n in 1..=2 {
                let off = 4 + n * stride;
                let mut data = vec![0; off + 87 + 32];
                data[0] = n as u8;
                data[off + 2..off + 4].copy_from_slice(&[2, 1]);
                data[off + 15] = 2;
                data[off + 19..off + 35].copy_from_slice(&a);
                data[off + 35..off + 51].copy_from_slice(&b);
                assert!(open_contour(&data, version, &both));
                assert!(!open_contour(
                    &data,
                    version,
                    &HashSet::from([a.as_slice()])
                ));
                assert!(!open_contour(&data[..data.len() - 1], version, &both));
                data[off + 3] = 0;
                assert!(!open_contour(&data, version, &both));
                data[off + 3] = 1;
                data[off + 15..off + 19].fill(255);
                assert!(!open_contour(&data, version, &both));
            }
        }
    }

    fn deck(stride: usize) -> Vec<u8> {
        let mut data = vec![0; stride + 52];
        data[0] = 2;
        for (i, h) in [(0, 0.75f64), (stride, 11.875)] {
            data[i + 20] = u8::from(i > 0);
            data[i + 24..i + 32].copy_from_slice(&h.to_le_bytes());
            data[i + 51] = 1;
        }
        data
    }
    #[test]
    fn layer_depth_checks_revision_ordinal_and_bounds() {
        for (version, stride) in [(Revision::X17, 269), (Revision::X18, 401)] {
            let mut data = deck(stride);
            assert_eq!(depth(&data, version), Some(12.625));
            assert_eq!(depth(&data[..stride + 51], version), None);
            data[stride + 20] = 0;
            assert_eq!(depth(&data, version), None);
        }
    }

    #[test]
    fn empty_attic_supplies_a_downward_ceiling_with_an_opening() {
        let mut record = vec![];
        for (a, b) in [(0f64, 100f64), (40., 60.)] {
            for (x, y, dx, dy) in [
                (a, a, 1., 0.),
                (b, a, 0., 1.),
                (b, b, -1., 0.),
                (a, b, 0., -1.),
            ] {
                record.extend(EDGE);
                for value in [x, y, dx, dy, b - a] {
                    record.extend(value.to_le_bytes());
                }
            }
        }
        record.extend(b"%automatic_description%");
        record.extend([0; 5]);
        record.extend(105.5f64.to_le_bytes());
        let mut layers = deck(401);
        layers[0] = 1;
        layers[24..32].copy_from_slice(&5.5f64.to_le_bytes());
        record.extend(&layers[..52]);
        let mut shell = Shell::default();
        shell.slab(&record, 2, &[], Revision::X18, &HashSet::new(), false);
        assert!(shell.slab.0.is_empty());
        let mut area = 0.;
        for &[a, b, c] in shell.ceiling.0.as_chunks::<3>().0 {
            assert!((a.y - 2.54).abs() < 0.001);
            let normal = (b - a).cross(c - a);
            assert!(normal.y < 0.);
            area -= normal.y * 0.5;
        }
        assert!((area - 9600. * 0.0254f32.powi(2)).abs() < 0.001);
    }
}
