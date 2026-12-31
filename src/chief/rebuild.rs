use super::*;
use Furniture::*;
use atelier::model::ObjectId;

fn compatible(k: Furniture, name: &str) -> bool {
    let text = name.to_ascii_lowercase();
    match k {
        Lounge => text.contains("sofa") || text.contains("couch"),
        Joinery => text.contains("coffee table"),
        _ => false,
    }
}
impl Design {
    // Replacement is opt-in and bound to the original floor and placement.
    // Never remove by label alone or accept removal instructions from vision.
    pub fn reconstruct(&mut self, room: &Room, doc: &Document) {
        for p in &mut self.items {
            if !p.include {
                continue;
            }
            let kind = match p.kind() {
                Some(Rug) => Carpet,
                Some(FloorLamp) => BrassLamp,
                Some(Planter) => Olive,
                Some(Cushion) => Pillow,
                Some(Drape) => Curtain,
                Some(Book) => Folio,
                Some(Table) if p.size[2] < 0.65 => Side,
                Some(CoffeeTable) => Joinery,
                Some(Sofa) => Lounge,
                _ => continue,
            };
            p.model = kind.label().into();
        }
        let mut taken = std::collections::HashSet::new();
        for (face, _) in doc.symbol_slots() {
            let ObjectId::Symbol { floor, index } = face.object else {
                continue;
            };
            if floor != room.floor || !taken.insert(index) {
                continue;
            }
            let Some(name) = doc.symbol_name(face.object) else {
                continue;
            };
            let Some((pos, angle, size)) = doc.symbol_frame(face.object) else {
                continue;
            };
            let [x, y, z] = std::array::from_fn(|i| pos[i] - room.pivot[i]);
            if x.abs() >= room.width / 2. || z.abs() >= room.depth / 2. || y.abs() > 0.25 {
                continue;
            }
            let Some((row, p)) = self.items.iter_mut().enumerate().find(|(_, p)| {
                p.kind().is_some_and(|k| {
                    compatible(
                        match k {
                            Sofa => Lounge,
                            CoffeeTable => Joinery,
                            _ => k,
                        },
                        name,
                    )
                }) && (p.at[0] - x).hypot(p.at[1] - z) < 0.15
                    && (p.include || p.name.to_lowercase().starts_with("existing "))
            }) else {
                continue;
            };
            if self.replacements.contains_key(&row) {
                continue;
            }
            let k = if compatible(Lounge, name) {
                Lounge
            } else {
                Joinery
            };
            p.model = k.label().into();
            p.at = [x, z];
            p.lift = y;
            p.turn = angle.to_degrees();
            p.size = size;
            p.include = true;
            self.replacements.insert(row, index);
        }
    }
    pub(super) fn replacement(
        &self,
        row: usize,
        p: &Piece,
        room: &Room,
        doc: &Document,
    ) -> Result<Option<Target>> {
        let Some(&index) = self.replacements.get(&row) else {
            return Ok(None);
        };
        let object = ObjectId::Symbol {
            floor: room.floor,
            index,
        };
        let face = doc
            .symbol_slots()
            .find(|(t, _)| t.object == object)
            .context("Missing replacement source")?
            .0;
        let (pos, _, _) = doc.symbol_frame(object).context("Missing source frame")?;
        ensure!(
            compatible(
                p.kind().context("Missing furniture type")?,
                doc.symbol_name(object).unwrap_or_default()
            ) && (pos[0] - room.pivot[0] - p.at[0]).hypot(pos[2] - room.pivot[2] - p.at[1]) < 0.01
                && (pos[1] - room.pivot[1] - p.lift).abs() < 0.01,
            "Replacement must match source location and type"
        );
        Ok(Some(face))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn upgrade_is_repeatable_and_keeps_placement() {
        let mut d = Design {
            items: vec![Piece::new(FloorLamp), Piece::new(Sofa), Piece::new(Book)],
            ..Default::default()
        };
        let doc = Document::default();
        let r = Room::demo();
        let old = d.items.clone();
        d.reconstruct(&r, &doc);
        let once = d.items.clone();
        d.reconstruct(&r, &doc);
        assert_eq!(once, d.items);
        for (i, k) in [BrassLamp, Lounge, Folio].into_iter().enumerate() {
            assert_eq!(d.items[i].kind(), Some(k));
            assert_eq!(d.items[i].size, old[i].size);
        }
        assert!(d.replacements.is_empty());
        d.replacements.insert(1, 0);
        assert!(d.replacement(1, &d.items[1], &r, &doc).is_err());
    }
}
