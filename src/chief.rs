mod details;
pub mod materials;
mod rebuild;
use anyhow::{Context, Result, ensure};
use atelier::{
    document::{self, Document},
    edit::{History, Target},
    library::{Furniture, Item},
    model::{Floor, OpeningKind},
};
use image::{Rgb, RgbImage};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Room {
    pub name: String,
    pub floor: usize,
    pub pivot: [f64; 3],
    pub width: f64,
    pub depth: f64,
    // Coordinates in metres, relative to room centre. Positive z points down the plan.
    #[serde(skip)]
    pub(crate) details: Vec<Piece>,
    pub lines: Vec<([f64; 2], [f64; 2], usize)>,
}
pub struct House {
    pub doc: Document,
    pub first: usize,
    pub rooms: Vec<Room>,
}
// Projviewer assigns finish indices only to nonempty triangle batches.
fn source_parts(model: &three_d_asset::Model) -> usize {
    model.geometries.iter().filter(|part| matches!(
        &part.geometry, three_d_asset::Geometry::Triangles(mesh) if mesh.triangle_count() > 0
    )).count()
}

impl House {
    pub fn identity(&self) -> String {
        format!(
            "{}:{}",
            self.doc.source_digest(),
            self.doc.selected_plan().unwrap_or_default()
        )
    }
    pub fn read(path: &Path, plan: Option<&str>) -> Result<Self> {
        ensure!(
            atelier::import::ext(path) == "caproj",
            "Choose a Chief Architect .CAproj archive"
        );
        let o = document::open(path, plan)?;
        let rooms: Vec<_> = o.project.floors.iter().flat_map(rooms).collect();
        ensure!(
            !rooms.is_empty(),
            "No rooms with usable dimensions in this plan"
        );
        Ok(Self {
            doc: o.document,
            first: source_parts(&o.project.model),
            rooms,
        })
    }
    pub fn apply(&self, room: &Room, design: &Design) -> Result<(Document, History)> {
        let mut doc = self.doc.clone();
        let mut history = History::interior();
        let mut part = self.first;
        let mut count = 0;
        for (row, p) in design.items.iter().enumerate().filter(|(_, p)| p.include) {
            if let Some(face) = design.replacement(row, p, room, &doc)? {
                ensure!(history.remove_item(face), "Duplicate replacement");
            }
            let kind = p
                .kind()
                .context("Select a furniture type for every included item")?;
            let [x, z] = p.at;
            ensure!(
                x.abs() <= room.width / 2.
                    && z.abs() <= room.depth / 2.
                    && (0.0..=10.).contains(&p.lift),
                "Outside room: {}",
                p.name
            );
            let [a, b, c] = room.pivot;
            let (object, mesh) = doc.insert_item(
                Item::furniture(kind),
                room.floor,
                [a + x, b + p.lift, c + z],
                1.,
            )?;
            let face = Target { object, part };
            history.record_insertion(face);
            let mut props = history.get(face);
            props.placement.yaw = p.turn;
            let base = kind.size();
            props.placement.scale = std::array::from_fn(|i| p.size[i] / base[i]);
            ensure!(
                atelier::edit::valid(props),
                "Check dimensions or rotation for {}",
                p.name
            );
            history.apply(face, props);
            ensure!(
                history.placement(object) == props.placement,
                "Placement rejected for {}",
                p.name
            );
            for g in &mesh.geometries {
                let t = Target { object, part };
                let mut f = history.get(t);
                let base = g.material_index.map(|i| mesh.materials[i].albedo);
                if !kind.studio() || base.is_some_and(|b| [b.r, b.g, b.b] == [255; 3]) {
                    f.finish.tint = p.rgb;
                }
                f.finish.solid_colour = !kind.studio();
                history.apply(t, f);
                ensure!(
                    history.finish(part) == f.finish,
                    "Tint rejected for {}",
                    p.name
                );
                part += 1;
            }
            count += 1;
        }
        let mut seen = Vec::new();
        for request in design.materials.iter().filter(|r| !r.skip) {
            ensure!(
                !seen.contains(&request.surface),
                "Choose one finish per surface"
            );
            seen.push(request.surface);
            for (location, id) in request.resolve(&doc, room) {
                match location {
                    materials::Location::Layer(at) => doc.set_layer(at, id)?,
                    materials::Location::Part(target) => {
                        if !history.present(target.object) {
                            continue;
                        }
                        let mut props = history.get(target);
                        props.finish.plan_material = Some(id);
                        ensure!(history.apply(target, props), "Rejected material assignment");
                    }
                }
                count += 1;
            }
        }
        ensure!(count > 0, "Include furniture or match a supported finish");
        Ok((doc, history))
    }
}

pub fn rooms(f: &Floor) -> Vec<Room> {
    f.rooms
        .iter()
        .filter_map(|r| {
            let [width, depth] = r.extent.map(f64::from);
            if ![width, depth].iter().all(|n| (0.1..1000.).contains(n)) {
                return None;
            }
            let pivot = [
                r.center.x as f64,
                r.center.y as f64 - 1.524,
                r.center.z as f64,
            ];
            let mut lines = vec![];
            for w in &f.walls {
                let pos = |t: f64| {
                    [
                        (w.origin[0] + w.direction[0] * t) * 0.0254 - pivot[0],
                        -(w.origin[1] + w.direction[1] * t) * 0.0254 - pivot[2],
                    ]
                };
                let a = pos(0.);
                let b = pos(w.length);
                if (0..2).any(|i| {
                    let bound = [width, depth][i] * 0.5 + 0.35;
                    a[i].min(b[i]) > bound || a[i].max(b[i]) < -bound
                }) {
                    continue;
                }
                lines.push((a, b, 0));
                for o in &w.openings {
                    if let (Some(u), Some(v)) = (o.sections.first(), o.sections.last()) {
                        lines.push((
                            pos(u[0]),
                            pos(v[0]),
                            if matches!(o.kind, OpeningKind::Window) {
                                1
                            } else {
                                2
                            },
                        ));
                    }
                }
            }
            let mut room = Room {
                details: vec![],
                name: r.name.trim().into(),
                floor: f.index,
                pivot,
                width,
                depth,
                lines,
            };
            room.details = f
                .walls
                .iter()
                .flat_map(|w| details::wall_details(&room, w))
                .collect();
            Some(room)
        })
        .collect()
}
impl Room {
    pub fn demo() -> Self {
        Self {
            details: vec![],
            name: "Living room".into(),
            floor: 1,
            pivot: [0.; 3],
            width: 5.,
            depth: 4.,
            lines: vec![
                ([-2.5, -2.], [2.5, -2.], 0),
                ([2.5, -2.], [2.5, 2.], 0),
                ([2.5, 2.], [-2.5, 2.], 0),
                ([-2.5, 2.], [-2.5, -2.], 0),
                ([-1.7, -2.], [1.7, -2.], 1),
                ([1.3, 2.], [2.2, 2.], 2),
            ],
        }
    }
    pub fn scale(&self) -> f64 {
        900. / self.width.max(self.depth)
    }
    pub fn wire(&self) -> RgbImage {
        let mut im = RgbImage::from_pixel(1024, 1024, Rgb([253, 252, 248]));
        let s = self.scale();
        for k in 0..3 {
            for &(a, b, t) in &self.lines {
                if t != k {
                    continue;
                }
                let color = Rgb([[39, 53, 49], [55, 148, 183], [208, 119, 62]][t]);
                let span = ((a[0] - b[0]).abs().max((a[1] - b[1]).abs()) * s)
                    .ceil()
                    .clamp(1., 50000.) as usize;
                for j in 0..=span {
                    let q = |i: usize| {
                        ((a[i] + (b[i] - a[i]) * j as f64 / span as f64) * s + 512.).round() as i64
                    };
                    let (x, y) = (q(0), q(1));
                    if !(6..1018).contains(&x) || !(6..1018).contains(&y) {
                        continue;
                    }
                    let d = if t == 0 { 3 } else { 5 };
                    for dx in -d..=d {
                        for dy in -d..=d {
                            im.put_pixel((x + dx) as u32, (y + dy) as u32, color)
                        }
                    }
                }
            }
        }
        im
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct Design {
    #[serde(default)]
    pub replacements: std::collections::BTreeMap<usize, usize>,
    pub items: Vec<Piece>,
    pub finishes: Vec<String>,
    #[serde(default)]
    pub materials: Vec<materials::Request>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Piece {
    pub name: String,
    pub model: String,
    pub rgb: [u8; 3],
    pub at: [f64; 2],
    pub lift: f64,
    pub turn: f64,
    pub size: [f64; 3],
    pub include: bool,
}
impl Piece {
    pub fn kind(&self) -> Option<Furniture> {
        Furniture::ALL.into_iter().find(|k| k.label() == self.model)
    }
    pub fn new(k: Furniture) -> Self {
        Self {
            name: k.label().into(),
            model: k.label().into(),
            rgb: [166, 133, 105],
            at: [0., 0.],
            lift: 0.,
            turn: 0.,
            size: k.size(),
            include: true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn empty_mesh_does_not_shift_furniture_finishes() {
        let mut model = Item::furniture(Furniture::Chair).model().clone();
        let count = model.geometries.len();
        let mut empty = model.geometries[0].clone();
        empty.geometry = three_d_asset::Geometry::Triangles(Default::default());
        model.geometries.insert(0, empty);
        assert_eq!(source_parts(&model), count);
    }
}
