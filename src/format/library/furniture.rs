//! Version 1 of the built-in library. Keep keys, part order and dimensions
//! stable so a saved finish still refers to the same part on reopen.
use super::{Asset, Item};
use crate::model::*;
mod studio;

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
    Book,
    Bowl,
    Vase,
    Cushion,
    Rod,
    Drape,
    Paint,
    Folio,
    Florals,
    Throw,
    Curtain,
    Pillow,
    Carpet,
    BrassLamp,
    Olive,
    Side,
    Joinery,
    Lounge,
}

impl Furniture {
    pub const ALL: [Self; 31] = [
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
        Self::Book,
        Self::Bowl,
        Self::Vase,
        Self::Cushion,
        Self::Rod,
        Self::Drape,
        Self::Paint,
        Self::Folio,
        Self::Florals,
        Self::Throw,
        Self::Curtain,
        Self::Pillow,
        Self::Carpet,
        Self::BrassLamp,
        Self::Olive,
        Self::Side,
        Self::Joinery,
        Self::Lounge,
    ];
    pub fn studio(self) -> bool {
        matches!(
            self,
            Self::Lounge
                | Self::Joinery
                | Self::Side
                | Self::Olive
                | Self::BrassLamp
                | Self::Carpet
                | Self::Pillow
                | Self::Curtain
                | Self::Throw
                | Self::Florals
                | Self::Folio
        )
    }
    pub fn is_detail(self) -> bool {
        matches!(
            self,
            Self::Cushion
                | Self::Drape
                | Self::Rod
                | Self::Book
                | Self::Bowl
                | Self::Vase
                | Self::Paint
        )
    }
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
            Self::Book => "book",
            Self::Bowl => "bowl",
            Self::Vase => "vase",
            Self::Cushion => "cushion",
            Self::Rod => "rod",
            Self::Drape => "drape",
            Self::Paint => "paint",
            Self::Folio => "folio",
            Self::Florals => "florals",
            Self::Throw => "throw",
            Self::Curtain => "curtain",
            Self::Pillow => "pillow",
            Self::Carpet => "carpet",
            Self::BrassLamp => "brasslamp",
            Self::Olive => "olive",
            Self::Side => "side",
            Self::Joinery => "joinery",
            Self::Lounge => "lounge",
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
            Self::Book => "Hardcover book",
            Self::Bowl => "Decorative bowl",
            Self::Vase => "Ceramic vase",
            Self::Cushion => "Throw cushion",
            Self::Rod => "Curtain rod",
            Self::Drape => "Pleated curtain",
            Self::Paint => "Wall paint panel",
            Self::Folio => "Bound volume",
            Self::Florals => "Vase with stems",
            Self::Throw => "Fringed throw",
            Self::Curtain => "Linen drape",
            Self::Pillow => "Piped cushion",
            Self::Carpet => "Medallion rug",
            Self::BrassLamp => "Drum shade lamp",
            Self::Olive => "Olive tree",
            Self::Side => "Walnut side table",
            Self::Joinery => "Parsons coffee table",
            Self::Lounge => "Tailored sofa",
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
            Self::Book => [0.21, 0.032, 0.28],
            Self::Bowl => [0.26, 0.08, 0.26],
            Self::Vase => [0.17, 0.24, 0.17],
            Self::Cushion => [0.2, 0.44, 0.46],
            Self::Rod => [0.028, 0.028, 2.],
            Self::Drape => [0.11, 2.45, 0.38],
            Self::Paint => [0.004, 2.5, 1.],
            Self::Folio => [0.21, 0.032, 0.28],
            Self::Florals => [0.32, 0.48, 0.32],
            Self::Throw => [0.55, 0.49, 0.36],
            Self::Curtain => [0.11, 2.45, 0.37],
            Self::Pillow => [0.24, 0.43, 0.44],
            Self::Carpet => [2.64, 0.012, 3.58],
            Self::BrassLamp => [0.40, 1.64, 0.40],
            Self::Olive => [0.95, 2.32, 0.96],
            Self::Side => [0.40, 0.54, 0.40],
            Self::Joinery => [0.93, 0.36, 0.93],
            Self::Lounge => [0.94, 0.85, 2.36],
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
    if kind.studio() {
        return studio::model(kind);
    }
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
            Furniture::Rod => {
                let mut rod = vessel(&[(0., -1.), (1., -1.), (1., 1.), (0., 1.)]);
                rod.transform(Mat4::from_angle_x(Deg(90.)))
                    .expect("horizontal rod");
                rod
            }
            Furniture::Drape => curtain(),
            Furniture::Vase => vessel(&[
                (0., -1.),
                (0.56, -1.),
                (0.9, -0.7),
                (1., -0.25),
                (0.94, 0.18),
                (0.42, 0.62),
                (0.39, 1.),
                (0.32, 1.),
                (0.32, 0.55),
                (0., 0.48),
            ]),
            Furniture::Bowl => vessel(&[
                (0., -1.),
                (0.42, -1.),
                (0.72, -0.58),
                (0.97, 0.54),
                (1., 1.),
                (0.94, 1.),
                (0.89, 0.54),
                (0.64, -0.37),
                (0.37, -0.69),
                (0., -0.69),
            ]),
            Furniture::Cushion => {
                let mut m = CpuMesh::sphere(16);
                let mut pts = m.positions.to_f32();
                for p in &mut pts {
                    let round = |v: f32| v.signum() * v.abs().powf(0.48);
                    p.y = round(p.y);
                    p.z = round(p.z);
                    p.x = p.x.signum() * p.x.abs().powf(0.85);
                }
                m.positions = Positions::F32(pts);
                m.compute_normals();
                m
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
        Furniture::Drape
        | Furniture::Rod
        | Furniture::Paint
        | Furniture::Cushion
        | Furniture::Bowl
        | Furniture::Vase => block(LINEN, 0., 0., 0., d, h, w),
        Furniture::Book => {
            for y in [0., h * 0.88] {
                block(NAVY, 0., y, 0., d, h * 0.12, w);
            }
            block(LINEN, 0., h * 0.12, 0., d * 0.94, h * 0.76, w * 0.97);
        }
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
        _ => unreachable!("studio model"),
    }
    model
}

// Both surfaces use unit bounds, resized by the shared preset transform.
fn vessel(profile: &[(f32, f32)]) -> CpuMesh {
    let mut points = vec![];
    let ring = |(r, y): (f32, f32), i: usize| {
        let t = std::f32::consts::TAU * ((i % 32) as f32 / 32.);
        vec3(r * t.cos(), y, r * t.sin())
    };
    for pair in profile.windows(2) {
        for i in 0..32 {
            let a = ring(pair[0], i);
            let b = ring(pair[1], i);
            let c = ring(pair[1], i + 1);
            let d = ring(pair[0], i + 1);
            if b != c {
                points.extend([a, b, c])
            }
            if a != d {
                points.extend([a, c, d])
            }
        }
    }
    let mut mesh = CpuMesh {
        positions: Positions::F32(points),
        ..Default::default()
    };
    mesh.compute_normals();
    mesh
}

fn curtain() -> CpuMesh {
    let point = |i: usize, side: f32, y: f32| {
        let z = i as f32 / 24. - 1.;
        let wave = (i as f32 * std::f32::consts::FRAC_PI_4).sin();
        vec3(0.94 * wave + side * 0.06, y, z * (0.96 - 0.04 * y))
    };
    let mut points = vec![];
    let mut quad = |a, b, c, d| points.extend([a, b, c, a, c, d]);
    for i in 0..48 {
        let [a, b, c, d] =
            [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)].map(|(side, y)| point(i, side, y));
        let [e, f, g, h] =
            [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)].map(|(side, y)| point(i + 1, side, y));
        quad(a, b, f, e);
        quad(b, c, g, f);
        quad(c, d, h, g);
        quad(d, a, e, h);
        if i == 0 {
            quad(d, c, b, a)
        }
        if i == 47 {
            quad(e, f, g, h)
        }
    }
    let mut mesh = CpuMesh {
        positions: Positions::F32(points),
        ..Default::default()
    };
    mesh.compute_normals();
    mesh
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
