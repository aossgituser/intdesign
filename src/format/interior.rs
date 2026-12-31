//! Placement and finish data bound to the specific native plan that supplied it.
mod stretch;
use crate::{edit::Placement, model::ObjectId};
use anyhow::{Result, ensure};
use std::collections::BTreeMap;
pub use stretch::{Rule, Stretch};

#[derive(Clone, Default)]
pub(crate) struct Interior {
    // File offset -> (floor, room centre X/Z, ceiling paint, material ID).
    pub exposed: BTreeMap<usize, (usize, [f32; 2], bool, u16)>,
    // CPU geometry index -> floor and room ordinal for local finish edits.
    pub room_surfaces: BTreeMap<usize, (usize, usize)>,
    // Datum used to reconstruct each native level, in inches.
    pub floor_datums: BTreeMap<usize, f32>,
    pub lights: Vec<Light>,
    pub electrical: Vec<Electrical>,
    // Material reference byte offset -> instance slot label.
    pub slot_names: BTreeMap<usize, String>,
    // Boundaries before append-only geometry. An older design must
    // match the source and every earlier part before its edits can load.
    pub extensions: Vec<usize>,
    // Bounds before wall joins, used only by the saved design fingerprint.
    pub original_bounds: BTreeMap<usize, crate::model::AxisAlignedBoundingBox>,
    // Count and bounds before changes to mesh topology, for that same fingerprint.
    pub mesh_baseline: BTreeMap<usize, (usize, crate::model::AxisAlignedBoundingBox)>,
    // Derived window atlas material indices. Earlier designs had no window map.
    pub glass_maps: std::collections::BTreeSet<usize>,
    pub omitted: BTreeMap<usize, usize>,
    pub names: BTreeMap<ObjectId, String>,
    // Per-document identity of the source model and its material assignments.
    // Position, heading and applied edits belong to each placement separately.
    pub definitions: BTreeMap<ObjectId, blake3::Hash>,
    pub stretch: BTreeMap<ObjectId, Stretch>,
    pub frames: BTreeMap<ObjectId, Frame>,
    // Unique source names can be displayed even if a preview is unavailable.
    pub material_names: BTreeMap<usize, String>,
    pub previews: BTreeMap<usize, std::sync::Arc<image::RgbaImage>>,
    pub palette: BTreeMap<usize, PlanMaterial>,
    // Geometry index -> (material reference byte offset -> original ID).
    // Preserve even mixed batches for read-back and overlap detection.
    pub fields: BTreeMap<usize, BTreeMap<usize, usize>>,
}
/// One floor child of type 21, independent of mesh and emitter availability.
#[derive(Clone, Debug)]
pub struct Electrical {
    pub floor: usize,
    /// Ordinal among all type 21 records on this floor, including unresolved records.
    pub fixture: usize,
    pub name: String,
    /// Plan position in viewer X/Z metres.
    pub center: [f32; 2],
    pub sources: usize,
}
/// A resolved X18 fixture source. World positions are in metres, Y up.
#[derive(Clone, Debug, PartialEq)]
pub struct Light {
    pub floor: usize,
    pub fixture: usize,
    pub wall: bool,
    pub bulb: usize,
    pub name: Option<String>,
    pub position: [f32; 3],
    pub ceiling: f32,
    pub lumens: f32,
    /// Vertical downlight half angle in degrees. None denotes a point source.
    pub cone: Option<f32>,
    pub drop_off: Option<f32>,
    pub(crate) field: usize,
}
/// Display units match Premier. Only vertical spotlights have beam settings.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct LightSettings {
    pub lumens: f32,
    /// Full cut off angle in degrees and drop off rate.
    pub beam: Option<[f32; 2]>,
}
impl Light {
    pub fn settings(&self) -> LightSettings {
        LightSettings {
            lumens: self.lumens,
            beam: self
                .cone
                .zip(self.drop_off)
                .map(|(half, rate)| [2. * half, rate]),
        }
    }
    pub fn accepts(&self, settings: LightSettings) -> bool {
        (0.0..=1_000_000.).contains(&settings.lumens)
            && match (self.settings().beam, settings.beam) {
                (None, None) => true,
                (Some(_), Some([degrees, rate])) => {
                    (0.2..180.).contains(&degrees) && (0.0..=100.).contains(&rate)
                }
                _ => false,
            }
    }
    pub(crate) fn beam_fields(&self) -> Option<[usize; 2]> {
        self.settings().beam?;
        // S+483 and S+487 relative to the S+495 output field.
        Some([self.field.checked_sub(12)?, self.field.checked_sub(8)?])
    }

    pub fn layer(&self) -> String {
        format!(
            "{}/{}",
            self.floor,
            if self.wall { "sconces" } else { "lights" }
        )
    }
}
#[derive(Clone)]
pub struct PlanMaterial {
    pub name: String,
    pub rgb: [u8; 3],
    pub preview: Option<usize>,
    pub image: Option<String>,
    pub tile: Option<[f32; 2]>,
}

// Native inches, with the back centre as origin and Z up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Frame {
    origin: [f64; 2],
    direction: [f64; 2],
    depth: f64,
    width: f64,
    height: f64,
    top: f64,
    datum: f64,
}
impl Frame {
    pub fn furniture(origin: [f64; 3], dimensions: [f64; 3], datum: f64) -> Self {
        let [x, bottom, z] = origin.map(|v| v / 0.0254);
        let [depth, height, width] = dimensions.map(|v| v / 0.0254);
        Self {
            origin: [x - depth * 0.5, -z],
            direction: [1., 0.],
            depth,
            width,
            height,
            top: bottom - datum + height,
            datum,
        }
    }
    pub fn write_furniture(self, bytes: &mut [u8]) -> Result<()> {
        self.write(bytes)?;
        bytes[64..68].copy_from_slice(&3u32.to_le_bytes());
        bytes[68..76].copy_from_slice(&self.datum.to_le_bytes());
        Ok(())
    }
    /// Clockwise type 109 footprint, starting at the front right corner.
    pub fn outline(self) -> ([[f64; 5]; 4], [f64; 2]) {
        let [x, y] = self.origin;
        let [u, v] = self.direction;
        let d = self.depth;
        let w = self.width;
        let lines = [
            (d, -w * 0.5, -u, -v, d),
            (0., -w * 0.5, -v, u, w),
            (0., w * 0.5, u, v, d),
            (d, w * 0.5, v, -u, w),
        ]
        .map(|(s, t, dx, dy, len)| [x + u * s - v * t, y + v * s + u * t, dx, dy, len]);
        (lines, [self.height, self.top + self.datum])
    }
    pub fn read(bytes: &[u8]) -> Self {
        // The importer has already validated the complete 76-byte tuple.
        let value = |at: usize| f64::from_le_bytes(bytes[at..at + 8].try_into().unwrap());
        Self {
            origin: [value(0), value(8)],
            direction: [value(16), value(24)],
            depth: value(32),
            width: value(40),
            height: value(48),
            top: value(56),
            datum: value(68),
        }
    }
    /// Bottom centre in metres (Y up), heading in radians, local XYZ size in metres.
    pub fn local(self) -> ([f64; 3], f64, [f64; 3]) {
        let [x, y] = self.direction;
        let pivot = [
            self.origin[0] + x * self.depth * 0.5,
            self.datum + self.top - self.height,
            -self.origin[1] - y * self.depth * 0.5,
        ];
        (
            pivot.map(|v| v * 0.0254),
            y.atan2(x),
            [self.depth, self.height, self.width].map(|v| v * 0.0254),
        )
    }
    pub fn edited(self, p: Placement) -> Result<Self> {
        let mut out = self;
        let [dx, dy, dz] = p.offset;
        let [x, y] = self.direction;
        if p.yaw != 0. {
            let (sin, cos) = p.yaw.to_radians().sin_cos();
            out.direction = [x * cos - y * sin, x * sin + y * cos];
        }
        out.depth *= p.scale[0];
        out.height *= p.scale[1];
        out.width *= p.scale[2];
        // Rotate about the footprint centre, preserving the bottom elevation.
        for (i, offset) in [dx, -dz].into_iter().enumerate() {
            out.origin[i] += offset / 0.0254
                + (self.direction[i] * self.depth - out.direction[i] * out.depth) * 0.5;
        }
        out.top += dy / 0.0254 + (out.height - self.height);
        ensure!(
            out.origin[0].hypot(out.origin[1]) < 1e6
                && [out.depth, out.height, out.width]
                    .iter()
                    .all(|v| (0.001..2000.).contains(v))
                && (out.top + out.datum).abs() < 3000.,
            "Placement exceeds native symbol limits"
        );
        Ok(out)
    }
    pub fn write(self, bytes: &mut [u8]) -> Result<()> {
        ensure!(bytes.len() >= 76, "Incomplete native symbol");
        for (chunk, value) in bytes[..64].as_chunks_mut::<8>().0.iter_mut().zip([
            self.origin[0],
            self.origin[1],
            self.direction[0],
            self.direction[1],
            self.depth,
            self.width,
            self.height,
            self.top,
        ]) {
            if f64::from_le_bytes(*chunk) != value {
                chunk.copy_from_slice(&value.to_le_bytes());
            }
        }
        Ok(())
    }
}
