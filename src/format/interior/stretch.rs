//! Size adjustments for keyed furniture meshes. Coordinates in the descriptor
//! are inches along native width, depth, height. Bevy uses -Z, -X, Y.
#[derive(Clone, Debug, PartialEq)]
pub struct Stretch {
    original: [f64; 3],
    pub rules: [Option<Rule>; 3],
}

#[derive(Clone, Debug, PartialEq)]
pub enum Rule {
    Planes(Vec<f64>),
    Zone([f64; 2]),
}

impl Rule {
    fn read(data: &[u8], flag: u8, min: f64, extent: f64) -> Option<Self> {
        let count = match flag {
            1..=3 => flag as usize,
            10 => 2,
            _ => return None,
        };
        let points: Vec<_> = data
            .as_chunks::<4>()
            .0
            .iter()
            .take(count)
            .map(|&p| i32::from_le_bytes(p) as f64 / 16.)
            .collect();
        if points.len() != count
            || points.iter().any(|&p| p <= min || p >= min + extent)
            || points.windows(2).any(|p| p[0] >= p[1])
        {
            return None;
        }
        Some(if flag == 10 {
            Self::Zone([points[0], points[1]])
        } else {
            Self::Planes(points)
        })
    }

    // Fraction of the change carried by a vertex, moving from the
    // low end towards the high end. Share equally across active cuts.
    fn weight(&self, x: f64) -> f64 {
        match self {
            Self::Planes(planes) => {
                planes
                    .iter()
                    .map(|p| {
                        if (x - p).abs() < 0.002 {
                            0.5
                        } else if x > *p {
                            1.
                        } else {
                            0.
                        }
                    })
                    .sum::<f64>()
                    / planes.len() as f64
            }
            Self::Zone([a, b]) => ((x - a) / (b - a)).clamp(0., 1.),
        }
    }
    fn fits(&self, min: f64, extent: f64, delta: f64) -> bool {
        if delta >= 0. {
            return true;
        }
        match self {
            Self::Zone([a, b]) => b - a + delta > 0.,
            Self::Planes(p) => p.iter().enumerate().all(|(i, cut)| {
                let step = delta / p.len() as f64;
                let left = cut - min + step * i as f64;
                left + step >= 0. && left <= extent + delta
            }),
        }
    }
}

impl Stretch {
    pub(crate) fn read(d: &[u8], original: [f64; 3]) -> Option<Self> {
        let d = d.get(..123)?;
        if !original.iter().all(|v| v.is_finite() && *v > 0.) {
            return None;
        }
        let rules = std::array::from_fn(|i| {
            Rule::read(
                &d[48 + i * 24..72 + i * 24],
                d[120 + i],
                [-original[0] / 2., -original[1], 0.][i],
                original[i],
            )
        });
        rules
            .iter()
            .any(Option::is_some)
            .then_some(Self { original, rules })
    }

    /// Apply all axes from the original, proportionally placed mesh. Return
    /// the remaining transform scale. Horizontal axes pivot about the centre.
    pub fn deform(&self, points: &mut [[f32; 3]], dims: [f64; 3], mut scale: [f64; 3]) -> [f64; 3] {
        for (i, (axis, sign)) in [(2, -1.), (0, -1.), (1, 1.)].into_iter().enumerate() {
            let Some(rule) = &self.rules[i] else { continue };
            let extent = self.original[i];
            let min = [-extent / 2., -extent, 0.][i];
            let pivot = if i == 2 { 0. } else { 0.5 };
            let base = dims[axis];
            let desired = base * scale[axis] / 0.0254;
            let delta = desired - extent;
            if base <= 0. || desired <= 0. || !desired.is_finite() || !rule.fits(min, extent, delta)
            {
                continue;
            }
            for p in &mut *points {
                let x = (pivot + sign * p[axis] as f64 / base).clamp(0., 1.) * extent;
                let output = x + delta * rule.weight(x + min);
                p[axis] = (sign * (output - pivot * desired) * 0.0254) as f32;
            }
            scale[axis] = 1.;
        }
        scale
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_offsets_and_bounds_are_checked_per_axis() {
        let mut d = [0u8; 123];
        d[120..].copy_from_slice(&[1, 1, 2]);
        d[72..76].copy_from_slice(&(-172i32).to_le_bytes());
        d[96..100].copy_from_slice(&64i32.to_le_bytes());
        d[100..104].copy_from_slice(&240i32.to_le_bytes());
        let read = |s: &[u8]| Stretch::read(s, [18., 20., 32.]);
        assert_eq!(
            read(&d).unwrap().rules,
            [
                Some(Rule::Planes(vec![0.])),
                Some(Rule::Planes(vec![-10.75])),
                Some(Rule::Planes(vec![4., 15.]))
            ]
        );
        assert!(read(&d[..122]).is_none());
        d[120..].copy_from_slice(&[0, 9, 3]);
        assert!(read(&d).is_none());
    }
    #[test]
    fn centred_cut_preserves_leg_width_after_import_and_resize() {
        let mut d = [0u8; 123];
        d[120] = 1;
        let s = Stretch::read(&d, [60., 30., 30.]).unwrap();
        // The imported bounding box was stretched proportionally to 90 inches.
        let dims = [30., 30., 90.].map(|v| v * 0.0254);
        for (factor, half) in [(1., 45.), (2., 90.), (0.5, 22.5)] {
            let mut p = [45., 42., 0., -42., -45.].map(|v| [0., 0., v * 0.0254]);
            assert_eq!(s.deform(&mut p, dims, [2., 1., factor]), [2., 1., 1.]);
            for (v, w) in p.into_iter().zip([half, half - 2., 0., 2. - half, -half]) {
                assert!((v[2] / 0.0254 - w).abs() < 0.001);
            }
        }
    }
    #[test]
    fn depth_is_negative_from_back_and_height_is_above_base() {
        let s = Stretch {
            original: [30., 24., 32.],
            rules: [
                None,
                Some(Rule::Planes(vec![-16.])),
                Some(Rule::Zone([6., 22.])),
            ],
        };
        let mut p = [[9., 2., 0.], [1., 14., 0.], [-12., 32., 0.]].map(|v| v.map(|n| n * 0.0254));
        let dims = [24., 32., 30.].map(|n| n * 0.0254);
        assert_eq!(s.deform(&mut p, dims, [2., 1.5, 2.]), [1., 1., 2.]);
        for (v, w) in p.into_iter().zip([[21., 2.], [-11., 22.], [-24., 48.]]) {
            for i in 0..2 {
                assert!((v[i] / 0.0254 - w[i]).abs() < 0.001)
            }
        }
        assert_eq!(s.deform(&mut [], dims, [0.1, 0.1, 1.]), [0.1, 0.1, 1.]);
    }
}
