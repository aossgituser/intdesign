//! Straight stair runs and the gaps they require in inferred guards.
use super::*;

// A short terminal section can extend beyond the wall centerline.
// The part on the wall must be nonempty and the overhang bounded.
pub(super) fn end_void(center: f32, width: f32, len: f32) -> bool {
    let left = center - width * 0.5;
    let right = center + width * 0.5;
    left < len && right > 0. && left >= -12.02 && right <= len + 12.02
}

#[derive(Clone, Copy)]
pub(super) struct Flight {
    pub(super) axis: Line,
    pub(super) width: f32,
    pub(super) start: f32,
    pub(super) run: f32,
    pub(super) rise: f32,
    pub(super) n: usize,
    pub(super) finish: usize,
    rounded_start: bool,
}
// Observed on a projecting starter. This combination is a rendering
// hint only. Do not interpret either field as a general stair style.
fn starter_hint(d: Data, t: usize, width: f32, run: f32) -> bool {
    let extra = f(d, t - 62) - width;
    d[t - 71] == 1 && u(d, t - 66) == 2 && (run..=run * 2.5).contains(&extra)
}
impl Flight {
    pub(super) fn read(d: Data) -> Option<Self> {
        Self::from_axis(d, Line::read(after(d.get(100..)?, EDGE)?)?)
    }

    pub(super) fn legacy(d: Data) -> Option<Self> {
        let axis = Line::read(after(
            d.get(100..)?,
            b"\xc9\xff\xff\xff\x01\x00\x21\x20\x00",
        )?)?;
        let mut flight = Self::from_axis(d, axis)?;
        // The legacy finish and starter hint are not verified.
        flight.finish = INHERIT;
        flight.rounded_start = false;
        Some(flight)
    }

    fn from_axis(d: Data, axis: Line) -> Option<Self> {
        // Stair assemblies have variable-length trim and material lists. Verify
        // both the run and rise before accepting the tread specification.
        for i in 145..d.len().saturating_sub(18) {
            let n = u(d, i + 8) & 65535;
            if !(1..=128).contains(&n) {
                continue;
            }
            let run = f(d, i);
            let rise = f(d, i + 10);
            let width = f(d, i - 145);
            let top = f(d, i - 137);
            let start = f(d, i - 129);
            if (3.0..36.).contains(&run)
                && (1.0..14.).contains(&rise)
                && (10.0..500.).contains(&width)
                && (run * n as f32 - axis.len).abs() < 0.1
                && start.abs() < 2000.
                && (start + rise * n as f32 - top).abs() < 0.1
            {
                return Some(Self {
                    axis,
                    width,
                    start,
                    run,
                    rise,
                    n,
                    finish: u(d, i + 36) & 65535,
                    rounded_start: starter_hint(d, i, width, run),
                });
            }
        }
        None
    }
    fn top(self) -> f32 {
        self.start + self.n as f32 * self.rise
    }

    fn has_starter(self, floor: f32) -> bool {
        self.rounded_start
            && ((0.80 * self.rise)..=(1.25 * self.rise)).contains(&(self.start - floor))
    }

    // The face must meet the tread ends and stay solid along the run.
    // Exclude the top and bottom risers from the height check, where
    // one floor's wall can give way to the next floor's deck.
    fn against_wall(self, side: f32, wall: &crate::model::Wall) -> bool {
        let dir = vec2(wall.direction[0] as f32, wall.direction[1] as f32);
        let v = vec2(wall.origin[0] as f32, wall.origin[1] as f32) - self.axis.origin;
        let offset = self.axis.dir.perp_dot(v) * side;
        let gap = offset - 0.5 * (self.width + wall.depth as f32);
        let end_gap = gap + self.axis.dir.perp_dot(dir) * side * wall.length as f32;
        if self.axis.dir.perp_dot(dir).abs() > 0.001 || gap.abs() > 0.1 || end_gap.abs() > 0.1 {
            return false;
        }
        let a = -v.dot(dir);
        let b = a + self.axis.dir.dot(dir) * self.axis.len;
        let mut covered = a.min(b);
        wall.strips(|x, low, high| {
            if x[0] as f32 <= covered + 0.02
                && low.iter().all(|z| *z as f32 <= self.start + self.rise)
                && high.iter().all(|z| *z as f32 >= self.top() - self.rise)
            {
                covered = covered.max(x[1] as f32);
            }
        });
        covered >= a.max(b) - 0.02
    }

    // A stacked flight may have no matching upper-level railing wall.
    // Require a post at the foot AND a side wall cut to the stair pitch.
    // Heights of the wall profile lie just below the rising tread line.
    pub(super) fn lower_guard(
        self,
        guard: &mut Batch,
        walls: &[crate::model::Wall],
        posts: &[Vec3],
    ) {
        if self.n < 4 || self.finish == INHERIT || posts.is_empty() {
            return;
        }
        let mut sides = posts.iter().filter_map(|post| {
            let v = vec2(post.x, post.y) - self.axis.origin;
            let side = self.axis.dir.perp_dot(v);
            if (post.z - self.start).abs() > 1.
                || v.dot(self.axis.dir).abs() > self.run * 0.5
                || (side.abs() - self.width * 0.5).abs() > 3.
                || side.abs() < 6.
            {
                return None;
            }
            walls
                .iter()
                .any(|wall| {
                    let origin = vec2(wall.origin[0] as f32, wall.origin[1] as f32);
                    let direction = vec2(wall.direction[0] as f32, wall.direction[1] as f32);
                    if self.axis.dir.perp_dot(direction).abs() > 0.001
                        || (self.axis.dir.perp_dot(origin - self.axis.origin) - side).abs() > 2.
                    {
                        return false;
                    }
                    wall.profiles.iter().any(|profile| {
                        if (profile.along[1] - profile.along[0]).abs() < 0.65 * self.axis.len as f64
                        {
                            return false;
                        }
                        let mut error = [0.; 2];
                        for (i, e) in error.iter_mut().enumerate() {
                            let along = (origin + direction * profile.along[i] as f32
                                - self.axis.origin)
                                .dot(self.axis.dir);
                            if along < -self.run || along > self.axis.len + self.run {
                                return false;
                            }
                            *e = self.start + along * self.rise / self.run
                                - profile.heights[i] as f32;
                        }
                        (error[1] - error[0]).abs() < 0.5
                            && error.iter().all(|v| (-0.5..self.rise * 2.).contains(v))
                    })
                })
                .then_some(side)
        });
        let Some(side) = sides.next() else {
            return;
        };
        if sides.next().is_some() {
            return;
        }
        sloping_guard(guard, self, side, self.axis.len);
        let end = Line {
            origin: self.axis.at(self.axis.len, side),
            ..self.axis
        };
        guard.solid(
            end,
            3.5,
            [-1.75, 1.75],
            [self.top(); 2],
            [self.top() + self.rise + 38.; 2],
        );
    }

    // A run may meet an upper guard at its last riser, or continue
    // from an intermediate landing at the start of a short flight.
    fn gap(self, line: Line, z: f32) -> Option<(f32, f32)> {
        let cross = line.dir.perp_dot(self.axis.dir).abs();
        if cross < 0.85 {
            return None;
        }
        let delta = line.origin - self.axis.origin;
        let along = delta.perp_dot(line.dir) / self.axis.dir.perp_dot(line.dir);
        if along < -6. || along > self.axis.len + 6. {
            return None;
        }
        let low = self.start + (along / self.run).clamp(0., self.n as f32) * self.rise;
        if z < low - 16. || z > low + 48. {
            return None;
        }
        let center = (self.axis.at(along, 0.) - line.origin).dot(line.dir);
        let half = self.width * 0.5 / cross;
        (center + half > 0. && center - half < line.len)
            .then_some(((center - half).max(0.), (center + half).min(line.len)))
    }
}

// Only a level strip between deck and finished floor can serve as
// the wood base. The caller supplies guards from this wall alone.
pub(super) fn guard_base(
    guards: &[(Line, f32, usize)],
    bottom: [f32; 2],
    top: [f32; 2],
) -> Option<usize> {
    let &[(_, level, id)] = guards else {
        return None;
    };
    let height = level - bottom[0];
    (id != INHERIT
        && (0.05..=2.).contains(&height)
        && (bottom[0] - bottom[1]).abs() < 0.02
        && top.into_iter().all(|z| (z - level).abs() < 0.02))
    .then_some(id)
}

// Sweep a flat bearing surface with a rounded crown. The section
// stays inside the same 2½ by 2 inch envelope on rakes and landings.
const RAIL_SECTION: [(f32, f32); 10] = [
    (-1.25, 0.),
    (1.25, 0.),
    (1.25, 1.15),
    (1.13, 1.6),
    (0.85, 1.89),
    (0.4, 2.),
    (-0.4, 2.),
    (-0.85, 1.89),
    (-1.13, 1.6),
    (-1.25, 1.15),
];

fn handrail(guards: &mut Batch, line: Line, span: [f32; 2], base: [f32; 2]) {
    let section = |i: usize| RAIL_SECTION.map(|(y, h)| world(line.at(span[i], y), base[i] + h));
    let (first, last) = (section(0), section(1));
    for i in 0..first.len() {
        let next = (i + 1) % first.len();
        guards.quad(first[i], first[next], last[next], last[i]);
    }
    for i in 1..first.len() - 1 {
        guards.0.extend([
            first[0],
            first[i + 1],
            first[i],
            last[0],
            last[i],
            last[i + 1],
        ]);
    }
}

fn sloping_guard(guards: &mut Batch, f: Flight, lateral: f32, rail_end: f32) {
    // The side opening follows a whole flight. Raise the
    // rail over the nosings, including on reversed walls.
    let axis = Line {
        origin: f.axis.at(0., lateral),
        ..f.axis
    };
    let start = f.start + f.rise + 34.;
    let slope = f.rise / f.run * (rail_end.min(axis.len) / rail_end);
    let top = |x: f32| start + x * slope;
    handrail(guards, axis, [0., rail_end], [start, top(rail_end)]);
    for j in 0..f.n {
        for fraction in [0.25, 0.75] {
            let x = (j as f32 + fraction) * f.run;
            let half = (f.run * 0.1).min(0.55);
            guards.solid(
                axis,
                1.,
                [x - half, x + half],
                [f.start + (j + 1) as f32 * f.rise; 2],
                [top(x - half), top(x + half)],
            );
        }
    }
}

// A short return can end at a level guard running on from its open
// side. The rail must start at the top corner and continue uphill,
// never across the travel path or back over the flight.
fn return_side(f: Flight, line: Line, z: f32) -> Option<(f32, f32)> {
    if !(2..=4).contains(&f.n)
        || (z - f.top() - f.rise).abs() > 0.1
        || f.axis.dir.perp_dot(line.dir).abs() > 0.001
    {
        return None;
    }
    let end = f.axis.at(f.axis.len, 0.);
    let delta = line.origin - end;
    let lateral = f.axis.dir.perp_dot(delta);
    let inset = f.width * 0.5 - lateral.abs();
    let t0 = delta.dot(f.axis.dir);
    let t1 = (line.at(line.len, 0.) - end).dot(f.axis.dir);
    let start = t0.min(t1);
    ((0.0..=3.).contains(&inset) && (-0.1..=3.).contains(&start) && t0.max(t1) > 6.)
        .then_some((lateral, f.axis.len + start.max(0.)))
}

impl Shell {
    // Select an incoming run only when its final tread is one rise
    // below this landing and its centerline actually meets a side.
    pub(super) fn landing_finish(&self, points: &[Vec2], z: f32, rise: f32) -> usize {
        let mut matches = self
            .approaches
            .iter()
            .filter(|f| {
                let end = f.axis.at(f.axis.len, 0.);
                (f.top() + rise - z).abs() < 0.1
                    && (rise - f.rise).abs() < 0.1
                    && points
                        .iter()
                        .zip(points.iter().cycle().skip(1))
                        .any(|(&a, &b)| {
                            let delta = b - a;
                            let t = (end - a).dot(delta) / delta.magnitude2();
                            (0.0..=1.0).contains(&t) && (a + delta * t - end).magnitude() < 0.1
                        })
            })
            .map(|f| f.finish);
        let Some(id) = matches.next() else {
            return INHERIT;
        };
        if matches.all(|other| other == id) {
            id
        } else {
            INHERIT
        }
    }

    // Fill only a single missing rise above the floor, before the
    // validated run. Approximate the left end with a semicircle.
    fn starter(&mut self, flight: Flight, floor: f32) {
        if !flight.has_starter(floor) {
            return;
        }
        let r = flight.run * 0.5;
        let edge = flight.width * 0.5 + r;
        let z = flight.start;
        let point = |x, y| flight.axis.at(x, y);
        let mut ring = vec![
            point(-flight.run, -flight.width / 2.),
            point(0., -flight.width / 2.),
        ];
        for i in 0..=16 {
            let angle = i as f32 * std::f32::consts::PI / 16.;
            ring.push(point(-r + r * angle.cos(), edge + r * angle.sin()));
        }
        let center = point(-r, 0.);
        for (&a, &b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
            self.stairs.0.extend([
                world(center, z),
                world(a, z),
                world(b, z),
                world(center, floor),
                world(b, floor),
                world(a, floor),
            ]);
            self.stairs
                .quad(world(a, floor), world(b, floor), world(b, z), world(a, z));
        }
    }
    // Extrude a single closed profile. Pitch the underside between
    // the first and last step bottoms instead of exposing overlapping
    // boxes. The small beveled nosing stays within the previous tread.
    fn profiled_run(&mut self, f: Flight) -> bool {
        if f.n < 2 || f.finish == INHERIT {
            return false;
        }
        let projection = (f.run * 0.1).min(0.875);
        let thickness = (f.rise * 0.15).min(1.);
        let bevel = 0.125f32.min(thickness * 0.25);
        let mut side = vec![vec2(0., f.start - 1.)];
        for i in 0..f.n {
            let x = i as f32 * f.run;
            let z = f.start + (i + 1) as f32 * f.rise;
            let nose = x - projection;
            side.extend([
                vec2(x, z - thickness),
                vec2(nose + bevel, z - thickness),
                vec2(nose, z - thickness + bevel),
                vec2(nose, z - bevel),
                vec2(nose + bevel, z),
                vec2(x + f.run, z),
            ]);
        }
        side.push(vec2(f.n as f32 * f.run, f.top() - f.rise - 1.));
        let flat: Vec<_> = side.iter().flat_map(|p| [p.x as f64, p.y as f64]).collect();
        let Ok(indices) = earcutr::earcut(&flat, &[], 2) else {
            return false;
        };
        if indices.len() != 3 * (side.len() - 2) {
            return false;
        }
        let v = |p: Vec2, sign: f32| world(f.axis.at(p.x, f.width * sign * 0.5), p.y);
        for &[a, b, c] in indices.as_chunks::<3>().0 {
            self.stairs.0.extend([a, b, c].map(|i| v(side[i], -1.)));
            self.stairs.0.extend([c, b, a].map(|i| v(side[i], 1.)));
        }
        for (&a, &b) in side.iter().zip(side.iter().cycle().skip(1)) {
            self.stairs.quad(v(a, -1.), v(b, -1.), v(b, 1.), v(a, 1.));
        }
        true
    }

    pub(super) fn stair(&mut self, flight: Flight, floor: f32) {
        let Flight {
            axis,
            width,
            start,
            run,
            rise,
            n,
            finish,
            ..
        } = flight;
        self.stair_ids.resize(self.stairs.0.len() / 3, INHERIT);
        self.starter(flight, floor);
        if !self.profiled_run(flight) {
            for j in 0..n {
                let x = j as f32 * run;
                let z = start + (j + 1) as f32 * rise;
                self.stairs
                    .solid(axis, width, [x, x + run], [z - rise - 1.; 2], [z; 2]);
            }
        }
        self.stair_ids.resize(self.stairs.0.len() / 3, finish);
    }

    // A narrow skirt follows the pitch on the closed side. Keep the
    // bottom inside the tread profile and stop at the landing.
    pub(super) fn stair_skirts(&mut self, f: Flight, floor: f32, walls: &[crate::model::Wall]) {
        if f.n < 4 || f.finish == INHERIT {
            return;
        }
        for side in [-1., 1.] {
            let meets = |flight: Flight| walls.iter().any(|w| flight.against_wall(side, w));
            if !meets(f) {
                continue;
            }
            // Only the straight edge of a rounded starter can continue
            // against this wall. Check the extra span before extending.
            let mut first = 0.;
            if side < 0. && f.has_starter(floor) {
                let axis = Line {
                    origin: f.axis.at(-f.run, 0.),
                    len: f.axis.len + f.run,
                    ..f.axis
                };
                if meets(Flight {
                    axis,
                    start: f.start - f.rise,
                    n: f.n + 1,
                    ..f
                }) {
                    first = -f.run;
                }
            }
            let axis = Line {
                origin: f.axis.at(0., side * (f.width * 0.5 - 0.35)),
                ..f.axis
            };
            let height = f.rise + 1.5;
            self.stairs.solid(
                axis,
                0.75,
                [first, axis.len],
                [if first < 0. { floor } else { f.start }, f.top()],
                [
                    if first < 0. {
                        f.start + 1.5
                    } else {
                        f.start + height
                    },
                    f.top() + height,
                ],
            );
            self.stair_ids.resize(self.stairs.0.len() / 3, f.finish);
        }
    }

    // A return landing may divide one straight side into an incoming
    // flight, a short exposed edge over the well and an outgoing flight.
    // Identify both neighbors in plan and elevation before adding a rail.
    pub(super) fn landing_guard(&mut self, points: &[Vec2], z: f32, rise: f32) {
        let n = points.len();
        if n < 6 {
            return;
        }
        for i in 0..n {
            let [a, b, c, d] = [0, 1, 2, 3].map(|k| points[(i + k) % n]);
            let len = (c - b).magnitude();
            if !(6.0..=120.).contains(&len) {
                continue;
            }
            let dir = (c - b) / len;
            if [b - a, d - c]
                .iter()
                .any(|v| v.dot(dir) < 10. || v.perp_dot(dir).abs() > 0.05)
            {
                continue;
            }
            let meets = |left: Vec2, right: Vec2, incoming: bool| {
                self.approaches.iter().any(|f| {
                    let (end, level) = if incoming {
                        (f.axis.at(f.axis.len, 0.), f.top() + rise)
                    } else {
                        (f.axis.origin, f.start)
                    };
                    (level - z).abs() < 0.1
                        && f.axis.dir.dot(dir).abs() < 0.01
                        && ((left + right) * 0.5 - end).magnitude() < 2.
                        && ((right - left).magnitude() - f.width).abs() < 4.
                })
            };
            if (meets(a, b, true) && meets(c, d, false))
                || (meets(a, b, false) && meets(c, d, true))
            {
                self.stair_guard(
                    Line {
                        origin: b,
                        dir,
                        len,
                    },
                    z,
                );
            }
        }
    }

    // In a stacked stairwell, the guard belongs to the rising flight
    // but the rim below it faces the lower one. Match the entire side
    // and the last rise before carrying a common finish over the rim.
    fn stacked_finish(&self, line: Line, z: f32, upper: Flight) -> Option<usize> {
        if upper.finish == INHERIT {
            return None;
        }
        let mut found = false;
        for &lower in &self.approaches {
            if (lower.top() + lower.rise - z).abs() > 0.1
                || line.dir.perp_dot(lower.axis.dir).abs() > 0.001
            {
                continue;
            }
            let delta = line.origin - lower.axis.origin;
            let a = delta.dot(lower.axis.dir);
            let b = (line.at(line.len, 0.) - lower.axis.origin).dot(lower.axis.dir);
            if a.min(b).abs() > 5.
                || (a.max(b) - lower.axis.len).abs() > 5.
                || (lower.axis.dir.perp_dot(delta).abs() - lower.width * 0.5).abs() > 5.
            {
                continue;
            }
            if lower.finish != upper.finish {
                return None;
            }
            found = true;
        }
        found.then_some(upper.finish)
    }

    // A single guard can be split at a change in the ceiling above
    // the opening. Require continuous coverage at a common sill.
    pub(super) fn split_guard(&mut self, line: Line, holes: &[Opening]) {
        let mut spans: Vec<_> = holes
            .iter()
            .filter(|o| o.kind == 54 && o.high - o.low > 60. && o.low > -2.)
            .collect();
        if !(2..=64).contains(&spans.len()) {
            return;
        }
        spans.sort_by(|a, b| a.left.total_cmp(&b.left));
        let z = spans[0].low;
        let mut end = 0f32;
        for o in spans {
            if o.left > end + 0.02
                || (o.low - z).abs() > 0.02
                || (o.left < 0. && o.right > line.len)
            {
                return;
            }
            end = end.max(o.right);
        }
        if end < line.len - 0.02 {
            return;
        }
        for &f in &self.approaches {
            let delta = line.origin - f.axis.origin;
            let lateral = f.axis.dir.perp_dot(delta);
            let a = delta.dot(f.axis.dir);
            let b = (line.at(line.len, 0.) - f.axis.origin).dot(f.axis.dir);
            if line.dir.perp_dot(f.axis.dir).abs() < 0.001
                && (lateral.abs() - f.width * 0.5).abs() < 3.
                && (f.start - z).abs() <= f.rise + 1.
                && a.min(b).abs() < 5.
                && (a.max(b) - f.axis.len).abs() < 5.
            {
                if let Some(id) = self.stacked_finish(line, z, f) {
                    self.guarded_rims.push((line, z, id));
                }
                sloping_guard(&mut self.guards, f, lateral, f.axis.len);
                return;
            }
        }
        self.stair_guard(line, z);
    }

    // The structural deck sits just below the finished floor. Require
    // both ends of a rim to follow a guard receiving a matching flight.
    pub(super) fn rim_finish(&self, a: Vec2, b: Vec2, z: f32) -> usize {
        let edge = b - a;
        let mut finish = None;
        for &(line, level, id) in &self.guarded_rims {
            if !(-0.05..=2.).contains(&(level - z)) || edge.perp_dot(line.dir).abs() > 0.05 {
                continue;
            }
            if [a, b].into_iter().all(|p| {
                let v = p - line.origin;
                v.perp_dot(line.dir).abs() <= 3.
                    && (-3.0..=line.len + 3.).contains(&v.dot(line.dir))
            }) {
                if finish.is_some_and(|k| k != id) {
                    return INHERIT;
                }
                finish = Some(id);
            }
        }
        finish.unwrap_or(INHERIT)
    }

    // Only replace illustrative rails close to a stair. Never fill the
    // walkable width with bars, including when two flights meet a rail.
    pub(super) fn stair_guard(&mut self, line: Line, z: f32) -> bool {
        let mut gaps = Vec::new();
        let mut nearby = false;
        let mut finish = None;
        for &f in &self.approaches {
            if let Some(g) = f.gap(line, z) {
                gaps.push(g);
            }
            let end = f.axis.at(f.axis.len, 0.);
            let nearest = line.at((end - line.origin).dot(line.dir).clamp(0., line.len), 0.);
            if (end - nearest).magnitude() < f.width + 12. && (f.top() - z).abs() < 48. {
                nearby = true;
                if (f.top() + f.rise - z).abs() < 0.1 {
                    finish = Some(match finish {
                        Some(id) if id != f.finish => INHERIT,
                        _ => f.finish,
                    });
                }
            }
        }
        if gaps.is_empty() && !nearby {
            return false;
        }
        if gaps.is_empty() {
            let mut continuations = self
                .approaches
                .iter()
                .filter_map(|&f| return_side(f, line, z).map(|(side, len)| (f, side, len)));
            if let Some((f, side, len)) = continuations.next()
                && continuations.next().is_none()
            {
                sloping_guard(&mut self.guards, f, side, len);
            }
        }
        if let Some(id) = finish
            && id != INHERIT
        {
            self.guarded_rims.push((line, z, id));
        }
        gaps.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut x = 0.;
        for (a, b) in gaps.into_iter().chain([(line.len, line.len)]) {
            if a - x > 5. {
                handrail(&mut self.guards, line, [x, a], [z + 34.; 2]);
                let count = (((a - x) / 4.5).ceil() as usize).clamp(2, 256);
                for i in 0..=count {
                    let center = x + 1.5 + (a - x - 3.) * i as f32 / count as f32;
                    let width = if i == 0 || i == count { 3. } else { 1. };
                    self.guards.solid(
                        line,
                        width,
                        [center - width / 2., center + width / 2.],
                        [z; 2],
                        [z + 34.; 2],
                    );
                }
            }
            x = x.max(b);
        }
        true
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rail_is_closed_and_balusters_meet_the_extended_return() {
        let axis = Line {
            origin: vec2(0., 0.),
            dir: Vec2::unit_x(),
            len: 30.,
        };
        let mut rail = Batch::default();
        handrail(&mut rail, axis, [0., 32.], [41., 62.]);
        let pts = &rail.0;
        assert!(pts.contains(&world(axis.at(32., 0.4), 64.)));
        assert!(!pts.contains(&world(axis.at(32., 1.25), 64.)));
        let key = |p: Vec3| [p.x.to_bits(), p.y.to_bits(), p.z.to_bits()];
        let mut edges = std::collections::BTreeMap::new();
        for &[a, b, c] in pts.as_chunks::<3>().0 {
            assert!((b - a).cross(c - a).magnitude2() > 0.);
            for (u, v) in [(a, b), (b, c), (c, a)] {
                *edges.entry((key(u), key(v))).or_insert(0) += 1;
            }
        }
        for (&(a, b), &count) in &edges {
            assert_eq!(count, 1);
            assert_eq!(edges.get(&(b, a)), Some(&1));
        }
        let f = Flight {
            axis,
            width: 36.,
            start: 0.,
            run: 10.,
            rise: 7.,
            n: 3,
            finish: 7,
            rounded_start: false,
        };
        let mut guard = Batch::default();
        sloping_guard(&mut guard, f, 16., 32.);
        let posts = &guard.0[pts.len()..];
        assert_eq!(posts.len(), 6 * 36);
        for post in posts.as_chunks::<36>().0 {
            let high = post.iter().filter(|p| p.y > 34. * 0.0254);
            assert!(high.clone().count() > 0);
            for p in high {
                assert!((p.y - (41. * 0.0254 + p.x * 21. / 32.)).abs() < 0.00001);
            }
        }
    }

    #[test]
    fn skirt_needs_a_continuous_wall_at_the_tread_ends() {
        let f = Flight {
            axis: Line {
                origin: vec2(0., 0.),
                dir: Vec2::unit_y(),
                len: 90.,
            },
            width: 36.,
            start: 1.,
            run: 9.,
            rise: 7.,
            n: 10,
            finish: 9,
            rounded_start: false,
        };
        let mut wall = crate::model::Wall {
            origin: [21., 100.],
            direction: [0., -1.],
            length: 120.,
            depth: 6.,
            profiles: [0., 80.]
                .map(|h| crate::model::Profile {
                    along: [-3., 123.],
                    heights: [h, h],
                })
                .to_vec(),
            openings: vec![],
        };
        let mut shell = Shell::default();
        shell.stair_skirts(f, 0., std::slice::from_ref(&wall));
        assert_eq!(shell.stair_ids, [9; 12]);
        assert!(
            shell
                .stairs
                .0
                .iter()
                .all(|p| p.x > 17. * 0.0254 && p.x < 18.1 * 0.0254)
        );
        assert!(!f.against_wall(1., &wall));
        let starter = Flight {
            rounded_start: true,
            start: 7.,
            ..f
        };
        let mut extended = Shell::default();
        extended.stair_skirts(starter, 0., std::slice::from_ref(&wall));
        assert!(
            extended
                .stairs
                .0
                .iter()
                .any(|p| p.z > 8.9 * 0.0254 && p.y == 0.)
        );
        let mut short = wall.clone();
        short.profiles.iter_mut().for_each(|p| p.along[1] = 100.);
        let mut normal = Shell::default();
        normal.stair_skirts(starter, 0., &[short]);
        assert_eq!(normal.stair_ids, [9; 12]);
        assert!(normal.stairs.0.iter().all(|p| p.z <= 0.));
        wall.origin = [-21., -10.];
        wall.direction = [0., 1.];
        assert!(f.against_wall(1., &wall));
        assert!(!f.against_wall(-1., &wall));
        let mut open = Shell::default();
        open.stair_skirts(
            Flight {
                finish: INHERIT,
                ..f
            },
            0.,
            std::slice::from_ref(&wall),
        );
        open.stair_skirts(f, 0., &[]);
        assert!(open.stairs.0.is_empty());
        wall.origin = [21., 100.];
        wall.direction = [0., -1.];
        wall.origin[0] += 2.;
        assert!(!f.against_wall(-1., &wall));
        wall.origin[0] -= 2.;
        wall.openings.push(crate::model::Opening {
            kind: OpeningKind::Door,
            sections: vec![[20., 0., 78.], [50., 0., 78.]],
        });
        assert!(!f.against_wall(-1., &wall));
        wall.openings.clear();
        wall.profiles[1].heights = [30.; 2];
        assert!(!f.against_wall(-1., &wall));
    }

    #[test]
    fn clipped_guard_ends_can_have_off_wall_centers() {
        assert!(end_void(92., 20., 90.));
        assert!(end_void(-2., 20., 90.));
        assert!(!end_void(100., 20., 90.));
        assert!(!end_void(-5., 10., 90.));
        assert!(!end_void(94., 22., 90.));
        assert!(!end_void(f32::NAN, 14., 90.));
    }
    #[test]
    fn starter_requires_a_hint_and_a_single_missing_rise() {
        let mut data = [0u8; 160];
        let t = 150;
        data[t - 71] = 1;
        data[t - 62..t - 54].copy_from_slice(&54f64.to_le_bytes());
        assert!(!starter_hint(&data, t, 40., 10.));
        data[t - 66] = 2;
        assert!(starter_hint(&data, t, 40., 10.));
        assert!(!starter_hint(&data, t, 55., 10.));
        let flight = Flight {
            axis: Line {
                origin: vec2(0., 0.),
                dir: Vec2::unit_y(),
                len: 50.,
            },
            start: 127.,
            run: 10.,
            width: 40.,
            rise: 7.,
            n: 5,
            finish: 92,
            rounded_start: true,
        };
        let mut shell = Shell::default();
        shell.starter(flight, 127.);
        shell.starter(flight, 100.);
        shell.starter(
            Flight {
                rounded_start: false,
                ..flight
            },
            120.,
        );
        assert!(shell.stairs.0.is_empty());
        shell.stair(flight, 120.);
        let pts = &shell.stairs.0;
        assert!(pts.contains(&world(vec2(-30., -5.), 127.)));
        assert!(pts.contains(&world(vec2(20., -10.), 120.)));
        assert!(
            pts.iter()
                .all(|p| p.y >= 120. * 0.0254 && p.y <= 162. * 0.0254)
        );
        assert_eq!(shell.stair_ids, vec![92; pts.len() / 3]);
    }
    #[test]
    fn lower_rail_needs_a_newel_and_matching_sloped_wall() {
        let f = Flight {
            axis: Line {
                origin: vec2(10., 0.),
                dir: vec2(0., 1.),
                len: 90.,
            },
            width: 36.,
            start: -80.,
            run: 9.,
            rise: 7.,
            n: 10,
            finish: 10,
            rounded_start: false,
        };
        let mut wall = crate::model::Wall {
            origin: [-6., 90.],
            direction: [0., -1.],
            length: 90.,
            depth: 4.,
            profiles: vec![crate::model::Profile {
                along: [0., 81.],
                heights: [-18., -81.],
            }],
            openings: vec![],
        };
        let post = vec3(-6., 0., -80.);
        let mut batch = Batch::default();
        let walls = std::slice::from_ref(&wall);
        f.lower_guard(&mut batch, walls, &[]);
        f.lower_guard(&mut batch, walls, &[vec3(26., 0., -80.)]);
        f.lower_guard(&mut batch, walls, &[vec3(-6., 0., 20.)]);
        f.lower_guard(&mut batch, walls, &[post, post]);
        assert!(batch.0.is_empty());
        f.lower_guard(&mut batch, walls, &[post]);
        assert!(batch.0.len() > 20 * 36);
        assert!(batch.0.iter().all(|p| p.x < 0.));
        wall.profiles[0].heights = [-18.; 2];
        let n = batch.0.len();
        f.lower_guard(&mut batch, &[wall], &[post]);
        assert_eq!(n, batch.0.len());
    }
    #[test]
    fn split_rail_tracks_a_reversed_flight_side_but_never_bridges_a_gap() {
        let axis = Line {
            origin: vec2(10., 20.),
            dir: Vec2::unit_y(),
            len: 60.,
        };
        let f = Flight {
            axis,
            width: 36.,
            start: 7.,
            run: 10.,
            rise: 6.,
            n: 6,
            finish: 32,
            rounded_start: false,
        };
        let mut shell = Shell {
            approaches: vec![f],
            ..Default::default()
        };
        let side = Line {
            origin: axis.at(60., 18.),
            dir: -axis.dir,
            len: 60.,
        };
        let span = |left, right, high| Opening {
            kind: 54,
            left,
            right,
            low: 1.,
            high,
            style: Default::default(),
            spec: &[],
        };
        shell.split_guard(side, &[span(-3., 20., 82.), span(21., 63., 95.)]);
        assert!(shell.guards.0.is_empty());
        // The last segment is centered beyond the end of the wall.
        assert!(end_void(63., 18., side.len));
        shell.split_guard(
            side,
            &[
                span(20., 54., 95.),
                span(54., 72., 95.),
                span(-3., 20., 82.),
            ],
        );
        let v = &shell.guards.0;
        assert_eq!(v.len(), 36 * 12 + 12 * (RAIL_SECTION.len() - 1));
        assert!(v.contains(&world(axis.at(0., 19.25), 47.)));
        assert!(v.contains(&world(axis.at(60., 19.25), 83.)));
        assert!(v.contains(&world(axis.at(60., 18.4), 85.)));
        assert!(v.iter().all(|p| p.x < 0.));
    }

    #[test]
    fn stacked_stair_finish_requires_full_side_and_level_agreement() {
        let axis = Line {
            origin: vec2(0., 0.),
            dir: Vec2::unit_y(),
            len: 90.,
        };
        let upper = Flight {
            axis,
            width: 38.,
            start: 7.,
            run: 9.,
            rise: 6.,
            n: 10,
            finish: 24,
            rounded_start: false,
        };
        let lower = Flight {
            width: 33.,
            start: -65.,
            ..upper
        };
        let reversed = Line {
            origin: axis.at(93., 20.),
            dir: -axis.dir,
            len: 94.,
        };
        let mut shell = Shell {
            approaches: vec![lower, upper],
            ..Default::default()
        };
        assert_eq!(shell.stacked_finish(reversed, 1., upper), Some(24));
        assert_eq!(shell.stacked_finish(reversed, 2., upper), None);
        assert_eq!(
            shell.stacked_finish(
                Line {
                    len: 70.,
                    ..reversed
                },
                1.,
                upper
            ),
            None
        );
        assert_eq!(
            shell.stacked_finish(
                Line {
                    origin: axis.at(93., 2.),
                    ..reversed
                },
                1.,
                upper
            ),
            None
        );
        let span = |left, right| Opening {
            kind: 54,
            spec: &[],
            style: Default::default(),
            left,
            right,
            low: 1.,
            high: 96.,
        };
        shell.split_guard(reversed, &[span(-3., 45.), span(45., 99.)]);
        assert_eq!(
            shell.rim_finish(axis.at(1., 18.), axis.at(92., 18.), 0.),
            24
        );
        shell.approaches.push(Flight {
            finish: 96,
            ..lower
        });
        assert_eq!(shell.stacked_finish(reversed, 1., upper), None);
        shell.approaches = vec![upper];
        assert_eq!(shell.stacked_finish(reversed, 1., upper), None);
    }

    #[test]
    fn landing_rail_occupies_only_the_unserved_middle_segment() {
        let f = Flight {
            axis: Line {
                origin: vec2(18., 0.),
                dir: Vec2::unit_y(),
                len: 50.,
            },
            width: 36.,
            start: 0.,
            run: 10.,
            rise: 7.,
            n: 5,
            finish: 21,
            rounded_start: false,
        };
        let out = Flight {
            axis: Line {
                origin: vec2(82., 50.),
                dir: -Vec2::unit_y(),
                len: 50.,
            },
            start: 42.,
            ..f
        };
        let mut shell = Shell {
            approaches: vec![f],
            ..Default::default()
        };
        let mut ring = [
            vec2(0., 50.),
            vec2(36., 50.),
            vec2(64., 50.),
            vec2(100., 50.),
            vec2(100., 90.),
            vec2(0., 90.),
        ];
        shell.landing_guard(&ring, 42., 7.);
        shell.approaches.push(out);
        shell.landing_guard(&ring, 45., 7.);
        assert!(shell.guards.0.is_empty());
        for _ in 0..2 {
            shell.landing_guard(&ring, 42., 7.);
            assert!(!shell.guards.0.is_empty());
            assert!(
                shell
                    .guards
                    .0
                    .iter()
                    .all(|p| p.x >= 36. * 0.0254 && p.x <= 64. * 0.0254)
            );
            ring.reverse();
            ring.rotate_left(2);
            shell.guards.0.clear();
        }
    }

    #[test]
    fn guard_base_requires_one_finish_and_a_level_strip_at_the_sill() {
        let axis = Line {
            origin: vec2(0., 0.),
            dir: Vec2::unit_x(),
            len: 40.,
        };
        let rail = (axis, 99., 18);
        let low = [98.125; 2];
        let high = [99.; 2];
        assert_eq!(guard_base(&[rail], low, high), Some(18));
        assert_eq!(guard_base(&[], low, high), None);
        assert_eq!(guard_base(&[rail, (axis, 99., 19)], low, high), None);
        assert_eq!(guard_base(&[(axis, 99., INHERIT)], low, high), None);
        assert_eq!(guard_base(&[rail], [90.; 2], high), None);
        assert_eq!(guard_base(&[rail], [98., 98.5], high), None);
        assert_eq!(guard_base(&[rail], low, [99., 98.5]), None);
        assert_eq!(guard_base(&[rail], [97.; 2], [98.; 2]), None);
    }

    #[test]
    fn guarded_rim_takes_the_matching_flight_finish_only() {
        let f = Flight {
            axis: Line {
                origin: vec2(0., 0.),
                dir: Vec2::unit_y(),
                len: 30.,
            },
            width: 32.,
            start: 70.,
            run: 10.,
            rise: 7.,
            n: 3,
            finish: 64,
            rounded_start: false,
        };
        let rail = Line {
            origin: vec2(-40., 30.),
            dir: Vec2::unit_x(),
            len: 80.,
        };
        let mut shell = Shell {
            approaches: vec![f],
            ..Default::default()
        };
        let a = vec2(-39., 32.);
        let b = vec2(40., 32.);
        shell.stair_guard(rail, 93.);
        assert_eq!(shell.rim_finish(a, b, 92.), INHERIT);
        shell.stair_guard(rail, 98.);
        assert_eq!(shell.rim_finish(b, a, 97.), 64);
        assert_eq!(shell.rim_finish(a, b, 90.), INHERIT);
        assert_eq!(shell.rim_finish(a, vec2(120., 32.), 97.), INHERIT);
        assert_eq!(shell.rim_finish(a, vec2(39., 31.), 97.), INHERIT);
        shell.guarded_rims.push((rail, 98., 88));
        assert_eq!(shell.rim_finish(a, b, 97.), INHERIT);
    }

    #[test]
    fn short_return_connects_to_the_level_guard_only_at_its_upper_corner() {
        let f = Flight {
            axis: Line {
                origin: vec2(0., 0.),
                dir: Vec2::unit_x(),
                len: 30.,
            },
            width: 40.,
            start: 90.,
            rise: 7.,
            run: 10.,
            n: 3,
            finish: 17,
            rounded_start: false,
        };
        let guard = Line {
            origin: vec2(32., 18.),
            dir: Vec2::unit_x(),
            len: 48.,
        };
        assert_eq!(return_side(f, guard, 118.), Some((18., 32.)));
        assert_eq!(
            return_side(
                f,
                Line {
                    origin: vec2(80., 18.),
                    dir: -guard.dir,
                    ..guard
                },
                118.
            ),
            Some((18., 32.))
        );
        for o in [
            vec2(32., 0.),
            vec2(32., 22.),
            vec2(26., 18.),
            vec2(49., 18.),
        ] {
            assert!(return_side(f, Line { origin: o, ..guard }, 118.).is_none());
        }
        assert!(return_side(f, guard, 126.).is_none());
        let mut shell = Shell {
            approaches: vec![f],
            ..Default::default()
        };
        assert!(shell.stair_guard(guard, 118.));
        assert!(shell.guards.0.contains(&world(vec2(32., 18.4), 154.)));
        assert!(shell.guards.0.iter().all(|p| p.z < -16. * 0.0254));
    }
    #[test]
    fn beveled_run_has_one_closed_shell_at_the_original_rises() {
        let f = Flight {
            axis: Line {
                origin: vec2(0., 0.),
                dir: -Vec2::unit_x(),
                len: 36.,
            },
            width: 40.,
            start: 12.,
            run: 9.,
            rise: 7.,
            n: 4,
            finish: 62,
            rounded_start: false,
        };
        let mut shell = Shell::default();
        assert!(!shell.profiled_run(Flight { n: 1, ..f }));
        assert!(!shell.profiled_run(Flight {
            finish: INHERIT,
            ..f
        }));
        shell.stair(f, 12.);
        let pts = &shell.stairs.0;
        assert!(pts.contains(&world(f.axis.at(-0.875, 20.), 19. - 0.125)));
        for i in 1..=4 {
            assert!(pts.contains(&world(f.axis.at(9. * i as f32, -20.), 12. + 7. * i as f32)));
        }
        let key = |p: Vec3| [p.x.to_bits(), p.y.to_bits(), p.z.to_bits()];
        let mut edges = std::collections::BTreeMap::new();
        for &[a, b, c] in pts.as_chunks::<3>().0 {
            for (u, v) in [(key(a), key(b)), (key(b), key(c)), (key(c), key(a))] {
                *edges.entry((u, v)).or_insert(0) += 1;
            }
        }
        for (&(u, v), &count) in &edges {
            assert_eq!(count, 1);
            assert_eq!(edges.get(&(v, u)), Some(&1));
        }
        assert_eq!(shell.stair_ids, vec![62; pts.len() / 3]);
    }
    #[test]
    fn only_an_adjoining_run_can_color_the_landing() {
        let f = Flight {
            axis: Line {
                origin: vec2(0., 0.),
                dir: Vec2::unit_y(),
                len: 30.,
            },
            width: 36.,
            start: 70.,
            run: 10.,
            rise: 7.,
            n: 3,
            finish: 21,
            rounded_start: false,
        };
        let mut shell = Shell {
            approaches: vec![f],
            ..Default::default()
        };
        let p = [
            vec2(-30., 30.),
            vec2(30., 30.),
            vec2(30., 65.),
            vec2(-30., 65.),
        ];
        assert_eq!(shell.landing_finish(&p, 98., 7.), 21);
        assert_eq!(shell.landing_finish(&p, 93., 7.), INHERIT);
        assert_eq!(
            shell.landing_finish(&p.map(|v| v + vec2(80., 0.)), 98., 7.),
            INHERIT
        );
        shell.approaches.push(Flight { finish: 45, ..f });
        assert_eq!(shell.landing_finish(&p, 98., 7.), INHERIT);
    }

    #[test]
    fn guard_preserves_a_crossing_but_keeps_flanking_posts() {
        let f = Flight {
            axis: Line {
                origin: vec2(0., 0.),
                dir: Vec2::unit_y(),
                len: 30.,
            },
            width: 36.,
            start: 70.,
            run: 10.,
            rise: 7.,
            n: 3,
            finish: 1,
            rounded_start: false,
        };
        let rail = Line {
            origin: vec2(-40., 32.),
            dir: Vec2::unit_x(),
            len: 80.,
        };
        assert_eq!(f.gap(rail, 98.), Some((22., 58.)));
        assert!(f.gap(rail, 201.).is_none());
        assert!(f.gap(f.axis, 98.).is_none());
        let mut shell = Shell {
            approaches: vec![f],
            ..Default::default()
        };
        assert!(shell.stair_guard(rail, 98.));
        assert!(!shell.guards.0.is_empty());
        for tri in shell.guards.0.as_chunks::<3>().0 {
            assert!(
                tri.iter().all(|v| v.x <= -18. * 0.0254) || tri.iter().all(|v| v.x >= 18. * 0.0254)
            );
        }
        let short = Line {
            origin: vec2(-15., 32.),
            len: 30.,
            ..rail
        };
        let before = shell.guards.0.len();
        assert!(shell.stair_guard(short, 98.));
        assert_eq!(shell.guards.0.len(), before);
    }
}
