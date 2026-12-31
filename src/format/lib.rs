//! Chief Architect plan reader and copy writer adapted from Projviewer.
//! See docs/format/ORIGIN.md for provenance and scope.
macro_rules! report { ($($arg:tt)*) => { eprintln!($($arg)*) } }
pub mod document;
pub mod edit;
mod geometry;
pub mod import;
pub mod interior;
pub mod library;
pub mod model;
mod native;
mod plan;
pub mod swatch;
use anyhow::{Result, ensure};
use model::*;

pub fn load(
    path: &std::path::Path,
    choice: Option<&str>,
) -> Result<(Project, AxisAlignedBoundingBox)> {
    load_layout(path, choice, import::Layout::Worktops)
}

fn load_layout(
    path: &std::path::Path,
    choice: Option<&str>,
    layout: import::Layout,
) -> Result<(Project, AxisAlignedBoundingBox)> {
    let mut project = import::selected_layout(path, choice, layout)?;
    let (bounds, count) = prepare(&mut project.model)?;
    report!(
        "{count} triangles in {} parts • size {:?}",
        project.model.geometries.len(),
        bounds.size()
    );
    Ok((project, bounds))
}

pub fn prepare(scene: &mut CpuModel) -> Result<(AxisAlignedBoundingBox, usize)> {
    let mut bounds = AxisAlignedBoundingBox::EMPTY;
    let mut count = 0;
    for part in &mut scene.geometries {
        let CpuGeometry::Triangles(mesh) = &mut part.geometry else {
            continue;
        };
        mesh.validate()?;
        if mesh.triangle_count() == 0 {
            continue;
        }
        count += mesh.triangle_count();
        if mesh.normals.is_none() {
            mesh.compute_normals();
        }
        bounds.expand_with_aabb(mesh.compute_aabb().transformed(part.transformation));
    }
    ensure!(
        count > 0 && bounds.size().magnitude().is_finite() && bounds.size().magnitude() > 0.,
        "No usable 3D triangles"
    );
    Ok((bounds, count))
}
