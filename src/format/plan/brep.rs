//! Open CASCADE text shapes embedded in type 281 solids. Handle planar, single
//! loop faces with untransformed edges. Shape numbers count backwards from N.
use super::*;

enum Shape {
    Vertex(Vec3),
    Edge(usize, usize),
    Wire(Vec<Vec3>),
    Face(usize, bool),
    Other,
}

fn references(line: &str) -> Option<Vec<(usize, bool)>> {
    let mut words = line.split_whitespace();
    let mut refs = vec![];
    while let Some(token) = words.next() {
        let reverse = token.starts_with('-');
        if !(reverse || token.starts_with('+')) || words.next()? != "0" || refs.len() >= 4096 {
            return None;
        }
        refs.push((token[1..].parse().ok()?, reverse));
    }
    Some(refs)
}

fn face(points: &[Vec3], reverse: bool, vertices: &mut Vec<Vec3>) -> Option<()> {
    // Choose an orthonormal in-plane basis, including for vertical faces.
    let a = points[0];
    let u = (points[1] - a).normalize();
    let n = points
        .iter()
        .skip(2)
        .map(|&b| u.cross(b - a))
        .find(|p| p.magnitude2() > 1e-10)?
        .normalize();
    let v = n.cross(u);
    if points.iter().any(|&p| (p - a).dot(n).abs() > 0.0001) {
        return None;
    }
    let flat: Vec<_> = points
        .iter()
        .flat_map(|p| [p.dot(u) as f64, p.dot(v) as f64])
        .collect();
    let area: f32 = points
        .iter()
        .zip(points.iter().cycle().skip(1))
        .map(|(&p, &q)| (p - a).cross(q - a).dot(n))
        .sum();
    for &[i, j, k] in earcutr::earcut(&flat, &[], 2).ok()?.as_chunks::<3>().0 {
        let order = if (area < 0.) ^ reverse {
            [k, j, i]
        } else {
            [i, j, k]
        };
        vertices.extend(order.map(|idx| points[idx]));
    }
    Some(())
}

// The seven binary shape flags terminate the variable attribute section.
// A face with a stored triangulation can have no blank line before them.
fn children(block: &str) -> Option<Vec<(usize, bool)>> {
    let mut tail = block;
    while let Some((line, rest)) = tail.split_once('\n') {
        let flags = line.trim();
        if flags.len() == 7 && flags.bytes().all(|v| matches!(v, b'0' | b'1')) {
            return references(rest);
        }
        tail = rest;
    }
    None
}

fn topology(d: Data<'_>) -> Option<(&str, usize)> {
    let len = u(d, 71);
    if d.get(70) != Some(&1) || len > 8 * 1024 * 1024 {
        return None;
    }
    let (stream, rest) = d.get(75..)?.split_at_checked(len)?;
    let [0, lo, hi, ..] = *rest else { return None };
    if !stream.starts_with(b"\nCASCADE Topology ") || stream.contains(&0) {
        return None;
    }
    let text = std::str::from_utf8(after(stream, b"\nTShapes ")?).ok()?;
    Some((text, u16::from_le_bytes([lo, hi]) as usize))
}

pub(super) fn read(
    d: Data,
    batch: &mut Batch,
    ids: &mut Vec<usize>,
    lib: &symbols::Library,
) -> Option<()> {
    let (text, material) = topology(d)?;
    let (count, text) = text.split_once('\n')?;
    let count = count.trim().parse::<usize>().ok()?;
    if !(1..=65536).contains(&count) {
        return None;
    }
    let mut shapes: Vec<_> = (0..=count).map(|_| Shape::Other).collect();
    let mut blocks = text.split('*');
    let start = batch.0.len();
    let color = lib.color(material);
    for id in (1..=count).rev() {
        let block = blocks.next()?.trim_start();
        let mut lines = block.lines();
        let kind = lines.next()?.trim();
        let refs = || children(block);
        shapes[id] = match kind {
            "Ve" => {
                let mut xyz = lines.nth(1)?.split_whitespace();
                let mut value = || xyz.next()?.parse::<f32>().ok();
                let p = world(vec2(value()?, value()?), value()?);
                if !(p.magnitude() < 25000. && p.y.abs() < 100.) {
                    return None;
                }
                Shape::Vertex(p)
            }
            "Ed" => {
                let refs = refs()?;
                let [(a, rev), (b, other)] = refs[..] else {
                    return None;
                };
                if rev == other {
                    return None;
                }
                if rev {
                    Shape::Edge(b, a)
                } else {
                    Shape::Edge(a, b)
                }
            }
            "Wi" => {
                // A wire can list its edges in either traversal order.
                // Follow oriented endpoints and reject disconnected loops.
                let mut links = std::collections::HashMap::new();
                let mut first = None;
                for (edge, rev) in refs()? {
                    let Shape::Edge(a, b) = *shapes.get(edge)? else {
                        return None;
                    };
                    let (from, to) = if rev { (b, a) } else { (a, b) };
                    first.get_or_insert(from);
                    if links.insert(from, to).is_some() {
                        return None;
                    }
                }
                let mut points = Vec::with_capacity(links.len());
                let mut id = first?;
                while !links.is_empty() {
                    let Shape::Vertex(p) = *shapes.get(id)? else {
                        return None;
                    };
                    points.push(p);
                    id = links.remove(&id)?;
                }
                if points.len() < 3 || Some(id) != first {
                    return None;
                }
                Shape::Wire(points)
            }
            "Fa" => {
                let refs = refs()?;
                if let [(wire, reversed)] = refs[..] {
                    Shape::Face(wire, reversed)
                } else {
                    Shape::Other
                }
            }
            "Sh" => {
                for (id, reverse) in refs()? {
                    if let Some(Shape::Face(wire, flip)) = shapes.get(id)
                        && let Some(Shape::Wire(points)) = shapes.get(*wire)
                    {
                        face(points, reverse ^ *flip, &mut batch.0);
                        batch.1.resize(batch.0.len(), color);
                        ids.resize(batch.0.len() / 3, material);
                    }
                }
                Shape::Other
            }
            _ => Shape::Other,
        }
    }
    (batch.0.len() > start).then_some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn triangulation_does_not_hide_face_references() {
        for mid in ["", "2  15"] {
            let block = format!("Fa\n0 1e-07 11 0\n{mid}\n0101000\n-5 0 ");
            assert_eq!(children(&block), Some(vec![(5, true)]));
        }
        assert_eq!(
            children("Wi\n\n0100000\n+9 0 \n-2 0 "),
            Some(vec![(9, false), (2, true)])
        );
        assert!(children("Wi\n\n0102000\n+9 0 ").is_none());
        assert!(children("Wi\n\n0100000\n+9 1 ").is_none());
    }

    #[test]
    fn material_follows_the_counted_topology_field() {
        let stream = b"\nCASCADE Topology V3\nTShapes 1\n";
        let mut d = vec![0; 70];
        d.push(1);
        d.extend((stream.len() as u32).to_le_bytes());
        d.extend(stream);
        d.extend([0, 12, 1]);
        assert_eq!(topology(&d), Some(("1\n", 268)));
        for end in 0..d.len() {
            assert!(topology(&d[..end]).is_none());
        }
        d[71] -= 1;
        assert!(topology(&d).is_none());
        d[71..75].fill(0);
        d.extend(b"\nTShapes 12\n\0xx");
        assert!(topology(&d).is_none());
    }
}
