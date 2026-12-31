//! Line and curved custom muntins inside a window's type 236 CAD block.
use super::*;

fn pattern(spec: Data) -> Option<(Vec<Vec<Vec2>>, Vec2)> {
    let i = memmem::find(spec, b"\xcd\xab\xec\0")?;
    let (236, custom) = records(&spec[i..]).next()? else {
        return None;
    };
    let (41, block) = records(&custom[8..]).next()? else {
        return None;
    };
    let first = memmem::find(&block[8..], b"\xcd\xab")? + 8;
    let count = u(block, first - 4);
    if !(1..=128).contains(&count) {
        return None;
    }
    let mut segments = Vec::with_capacity(count);
    let mut end = first;
    for _ in 0..count {
        let start = end;
        end = start + 4 + u(block, start + 4);
        let child = block.get(start..end)?;
        if !child.starts_with(b"\xcd\xab") {
            return None;
        }
        segments.push(match (u(child, 2) & 65535, child.len()) {
            (31, 96 | 388 | 394) => drawing::edge(&child[50..], false)?,
            (40, 148 | 440 | 446) => drawing::edge(&child[50..], true)?,
            (35, 218 | 294) => drawing::ellipse(child)?,
            _ => return None,
        });
    }
    if records(block.get(end..)?).next().is_some() {
        return None;
    }
    let size = vec2(f(block, end + 41), f(block, end + 33));
    (size.x >= 0.1 && size.y >= 0.1 && size.magnitude() < 20000.).then_some((segments, size))
}

// Clip in coordinates where the clear opening is a unit circle or a square
// spanning [-1,1]. Keep the finite authored endpoints of short segments.
fn clip(a: Vec2, b: Vec2, round: bool) -> Option<[Vec2; 2]> {
    let d = b - a;
    let (mut lo, mut hi) = (0f32, 1f32);
    if !(a.magnitude() < 100. && b.magnitude() < 100. && d.magnitude2() > 1e-10) {
        return None;
    }
    if round {
        let mid = -a.dot(d) / d.magnitude2();
        let r2 = 1. - (a + d * mid).magnitude2();
        if r2 <= 0. {
            return None;
        }
        let half = (r2 / d.magnitude2()).sqrt();
        lo = lo.max(mid - half);
        hi = hi.min(mid + half);
    } else {
        for i in 0..2 {
            if d[i].abs() < 1e-6 {
                if a[i].abs() > 1. {
                    return None;
                }
                continue;
            }
            let x = (-1. - a[i]) / d[i];
            let y = (1. - a[i]) / d[i];
            lo = lo.max(x.min(y));
            hi = hi.min(x.max(y));
        }
    }
    (hi > lo).then_some([a + d * lo, a + d * hi])
}

pub(super) fn draw(batch: &mut Batch, wall: Line, o: &Opening, rail: f32) -> bool {
    if o.style.vent || o.style.kind == 2 || !matches!(o.style.head, Head::Circle | Head::Flat) {
        return false;
    }
    let Some((segments, size)) = pattern(o.spec) else {
        return false;
    };
    let half = vec2(
        (o.right - o.left) * 0.5 - rail,
        (o.high - o.low) * 0.5 - rail,
    );
    let center = vec2((o.right + o.left) * 0.5, (o.low + o.high) * 0.5);
    let map = |p: Vec2| vec2(-2. * p.x / size.x, 2. * p.y / size.y - 1.);
    let first = batch.0.len();
    let thickness = (rail * 0.32).clamp(0.4, 0.625);
    for path in segments {
        let mut run = Vec::new();
        for pair in path.windows(2) {
            let Some(points) = clip(
                map(pair[0]),
                map(pair[1]),
                matches!(o.style.head, Head::Circle),
            ) else {
                continue;
            };
            let [a, b] = points.map(|p| center + vec2(p.x * half.x, p.y * half.y));
            if (b - a).magnitude() < 0.0001 {
                continue;
            }
            if run
                .last()
                .is_none_or(|&v: &Vec2| (v - a).magnitude() > 0.0001)
            {
                sweep(batch, wall, &run, thickness);
                run.clear();
                run.push(a);
            }
            run.push(b);
        }
        sweep(batch, wall, &run, thickness);
    }
    batch.0.len() > first
}

// Use one shared miter at each bend so the extrusion has no gaps or
// coincident end faces between adjacent chords.
fn sweep(batch: &mut Batch, wall: Line, path: &[Vec2], half: f32) {
    if path.len() < 2 {
        return;
    }
    let last = path.len() - 1;
    let closed = path[0] == path[last];
    let normal = |i: usize| {
        let d = (path[i + 1] - path[i]).normalize();
        vec2(-d.y, d.x)
    };
    let section = |i: usize| {
        let before = normal(if i > 0 {
            i - 1
        } else if closed {
            last - 1
        } else {
            0
        });
        let after = normal(if i < last {
            i
        } else if closed {
            0
        } else {
            last - 1
        });
        let side = (before + after) * (half / (1. + before.dot(after)).max(0.5));
        let p = |v: Vec2, y| world(wall.at(v.x, y), v.y);
        let (a, b) = (path[i] - side, path[i] + side);
        [p(a, 0.475), p(b, 0.475), p(b, -0.475), p(a, -0.475)]
    };
    let mut prev = section(0);
    if !closed {
        batch.quad(prev[0], prev[3], prev[2], prev[1]);
    }
    for i in 1..=last {
        let next = section(i);
        for k in 0..4 {
            let j = (k + 1) % 4;
            batch.quad(prev[k], prev[j], next[j], next[k]);
        }
        prev = next;
    }
    if !closed {
        batch.quad(prev[0], prev[1], prev[2], prev[3]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(kind: u16, data: Data) -> Vec<u8> {
        let mut v = b"\xcd\xab".to_vec();
        v.extend(kind.to_le_bytes());
        v.extend((data.len() as u32 + 4).to_le_bytes());
        v.extend(data);
        v
    }

    #[test]
    fn diagonal_is_clipped_to_the_circle_and_short_bars_survive() {
        let [a, b] = clip(vec2(-2., -2.), vec2(2., 2.), true).unwrap();
        assert!((a.magnitude() - 1.).abs() < 0.0001 && (a + b).magnitude() < 0.0001);
        assert!(clip(vec2(-2., 1.1), vec2(2., 1.1), true).is_none());
        assert_eq!(
            clip(vec2(-2., 0.), vec2(0.5, 0.), false),
            Some([vec2(-1., 0.), vec2(0.5, 0.)])
        );
    }

    #[test]
    fn mixed_arc_and_ellipse_are_bounded_and_joined() {
        let mut arc = vec![0; 140];
        for (at, v) in [
            (42, -5f64),
            (50, 5.),
            (58, 1.),
            (74, 10.),
            (96, 5.),
            (104, 5.),
            (112, std::f64::consts::PI),
        ] {
            arc[at..at + 8].copy_from_slice(&v.to_le_bytes());
        }
        let mut ellipse = vec![0; 210];
        for (at, v) in [(162, -2f64), (170, 5.), (178, 1.), (194, 4.), (202, 3.)] {
            ellipse[at..at + 8].copy_from_slice(&v.to_le_bytes());
        }
        let mut block = 2u32.to_le_bytes().to_vec();
        block.extend(record(40, &arc));
        block.extend(record(35, &ellipse));
        block.extend([0; 33]);
        block.extend(10f64.to_le_bytes().repeat(2));
        let spec = record(236, &record(41, &block));
        let (paths, _) = pattern(&spec).unwrap();
        assert!(paths[0].iter().any(|v| v.y > 9.9));
        assert_eq!(paths[1].first(), paths[1].last());
        let mut batch = Batch::default();
        let wall = Line {
            origin: Vec2::zero(),
            dir: Vec2::unit_x(),
            len: 100.,
        };
        sweep(&mut batch, wall, &paths[1], 0.15);
        assert_eq!(batch.0.len(), 24 * (paths[1].len() - 1));
        assert!(batch.0.iter().all(|v| v.magnitude().is_finite()));
        for size in [292, 298] {
            let mut extended = arc.clone();
            extended[87] = 1;
            extended.splice(88..88, vec![0x55; size]);
            let mut block = 1u32.to_le_bytes().to_vec();
            block.extend(record(40, &extended));
            block.extend([0; 33]);
            block.extend(10f64.to_le_bytes().repeat(2));
            let spec = record(236, &record(41, &block));
            assert_eq!(pattern(&spec).unwrap().0[0], paths[0]);
            extended[87] = 0;
            assert!(drawing::edge(&extended[42..], true).is_none());
            assert!(drawing::edge(&extended[42..extended.len() - 1], true).is_none());
        }
        arc[104..112].copy_from_slice(&4f64.to_le_bytes());
        assert!(drawing::edge(&arc[42..], true).is_none());
    }

    #[test]
    fn rotated_ellipse_clips_into_two_separate_runs_on_round_glass() {
        // Vertical diameter 14 in a 10-unit drawing. Only the sides of
        // the ellipse survive, with a clear gap between them at both ends.
        let mut ellipse = vec![0; 294 - 8 - 48];
        for v in [0f64, -2., 0., 1., 14., 6.] {
            ellipse.extend(v.to_le_bytes());
        }
        let mut block = 1u32.to_le_bytes().to_vec();
        block.extend(record(35, &ellipse));
        block.extend([0; 33]);
        block.extend(10f64.to_le_bytes().repeat(2));
        let spec = record(236, &record(41, &block));
        let o = Opening {
            kind: 10,
            spec: &spec,
            left: 0.,
            right: 32.,
            low: 0.,
            high: 32.,
            style: Style {
                kind: 4,
                head: Head::Circle,
                ..Default::default()
            },
        };
        let wall = Line {
            origin: Vec2::zero(),
            dir: Vec2::unit_x(),
            len: 32.,
        };
        let mut batch = Batch::default();
        assert!(draw(&mut batch, wall, &o, 1.));
        let mut sides = [false; 2];
        for tri in batch.0.as_chunks::<3>().0 {
            let right = tri[0].x > 16. * 0.0254;
            sides[right as usize] = true;
            for p in tri {
                let delta = vec2(p.x, p.y) / 0.0254 - vec2(16., 16.);
                assert!(delta.magnitude() < 15.5);
                assert_eq!(delta.x > 0., right);
            }
        }
        assert_eq!(sides, [true; 2]);
    }

    #[test]
    fn bounded_block_preserves_noncentral_strokes() {
        let mut edge = vec![0; 42];
        for v in [-15f64, 12., 1., 0., 30.] {
            edge.extend(v.to_le_bytes());
        }
        edge.resize(88, 0);
        let mut block = 1u32.to_le_bytes().to_vec();
        block.extend(record(31, &edge));
        block.extend([0; 33]);
        block.extend(20f64.to_le_bytes());
        block.extend(30f64.to_le_bytes());
        let custom = record(236, &record(41, &block));
        let (lines, size) = pattern(&custom).unwrap();
        assert_eq!(size, vec2(30., 20.));
        assert_eq!(lines[0][0], vec2(-15., 12.));
        for end in 0..custom.len() {
            assert!(pattern(&custom[..end]).is_none());
        }
        block[0] = 2;
        assert!(pattern(&record(236, &record(41, &block))).is_none());
    }
}
