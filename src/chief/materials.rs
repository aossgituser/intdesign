use super::*;
use atelier::model::ObjectId;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Surface {
    Floor,
    Ceiling,
    Upholstery,
    SofaLegs,
    CoffeeTable,
    Mantel,
    PictureFrame,
    #[serde(other)]
    Unsupported,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Request {
    pub surface: Surface,
    pub rgb: [u8; 3],
    pub keywords: Vec<String>,
    #[serde(default)]
    pub skip: bool,
}

#[derive(Debug)]
pub enum Location {
    Layer(usize),
    Part(Target),
}

impl Surface {
    fn matches(self, name: &str, slot: &str) -> bool {
        let name = name.to_ascii_lowercase();
        let seat = name.contains("sofa") || name.contains("couch") || name.contains("armchair");
        let slot = slot.to_ascii_lowercase();
        match self {
            Self::Upholstery => {
                seat && matches!(
                    slot.as_str(),
                    "main" | "upholstery" | "fabric" | "ribbing" | "cushions" | "seat"
                )
            }
            Self::SofaLegs => seat && matches!(slot.as_str(), "legs" | "feet"),
            Self::CoffeeTable => {
                name.contains("coffee table")
                    && matches!(
                        slot.as_str(),
                        "wood_color" | "main" | "wood" | "top" | "legs"
                    )
            }
            Self::Mantel => {
                name.contains("fireplace")
                    && (name.contains("mantle") || name.contains("mantel"))
                    && matches!(slot.as_str(), "main" | "detail" | "mantle" | "mantel")
            }
            Self::PictureFrame => {
                name.contains("frame") && slot == "frame" && !name.contains("bed")
            }
            _ => false,
        }
    }
}

impl Request {
    pub fn from_palette([paint, floor, fabric, wood, _]: [[u8; 3]; 5]) -> Vec<Self> {
        use Surface::*;
        [
            (Floor, floor, "quartersawn,plank,hardwood"),
            (Ceiling, paint, "bone,cream,white,plaster"),
            (Upholstery, fabric, "chenille,linen,fabric,velvet"),
            (SofaLegs, wood, "walnut,birch,maple"),
            (CoffeeTable, wood, "walnut,birch,maple"),
        ]
        .into_iter()
        .map(|(surface, rgb, keys)| Self {
            surface,
            rgb,
            keywords: keys.split(',').map(str::to_owned).collect(),
            skip: false,
        })
        .collect()
    }

    fn compatible(name: &str, key: &str) -> bool {
        if ["oak", "walnut", "maple", "birch"].contains(&key)
            && ["rock", "stone", "tile"].iter().any(|s| name.contains(s))
        {
            return false;
        }
        name.contains(key)
    }

    // Restrict candidates by material family before ranking colour. An
    // unmatched family stays in the schedule even if another colour is close.
    fn closest(&self, doc: &Document, allowed: impl Fn(usize) -> bool) -> Option<usize> {
        let keys: Vec<_> = self
            .keywords
            .iter()
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| s.len() >= 3)
            .collect();
        doc.palette()
            .iter()
            .filter(|(id, m)| {
                let name = m.name.to_ascii_lowercase();
                allowed(**id) && keys.iter().any(|k| Self::compatible(&name, k))
            })
            .min_by_key(|(_, m)| {
                m.rgb
                    .iter()
                    .zip(self.rgb)
                    .map(|(&a, b)| (a as i32 - b as i32).pow(2))
                    .sum::<i32>()
            })
            .map(|(&id, _)| id)
    }
    pub fn resolve(&self, doc: &Document, room: &Room) -> Vec<(Location, usize)> {
        let [x, y, z] = room.pivot;
        if matches!(self.surface, Surface::Floor | Surface::Ceiling) {
            let ceiling = self.surface == Surface::Ceiling;
            if let Some((at, old)) = doc.room_layer(room.floor, [x as f32, z as f32], ceiling)
                && let Some(id) =
                    self.closest(doc, |id| !ceiling || doc.palette()[&id].tile.is_none())
                && id != old as usize
            {
                return vec![(Location::Layer(at), id)];
            }
            return vec![];
        }
        doc.symbol_slots()
            .filter_map(|(target, slot)| {
                let object = target.object;
                if !matches!(object,ObjectId::Symbol{floor,..} if floor==room.floor)
                    || !self.surface.matches(doc.symbol_name(object)?, slot)
                {
                    return None;
                }
                let ([a, b, c], _, _) = doc.symbol_frame(object)?;
                if (a - x).abs() >= room.width / 2.
                    || (c - z).abs() >= room.depth / 2.
                    || !(-0.05..3.).contains(&(b - y))
                {
                    return None;
                }
                let old = doc.original_material(target.part)?;
                let id =
                    self.closest(doc, |id| id == old || doc.accepts_material(target.part, id))?;
                (id != old).then_some((Location::Part(target), id))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn avoid_similar_names() {
        assert!(!Request::compatible("shady oak river rock", "oak"));
        assert!(Request::compatible("oak - quartersawn white", "oak"));
        let old: Design = serde_json::from_str(r#"{"items":[],"finishes":["oak"]}"#).unwrap();
        assert!(old.materials.is_empty());
    }
    #[test]
    fn upholstery_skips_feet_and_unrelated_slots() {
        assert!(Surface::Upholstery.matches("Minsk Sofa Lounge", "Ribbing"));
        assert!(!Surface::Upholstery.matches("Sofa", "Legs"));
        assert!(!Surface::Upholstery.matches("Bed", "Main"));
        assert!(!Surface::Mantel.matches("Fireplace panel", "Main"));
        assert!(!Surface::PictureFrame.matches("Bed frame", "Frame"));
    }
}
