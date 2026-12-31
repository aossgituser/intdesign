//! CAD paths shared by window muntins and molding sections.
use super::*;
use std::f32::consts::TAU;

fn subdivisions(radius: f32, sweep: f32) -> usize {
    // Keep small radii smooth and cap work on large library shapes.
    let step = (0.08 / radius).sqrt().clamp(TAU / 192., TAU / 32.);
    ((sweep.abs() / step).ceil() as usize).clamp(2, 192)
}

// Start at the chord tuple (+50 in a standalone 31 or 40, +44 inline).
pub(super) fn edge(d: Data, arc: bool) -> Option<Vec<Vec2>> {
    // An optional inline extension separates the chord and the arc.
    // Never seek a marker inside it. The caller bounds d to this edge.
    let extra = d.len().checked_sub(if arc { 98 } else { 46 })?;
    match (d.get(45)?, extra) {
        (0, 0) | (1, 292 | 298) => {}
        _ => return None,
    }
    let chord = Line::read(d)?;
    let end = chord.at(chord.len, 0.);
    if !arc {
        return Some(vec![chord.origin, end]);
    }
    let d = d.get(extra..)?;
    let center = point(d, 46);
    let radius = f(d, 62);
    let angle = f(d, 70);
    let delta = f(d, 78) - angle;
    if !(0.001..20000.).contains(&radius)
        || !angle.is_finite()
        || !(0.000001..=TAU + 0.001).contains(&delta.abs())
    {
        return None;
    }
    let sweep = match d.get(86)? {
        1 if delta < 0. => delta + TAU,
        0 if delta > 0. => delta - TAU,
        0 | 1 => delta,
        _ => return None,
    };
    let at = |a: f32| center + vec2(a.cos(), a.sin()) * radius;
    // Reject mismatched centers or angles before fitting the arc to a frame.
    if !((at(angle) - chord.origin).magnitude() < 0.02
        && (at(angle + sweep) - end).magnitude() < 0.02)
    {
        return None;
    }
    let n = subdivisions(radius, sweep);
    let mut path = vec![chord.origin];
    path.extend((1..n).map(|i| at(angle + sweep * i as f32 / n as f32)));
    path.push(end);
    Some(path)
}

pub(super) fn ellipse(d: Data) -> Option<Vec<Vec2>> {
    let t = d.get(d.len().checked_sub(48)?..)?;
    let axis = Line::read(t)?;
    let a = axis.len * 0.5;
    let b = f(t, 40) * 0.5;
    if !(0.001..10000.).contains(&b) {
        return None;
    }
    let n = subdivisions(a.max(b), TAU);
    let mut path: Vec<_> = (0..n)
        .map(|i| {
            let theta = i as f32 * TAU / n as f32;
            axis.at(a * (1. - theta.cos()), b * theta.sin())
        })
        .collect();
    path.push(path[0]);
    Some(path)
}
