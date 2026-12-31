//! Version 1 of the built-in library. Keep keys, part order and dimensions
//! stable so a saved finish still refers to the same part on reopen.
use super::{Asset, Item};
use crate::model::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Furniture {
    Chair,
    Armchair,
    Sofa,
    Table,
    CoffeeTable,
    Bed,
    Bookcase,
    Dresser,
    Rug,
    FloorLamp,
    Pendant,
    Planter,
    Artwork,
}

impl Furniture {
    pub const ALL: [Self; 13] = [
        Self::Chair,
        Self::Armchair,
        Self::Sofa,
        Self::Table,
        Self::CoffeeTable,
        Self::Bed,
        Self::Bookcase,
        Self::Dresser,
        Self::Rug,
        Self::FloorLamp,
        Self::Pendant,
        Self::Planter,
        Self::Artwork,
    ];
    fn key(self) -> &'static str {
        match self {
            Self::Chair => "chair",
            Self::Armchair => "armchair",
            Self::Sofa => "sofa",
            Self::Table => "table",
            Self::CoffeeTable => "coffee-table",
            Self::Bed => "bed",
            Self::Bookcase => "bookcase",
            Self::Dresser => "dresser",
            Self::Rug => "rug",
            Self::FloorLamp => "floor-lamp",
            Self::Pendant => "pendant",
            Self::Planter => "planter",
            Self::Artwork => "artwork",
        }
    }
    pub(super) fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|item| item.key() == key)
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Chair => "Dining chair",
            Self::Armchair => "Armchair",
            Self::Sofa => "Sofa",
            Self::Table => "Dining table",
            Self::CoffeeTable => "Coffee table",
            Self::Bed => "Queen bed",
            Self::Bookcase => "Bookcase",
            Self::Dresser => "Dresser",
            Self::Rug => "Area rug",
            Self::FloorLamp => "Floor lamp",
            Self::Pendant => "Pendant light",
            Self::Planter => "Planter",
            Self::Artwork => "Framed art",
        }
    }
    /// Local depth, height and width in metres, pivoted about the bottom centre.
    pub fn size(self) -> [f64; 3] {
        match self {
            Self::Chair => [0.52, 0.92, 0.46],
            Self::Armchair => [0.87, 0.86, 0.86],
            Self::Sofa => [0.92, 0.86, 2.15],
            Self::Table => [0.95, 0.76, 1.8],
            Self::CoffeeTable => [0.6, 0.435, 1.15],
            Self::Bed => [2.12, 1.08, 1.6],
            Self::Bookcase => [0.34, 1.9, 0.92],
            Self::Dresser => [0.5, 0.86, 1.22],
            Self::Rug => [1.6, 0.014, 2.3],
            Self::FloorLamp => [0.42, 1.6, 0.42],
            Self::Pendant => [0.44, 0.75, 0.44],
            Self::Planter => [0.45, 0.85, 0.45],
            Self::Artwork => [0.04, 0.72, 0.55],
        }
    }
}

const OAK: u32 = 0xb47a4f;
const WALNUT: u32 = 0x755039;
const LINEN: u32 = 0xe9dfce;
const BLUE: u32 = 0x58848c;
const NAVY: u32 = 0x345965;
const BRASS: u32 = 0xdcad68;

impl Item {
    pub fn furniture(kind: Furniture) -> Self {
        let model = model(kind);
        let triangles = model
            .geometries
            .iter()
            .map(|part| match &part.geometry {
                CpuGeometry::Triangles(mesh) => mesh.triangle_count(),
                _ => 0,
            })
            .sum();
        Self {
            asset: Asset {
                name: kind.label().to_owned(),
                format: "furniture-v1".into(),
                data: kind.key().to_owned(),
            },
            model,
            size: kind.size(),
            triangles,
        }
    }

    pub fn preset(&self) -> Option<Furniture> {
        if self.asset.format == "furniture-v1" {
            Furniture::from_key(&self.asset.data)
        } else {
            None
        }
    }
}

fn model(kind: Furniture) -> CpuModel {
    let [d, h, w] = kind.size().map(|x| x as f32);
    let mut model = CpuModel {
        name: kind.label().to_owned(),
        geometries: vec![],
        materials: vec![],
    };
    // Each part can be refinished independently. All parts share one
    // bottom-centre origin, with +X towards the front of the furniture.
    let mut block = |rgb: u32, x: f32, y: f32, z: f32, depth: f32, height: f32, width: f32| {
        let mut mesh = match kind {
            Furniture::FloorLamp | Furniture::Pendant => {
                let mut cylinder = CpuMesh::cylinder(32);
                // The library's unit bounds are centred at zero with Y up.
                cylinder
                    .transform(
                        Mat4::from_translation(vec3(0., -1., 0.))
                            * Mat4::from_angle_z(Deg(90.))
                            * Mat4::from_nonuniform_scale(2., 1., 1.),
                    )
                    .expect("upright cylinder");
                cylinder
            }
            Furniture::Planter if y > 0. => CpuMesh::sphere(12),
            _ => CpuMesh::cube(),
        };
        let matrix = Mat4::from_translation(vec3(x, y + height * 0.5, z))
            * Mat4::from_nonuniform_scale(depth * 0.5, height * 0.5, width * 0.5);
        mesh.transform(matrix).expect("nonzero part dimensions");
        let [_, r, g, b] = rgb.to_be_bytes();
        model.geometries.push(three_d_asset::Primitive {
            name: kind.label().into(),
            transformation: Mat4::identity(),
            animations: vec![],
            geometry: CpuGeometry::Triangles(mesh),
            material_index: Some(model.materials.len()),
        });
        model.materials.push(CpuMaterial {
            albedo: Srgba::new_opaque(r, g, b),
            metallic: 0.,
            roughness: 0.72,
            ..Default::default()
        });
    };
    let legs = match kind {
        Furniture::Chair => 0.415,
        Furniture::CoffeeTable | Furniture::Table => h - 0.05,
        Furniture::Armchair | Furniture::Sofa | Furniture::Dresser | Furniture::Bed => 0.11,
        _ => 0.,
    };
    if legs > 0. {
        for x in [-1., 1.] {
            for z in [-1., 1.] {
                block(
                    WALNUT,
                    x * (d * 0.5 - 0.06),
                    0.,
                    z * (w * 0.5 - 0.06),
                    0.055,
                    legs,
                    0.055,
                );
            }
        }
    }
    match kind {
        Furniture::Chair => {
            block(OAK, 0., legs, 0., d, 0.045, w);
            block(LINEN, 0.03, 0.46, 0., d - 0.07, 0.036, w - 0.02);
            for z in [-1., 1.] {
                block(
                    WALNUT,
                    0.025 - d * 0.5,
                    0.46,
                    z * (w * 0.5 - 0.026),
                    0.05,
                    h - 0.46,
                    0.042,
                );
            }
            for y in [0.635, 0.77] {
                block(OAK, 0.025 - d * 0.5, y, 0., 0.04, 0.115, w - 0.08);
            }
        }
        Furniture::CoffeeTable | Furniture::Table => {
            block(OAK, 0., h - 0.05, 0., d, 0.05, w);
            block(WALNUT, 0., h - 0.13, 0., d - 0.17, 0.08, w - 0.17);
            if kind == Furniture::CoffeeTable {
                block(OAK, 0., 0.11, 0., d - 0.06, 0.03, w - 0.06);
            }
        }
        Furniture::Armchair | Furniture::Sofa => {
            block(NAVY, 0., legs, 0., d, 0.2, w);
            for z in [-1., 1.] {
                block(BLUE, 0., 0.31, z * (w * 0.5 - 0.066), d, 0.33, 0.132);
            }
            let n = if kind == Furniture::Sofa { 3 } else { 1 };
            let width = (w - 0.264) / n as f32;
            for i in 0..n {
                let z = (i as f32 + 0.5 - n as f32 * 0.5) * width;
                block(BLUE, 0.1, 0.31, z, d - 0.205, 0.15, width - 0.01);
                block(BLUE, 0.10 - d * 0.5, 0.31, z, 0.2, h - 0.31, width - 0.01);
            }
        }
        Furniture::Bed => {
            block(OAK, 0., legs, 0., d, 0.2, w);
            block(WALNUT, 0.04 - d * 0.5, 0.31, 0., 0.08, h - 0.31, w);
            block(LINEN, 0.04, 0.31, 0., d - 0.08, 0.23, w - 0.04);
            block(BLUE, 0.33, 0.54, 0., d - 0.66, 0.075, w);
            block(NAVY, 0.76, 0.615, 0., 0.36, 0.025, w);
            for z in [-0.39, 0.39] {
                block(0xfff9ed, -0.69, 0.54, z, 0.45, 0.125, 0.68);
            }
        }
        Furniture::Bookcase => {
            block(WALNUT, 0.01 - d * 0.5, 0., 0., 0.02, h, w);
            for z in [-1., 1.] {
                block(OAK, 0., 0., z * (w * 0.5 - 0.019), d, h, 0.038);
            }
            for i in 0..=5 {
                block(
                    OAK,
                    0.,
                    i as f32 * (h - 0.038) / 5.,
                    0.,
                    d,
                    0.038,
                    w - 0.076,
                );
            }
        }
        Furniture::Dresser => {
            block(WALNUT, -0.013, legs, 0., d - 0.026, h - legs, w);
            block(OAK, 0., h - 0.038, 0., d, 0.038, w);
            for i in 0..3 {
                let y = 0.12 + i as f32 * 0.233;
                block(OAK, d * 0.5 - 0.036, y, 0., 0.024, 0.224, w - 0.02);
                for z in [-0.3, 0.3] {
                    block(BRASS, d * 0.5 - 0.012, y + 0.10, z, 0.024, 0.02, 0.10);
                }
            }
        }
        Furniture::FloorLamp => {
            block(BRASS, 0., 0., 0., 0.31, 0.04, 0.31);
            block(BRASS, 0., 0.04, 0., 0.032, h - 0.34, 0.032);
            block(LINEN, 0., h - 0.30, 0., d, 0.30, w);
        }
        Furniture::Pendant => {
            block(BRASS, 0., h - 0.04, 0., 0.13, 0.04, 0.13);
            block(NAVY, 0., 0.2, 0., 0.014, h - 0.24, 0.014);
            block(LINEN, 0., 0., 0., d, 0.2, w);
        }
        Furniture::Planter => {
            block(LINEN, 0., 0., 0., d * 0.78, 0.37, w * 0.78);
            block(0x57714a, 0., 0.37, 0., d, 0.3, w);
            block(0x435a3a, 0., 0.67, 0., d * 0.6, h - 0.67, w * 0.6);
        }
        Furniture::Artwork => {
            block(WALNUT, -0.005, 0., 0., d - 0.01, h, w);
            block(LINEN, 0.015, 0.025, 0., 0.01, h - 0.05, w - 0.05);
        }
        Furniture::Rug => {
            block(NAVY, 0., 0., 0., d, h - 0.004, w);
            block(LINEN, 0., h - 0.004, 0., d - 0.13, 0.002, w - 0.13);
            block(BLUE, 0., h - 0.002, 0., d - 0.19, 0.002, w - 0.19);
        }
    }
    model
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn library_geometry_matches_placement_dimensions() {
        for kind in Furniture::ALL {
            let item = Item::furniture(kind);
            assert_eq!(item.preset(), Some(kind));
            let mut model = item.asset.decode().unwrap().model;
            let (bounds, triangles) = crate::prepare(&mut model).unwrap();
            assert_eq!(triangles, item.triangles);
            let center = bounds.center();
            let size = bounds.size();
            for (value, expected) in [size.x, size.y, size.z].into_iter().zip(item.size) {
                assert!(
                    (value as f64 - expected).abs() < 1e-5,
                    "{kind:?} size {size:?}"
                );
            }
            assert!(
                center.x.abs() + center.z.abs() + bounds.min().y.abs() < 1e-5,
                "{kind:?}"
            );
        }
    }
}
