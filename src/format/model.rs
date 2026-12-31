//! CPU assets and architectural data. No window, GPU handles or ECS entities.
pub(crate) use three_d_asset::{
    Geometry as CpuGeometry, Indices, Model as CpuModel, PbrMaterial as CpuMaterial, Positions,
    Texture2D as CpuTexture, TextureData, TriMesh as CpuMesh, prelude::*,
};

/// Plan coordinates and profile dimensions are in native inches, Z up.
/// Profiles describe [start, end] distances and the two endpoint elevations.
#[derive(Debug, Clone)]
pub struct Wall {
    pub origin: [f64; 2],
    pub direction: [f64; 2],
    pub length: f64,
    pub depth: f64,
    pub profiles: Vec<Profile>,
    pub openings: Vec<Opening>,
}
#[derive(Debug, Clone)]
pub struct Profile {
    pub along: [f64; 2],
    pub heights: [f64; 2],
}
#[derive(Debug, Clone)]
pub struct Opening {
    pub kind: OpeningKind,
    /// Sorted cross-sections [distance along wall, sill, head].
    pub sections: Vec<[f64; 3]>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpeningKind {
    Door,
    Window,
    Void,
}

pub struct Room {
    pub name: String,
    /// Camera eye in model metres, 60 inches above the stored floor.
    pub center: Vec3,
    /// Plan-aligned width (X) and depth (Z) in metres. These are the
    /// recorded extents, not a polygon for clipping concave rooms.
    pub extent: [f32; 2],
    pub size: f32,
}
pub struct Floor {
    pub index: usize,
    pub walls: Vec<Wall>,
    pub rooms: Vec<Room>,
}
/// Identity within a loaded document, independent of material batching.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum ObjectId {
    Wall { floor: usize, index: usize },
    Symbol { floor: usize, index: usize },
    Part(usize),
    Imported { floor: usize, index: usize },
}

/// Operation of a reconstructed door. Fixed sidelights and empty passages
/// have no movable geometry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DoorMotion {
    Swing,
    Bypass,
    Slide,
    Fold,
    Overhead,
}

#[derive(Debug)]
pub struct Door {
    pub wall: ObjectId,
    pub motion: DoorMotion,
    /// A foundation clearance can repeat a door entirely above its own wall.
    pub has_host: bool,
    /// Bottom edges, in model metres, including track offsets.
    pub leaves: Vec<[Vec3; 2]>,
    pub height: f32,
    pub reversed: bool,
}

/// A material batch can mix several doors, handles and fixed windows.
/// Keep the original mesh ordering used by saved design fingerprints.
#[derive(Debug, Clone)]
pub struct LeafSpan {
    pub door: usize,
    pub leaf: usize,
    pub vertices: std::ops::Range<usize>,
}

/// One symbol placement inside a material batch. A built-in appliance can
/// share a batch with a freestanding symbol or a different cabinet.
#[derive(Debug, Clone)]
pub struct SymbolSpan {
    pub vertices: std::ops::Range<usize>,
    pub built_in: bool,
}

/// Additional legacy deck and tread geometry used in a walkthrough.
/// Kept outside the editable mesh list so older designs retain their IDs.
pub struct WalkSurface {
    pub floor: usize,
    pub stairs: bool,
    pub points: Vec<Vec3>,
}

/// Top faces before finish subdivision. XY and height in native inches.
pub struct Deck {
    pub floor: usize,
    pub height: f32,
    pub triangles: Vec<[[f32; 2]; 3]>,
}

pub struct Project {
    pub(crate) import_warnings: Vec<String>,
    pub decks: Vec<Deck>,
    pub(crate) interior: crate::interior::Interior,
    /// Verified top-level symbol placement offsets inside the uncompressed plan.
    pub(crate) anchors: std::collections::BTreeMap<ObjectId, usize>,
    pub(crate) member: Option<String>,
    pub(crate) modern: bool,
    /// Native multi-mesh objects keyed by final geometry index.
    pub owners: std::collections::HashMap<usize, ObjectId>,
    pub walk_surfaces: Vec<WalkSurface>,
    pub doors: Vec<Door>,
    pub door_spans: std::collections::HashMap<usize, Vec<LeafSpan>>,
    pub symbol_spans: std::collections::HashMap<usize, Vec<SymbolSpan>>,
    pub model: CpuModel,
    pub floors: Vec<Floor>,
}
impl From<CpuModel> for Project {
    fn from(model: CpuModel) -> Self {
        Self {
            import_warnings: vec![],
            model,
            doors: vec![],
            decks: vec![],
            walk_surfaces: vec![],
            door_spans: Default::default(),
            symbol_spans: Default::default(),
            interior: Default::default(),
            anchors: Default::default(),
            member: None,
            modern: false,
            owners: Default::default(),
            floors: vec![],
        }
    }
}
