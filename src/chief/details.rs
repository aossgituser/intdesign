use super::*;
use Furniture::*;
use atelier::model::{ObjectId, Wall};
const M: f64 = 0.0254;

// The same solid strips used by the wall renderer exclude door and window
// holes. Clip to the selected room before adding independent paint skins.
pub(super) fn wall_details(room: &Room, w: &Wall) -> Vec<Piece> {
    let mut out = vec![];
    let extent = [room.width / 2., room.depth / 2.];
    let n = usize::from(w.direction[0].abs() > 0.99999);
    let t = 1 - n;
    if w.direction[n].abs() > 0.00001 {
        return out;
    }
    let start = [
        w.origin[0] * M - room.pivot[0],
        -w.origin[1] * M - room.pivot[2],
    ];
    let sign = start[n].signum();
    let edge = extent[n];
    let half = w.profiles.first().map_or(w.depth / 2., |p| -p.along[0]) * M;
    if !(0.02..0.45).contains(&half) || (start[n].abs() - half - edge).abs() > 0.025 {
        return out;
    }
    let limit = extent[t];
    let along = |x: f64| start[t] + x * M * [w.direction[0], -w.direction[1]][t];
    let span = |a, b| {
        let (a, b) = (along(a), along(b));
        (a.min(b).max(-limit), a.max(b).min(limit))
    };
    let pos = |offset: f64, mid: f64| {
        let mut p = [0.; 2];
        p[n] = sign * (edge - offset);
        p[t] = mid;
        p
    };
    let turn = if n == 0 { 0. } else { 90. };
    let base = room.pivot[1];
    let mut top = 0f64;
    w.strips(|x, b, h| {
        let (lo, hi) = span(x[0], x[1]);
        let y = (b[0].max(b[1]) * M - base).max(0.023);
        let end = h[0].min(h[1]) * M - base;
        if hi - lo < 0.015 || end - y < 0.015 || end > 6. {
            return;
        }
        top = top.max(end);
        out.push(Piece {
            at: pos(0.003, (lo + hi) / 2.),
            lift: y,
            turn,
            size: [0.004, end - y, hi - lo],
            ..Piece::new(Paint)
        });
    });
    let mut windows = vec![];
    for o in &w.openings {
        if o.kind != OpeningKind::Window || o.sections.len() < 2 {
            continue;
        }
        let head = o
            .sections
            .iter()
            .map(|s| s[2] * M - base)
            .fold(0., f64::max);
        let (a, b) = span(o.sections[0][0], o.sections.last().unwrap()[0]);
        if head > 1.4 && b - a > 0.2 {
            windows.push((a, b, head))
        }
    }
    windows.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut groups: Vec<(f64, f64, f64)> = vec![];
    for (a, b, h) in windows {
        if let Some(last) = groups.last_mut()
            && a - last.1 < 0.20
        {
            last.1 = last.1.max(b);
            last.2 = last.2.max(h);
        } else {
            groups.push((a, b, h))
        }
    }
    for (a, b, h) in groups {
        let y = (top - 0.12).min(h + 0.31);
        if y < h + 0.02 {
            continue;
        }
        let left = (a - 0.24).max(-limit + 0.02);
        let right = (b + 0.24).min(limit - 0.02);
        let width = ((right - left) * 0.18).min(0.37);
        for mid in [left + width / 2., right - width / 2.] {
            out.push(Piece {
                at: pos(0.09, mid),
                turn,
                lift: 0.04,
                size: [0.11, y - 0.04, width],
                ..Piece::new(Drape)
            });
        }
        out.push(Piece {
            at: pos(0.09, (left + right) / 2.),
            turn,
            lift: y - 0.012,
            size: [0.028, 0.028, right - left],
            ..Piece::new(Rod)
        });
    }
    out
}

// Adjacent wall records can project onto the same face at a junction.
// Union only touching spans with identical elevations, keeping gaps open.
fn push_panel(pieces: &mut Vec<Piece>, mut p: Piece) {
    let t = usize::from(p.turn == 0.);
    let n = 1 - t;
    let mut i = 0;
    while i < pieces.len() {
        let q = &pieces[i];
        if q.kind() == Some(Paint)
            && q.turn == p.turn
            && q.at[n] == p.at[n]
            && q.lift == p.lift
            && (q.size[1] - p.size[1]).abs() < 1e-6
            && (q.at[t] - p.at[t]).abs() <= (q.size[2] + p.size[2]) / 2. + 1e-7
        {
            let lo = (q.at[t] - q.size[2] / 2.).min(p.at[t] - p.size[2] / 2.);
            let hi = (q.at[t] + q.size[2] / 2.).max(p.at[t] + p.size[2] / 2.);
            p.at[t] = (hi + lo) / 2.;
            p.size[2] = hi - lo;
            pieces.remove(i);
        } else {
            i += 1;
        }
    }
    pieces.push(p);
}

impl Design {
    pub fn decorate(&mut self, room: &Room, doc: &Document, colors: [[u8; 3]; 5]) {
        let text = self.finishes.join(" ").to_lowercase();
        let mentions = |words: &[&str]| words.iter().any(|s| text.contains(s));
        let has = |kind| self.items.iter().any(|p| p.kind() == Some(kind));
        let [wall, _, fabric, wood, accent] = colors;
        let mut added = vec![];
        for p in &room.details {
            let Some(k) = p.kind() else { continue };
            if has(k) {
                continue;
            }
            let rgb = match k {
                Paint if mentions(&["wall paint", "walls", "plaster", "limewash"]) => wall,
                Drape if mentions(&["curtain", "drape", "drapery"]) => fabric,
                Rod if mentions(&["curtain", "drape", "drapery"]) => wood.map(|c| c / 2),
                _ => continue,
            };
            let piece = Piece { rgb, ..p.clone() };
            if k == Paint {
                push_panel(&mut added, piece)
            } else {
                added.push(piece)
            }
        }
        let mut anchors = vec![];
        for (face, _) in doc.symbol_slots() {
            let id = face.object;
            if !matches!(id,ObjectId::Symbol{floor,..} if floor==room.floor)
                || anchors.iter().any(|(other, _, _, _, _)| *other == id)
            {
                continue;
            }
            let Some((a, turn, size)) = doc.symbol_frame(id) else {
                continue;
            };
            let [x, y, z] = std::array::from_fn(|i| a[i] - room.pivot[i]);
            if x.abs() >= room.width / 2. || z.abs() >= room.depth / 2. || y.abs() > 0.5 {
                continue;
            }
            anchors.push((
                id,
                doc.symbol_name(id).unwrap_or_default().to_lowercase(),
                [x, y, z],
                turn,
                size,
            ));
        }
        for (_, name, [x, y, z], turn, [depth, height, width]) in anchors {
            let pos = |front: f64, side: f64| {
                [
                    x + front * turn.cos() + side * turn.sin(),
                    z - front * turn.sin() + side * turn.cos(),
                ]
            };
            if (name.contains("sofa") || name.contains("couch"))
                && width > 1.3
                && depth > 0.55
                && !has(Cushion)
                && mentions(&["cushion", "throw pillow"])
            {
                for side in [-1., 1.] {
                    let rgb = if side > 0. && mentions(&["rust", "sienna", "terracotta"]) {
                        [154, 75, 46]
                    } else {
                        accent
                    };
                    added.push(Piece {
                        at: pos(-depth * 0.13, side * (width / 2. - 0.43)),
                        turn: turn.to_degrees() + side * 12.,
                        lift: y + height * 0.49,
                        rgb,
                        ..Piece::new(Cushion)
                    });
                }
            }
            if name.contains("coffee table") && depth >= 0.62 && width >= 0.78 {
                for (k, keys, front, side, lift, rgb) in [
                    (Book, "book", -0.12, -0.17, 0., wood),
                    (Book, "book", -0.12, -0.17, 0.032, fabric),
                    (Bowl, "bowl", 0.13, 0.16, 0., [163, 126, 85]),
                    (Vase, "vase", -0.14, 0.16, 0., wall),
                ] {
                    if !has(k) && text.contains(keys) {
                        added.push(Piece {
                            at: pos(front, side),
                            turn: turn.to_degrees(),
                            lift: y + height + lift,
                            rgb,
                            ..Piece::new(k)
                        });
                    }
                }
            }
        }
        self.items.extend(added.into_iter().filter(|p| {
            p.lift >= 0. && p.at[0].abs() <= room.width / 2. && p.at[1].abs() <= room.depth / 2.
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use atelier::model::{Opening, Profile};
    #[test]
    fn coplanar_spans_merge_without_covering_a_gap() {
        let mut parts = vec![];
        for x in [0., 0.75, 2., 0.] {
            push_panel(
                &mut parts,
                Piece {
                    at: [x, 2.],
                    turn: 90.,
                    ..Piece::new(Paint)
                },
            );
        }
        assert_eq!(parts.len(), 2);
        assert!(parts.iter().any(|p| p.size[2] == 1.75 && p.at[0] == 0.375));
    }

    #[test]
    fn wall_skins_respect_window_and_adjacent_rooms() {
        let mut room = Room::demo();
        room.depth = 100. * M;
        room.width = 120. * M;
        let wall = Wall {
            origin: [-100., 54.],
            direction: [1., 0.],
            length: 200.,
            depth: 8.,
            profiles: [0., 100.]
                .map(|h| Profile {
                    along: [-4., 204.],
                    heights: [h, h],
                })
                .to_vec(),
            openings: vec![Opening {
                kind: OpeningKind::Window,
                sections: vec![[80., 24., 80.], [120., 24., 80.]],
            }],
        };
        room.details = wall_details(&room, &wall);
        let mut d = Design {
            finishes: vec!["Walls and curtains".into()],
            ..Default::default()
        };
        let doc = Document::default();
        for _ in 0..2 {
            d.decorate(&room, &doc, [[175; 3]; 5])
        }
        assert_eq!(d.items.len(), 7);
        for p in d.items.iter().filter(|p| p.kind() == Some(Paint)) {
            assert!(p.at[0].abs() + p.size[2] / 2. <= room.width / 2. + 1e-6);
            if p.at[0].abs() < 0.01 {
                assert!(p.lift >= 80. * M || p.lift + p.size[1] <= 24. * M + 1e-6)
            }
        }
        assert_eq!(
            d.items.iter().filter(|p| p.kind() == Some(Drape)).count(),
            2
        );
    }
}
