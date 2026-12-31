//! Embedded furniture. Decode only the supplied bytes, without resolving files.
mod furniture;
use crate::{document::Document, model::*};
use anyhow::{Context, Result, ensure};
pub use furniture::Furniture;
use serde::{Deserialize, Serialize};
#[derive(Clone, Serialize, Deserialize)]
struct Asset {
    name: String,
    format: String,
    data: String,
}

#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Placed {
    asset: Asset,
    pub(crate) id: ObjectId,
    pub(crate) origin: [f64; 3],
    scale: f64,
    pub(crate) dimensions: [f64; 3],
    pub(crate) parts: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    light: Option<[f32; 3]>,
}

impl Placed {
    // Decode only when writing a copy. The desktop preview runs every frame.
    pub(crate) fn scaled_model(&self) -> Result<CpuModel> {
        let mut model = self.asset.clone().decode()?.model;
        self.prepare_model(&mut model)?;
        Ok(model)
    }
    fn prepare_model(&self, model: &mut CpuModel) -> Result<()> {
        let ObjectId::Imported { floor, .. } = self.id else {
            anyhow::bail!("Invalid library ID")
        };
        let matrix = Mat4::from_scale(self.scale as f32);
        for g in &mut model.geometries {
            g.name = format!("{floor}/symbols");
            if let CpuGeometry::Triangles(m) = &mut g.geometry {
                m.transform(matrix)?;
            }
        }
        Ok(())
    }
    pub(crate) fn is_preset(&self) -> bool {
        self.asset.format == "furniture-v1"
    }
}

/// Validated model, with node transforms baked and a common bottom pivot.
#[derive(Clone)]
pub struct Item {
    asset: Asset,
    model: CpuModel,
    pub size: [f64; 3],
    pub triangles: usize,
}

impl Item {
    pub fn model(&self) -> &three_d_asset::Model {
        &self.model
    }
    pub fn name(&self) -> &str {
        &self.asset.name
    }
    pub fn dimensions(&self, scale: f64) -> Result<[f64; 3]> {
        let size = self.size.map(|x| x * scale);
        ensure!(
            size.iter().all(|n| (0.001..=50.).contains(n)),
            "Received XYZ {size:?} m. Each dimension must be between 1 mm and 50 m. Check the units."
        );
        Ok(size)
    }
}

impl Asset {
    fn decode(self) -> Result<Item> {
        if self.format == "furniture-v1" {
            let kind = Furniture::from_key(&self.data).context("Unknown furniture type")?;
            ensure!(self.name == kind.label(), "Invalid furniture name");
            return Ok(Item::furniture(kind));
        }

        anyhow::bail!("Expected built-in furniture")
    }
}
impl Document {
    pub(crate) fn item_frame(&self, id: ObjectId) -> Option<([f64; 3], f64, [f64; 3])> {
        let p = self.items.iter().find(|p| p.id == id)?;
        Some((p.origin, 0., p.dimensions))
    }
    pub(crate) fn item_name(&self, id: ObjectId) -> Option<&str> {
        Some(&self.items.iter().find(|p| p.id == id)?.asset.name)
    }
    /// The returned meshes share a local pivot and have no native source offsets.
    pub fn insert_item(
        &mut self,
        item: Item,
        floor: usize,
        origin: [f64; 3],
        scale: f64,
    ) -> Result<(ObjectId, CpuModel)> {
        self.insert_model(item, floor, origin, scale, false)
    }

    pub fn insert_model(
        &mut self,
        item: Item,
        floor: usize,
        origin: [f64; 3],
        scale: f64,
        concept: bool,
    ) -> Result<(ObjectId, CpuModel)> {
        let light = if concept {
            item.model.geometries.iter().find_map(|part| {
                let material = item.model.materials.get(part.material_index?)?;
                let CpuGeometry::Triangles(mesh) = &part.geometry else {
                    return None;
                };
                (material.name == "Light").then(|| {
                    let centre = mesh.compute_aabb().center();
                    [centre.x, centre.y, centre.z]
                })
            })
        } else {
            None
        };
        let index = self.items.len();
        let id = ObjectId::Imported { floor, index };
        let placed = Placed {
            light,
            dimensions: item.dimensions(scale)?,
            scale,
            origin,
            parts: item.model.geometries.len(),
            asset: item.asset,
            id,
        };
        let model = self.attach(placed, item.model)?;
        Ok((id, model))
    }
    fn attach(&mut self, p: Placed, mut model: CpuModel) -> Result<CpuModel> {
        let ObjectId::Imported { index, .. } = p.id else {
            anyhow::bail!("Invalid library ID")
        };
        ensure!(
            index == self.items.len() && index < 128 && p.origin.iter().all(|n| n.abs() <= 10000.),
            "Invalid placement or more than 128 library items"
        );
        p.prepare_model(&mut model)?;
        // A filename is not a model identity. Include embedded materials and
        // images, and reuse this key when the saved design is restored.
        let mut source = blake3::Hasher::new();
        source.update(p.asset.format.as_bytes());
        source.update(p.asset.data.as_bytes());
        self.interior.definitions.insert(p.id, source.finalize());
        self.items.push(p);
        Ok(model)
    }
    pub fn retained_imports(&self) -> usize {
        self.items.len()
    }
    pub fn lamp_position(&self, id: ObjectId) -> Option<[f32; 3]> {
        let ObjectId::Imported { index, .. } = id else {
            return None;
        };
        let item = self.items.get(index).filter(|item| item.id == id)?;
        if let Some(point) = item.light {
            return Some(point.map(|n| n * item.scale as f32));
        }
        if !item.is_preset() {
            return None;
        }
        let height = match Furniture::from_key(&item.asset.data)? {
            Furniture::FloorLamp => 1.26,
            Furniture::Pendant => -0.04,
            _ => return None,
        };
        Some([0., height * item.scale as f32, 0.])
    }

    pub fn preset_item(&self, id: ObjectId) -> bool {
        self.items.iter().any(|p| p.id == id && p.is_preset())
    }
}
