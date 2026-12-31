//! Sweep a wall elevation into solid strips between openings, in native units.
use crate::model::{Opening, Wall};

fn interpolate(x: f64, [a, b]: [f64; 2], [lo, hi]: [f64; 2]) -> f64 {
    lo + (hi - lo) * ((x - a) / (b - a))
}

impl Opening {
    fn span(&self, x: f64) -> [f64; 2] {
        let i = self
            .sections
            .partition_point(|p| p[0] < x)
            .clamp(1, self.sections.len() - 1);
        let [a, s, h] = self.sections[i - 1];
        let [b, t, k] = self.sections[i];
        [
            interpolate(x, [a, b], [s, t]),
            interpolate(x, [a, b], [h, k]),
        ]
    }
}

impl Wall {
    /// Calls emit with the horizontal range and the bottom/top at both ends.
    pub fn strips(&self, mut emit: impl FnMut([f64; 2], [f64; 2], [f64; 2])) {
        self.strips_with_opening(|x, b, t, _| emit(x, b, t))
    }

    /// Pass the opening above each strip to the native guard finish resolver.
    pub(crate) fn strips_with_opening(
        &self,
        mut emit: impl FnMut([f64; 2], [f64; 2], [f64; 2], Option<&Opening>),
    ) {
        let mut cuts = vec![-self.depth / 2., self.length + self.depth / 2.];
        for p in &self.profiles {
            cuts.extend(p.along);
        }
        for hole in &self.openings {
            cuts.extend(hole.sections.iter().map(|s| s[0]));
        }
        cuts.sort_by(f64::total_cmp);
        for pair in cuts.windows(2) {
            let x = [pair[0], pair[1]];
            if x[1] - x[0] < 0.001 {
                continue;
            }
            let mid = (x[0] + x[1]) * 0.5;
            let mut bottom = [f64::INFINITY; 2];
            let mut top = [f64::NEG_INFINITY; 2];
            for p in &self.profiles {
                if mid < p.along[0] || mid > p.along[1] {
                    continue;
                }
                for i in 0..2 {
                    let z = interpolate(x[i], p.along, p.heights);
                    bottom[i] = bottom[i].min(z);
                    top[i] = top[i].max(z);
                }
            }
            if (0..2).all(|i| top[i] - bottom[i] < 0.01) {
                continue;
            }
            let mut holes: Vec<_> = self
                .openings
                .iter()
                .filter(|o| {
                    o.sections.len() >= 2
                        && mid >= o.sections[0][0]
                        && mid <= o.sections.last().unwrap()[0]
                })
                .collect();
            holes.sort_by(|a, b| a.span(mid)[0].total_cmp(&b.span(mid)[0]));
            for hole in holes {
                let spans = x.map(|d| hole.span(d));
                let end = std::array::from_fn(|i| top[i].min(spans[i][0]).max(bottom[i]));
                if end != bottom {
                    emit(x, bottom, end, Some(hole));
                }
                for i in 0..2 {
                    bottom[i] = bottom[i].max(spans[i][1]);
                }
            }
            if (0..2).any(|i| top[i] > bottom[i]) {
                emit(
                    x,
                    bottom,
                    [top[0].max(bottom[0]), top[1].max(bottom[1])],
                    None,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{OpeningKind, Profile};
    #[test]
    fn changing_a_window_rebuilds_the_sloped_wall() {
        let mut wall = Wall {
            origin: [0.; 2],
            direction: [1., 0.],
            length: 100.,
            depth: 6.,
            profiles: [[0., 0.], [80., 100.]]
                .map(|heights| Profile {
                    along: [0., 100.],
                    heights,
                })
                .to_vec(),
            openings: vec![Opening {
                kind: OpeningKind::Window,
                sections: vec![[25., 20., 60.], [50., 20., 70.], [75., 20., 60.]],
            }],
        };
        let area = |w: &Wall| {
            let mut a = 0.;
            w.strips(|[x, y], [b, c], [d, e]| a += (y - x) * (d + e - b - c) / 2.);
            a
        };
        assert_eq!(area(&wall), 6750.);
        wall.openings.clear();
        assert_eq!(area(&wall), 9000.);
    }
}
