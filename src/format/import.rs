use crate::model::Project;
use anyhow::{Context, Result, bail, ensure};
use std::{fs, io::Read, path::Path};
pub fn ext(path: &Path) -> String {
    path.extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase()
}

#[derive(Debug)]
pub struct Plans(pub Vec<String>);

impl std::fmt::Display for Plans {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Select one of these plans\n{}", self.0.join("\n"))
    }
}
impl std::error::Error for Plans {}

// Saved surface indices refer to a specific generation of the native importer.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Layout {
    Merged,
    #[default]
    Worktops,
    /// Separate floor coverings and wall faces at room boundaries.
    RoomSurfaces,
}

pub fn load(path: &Path) -> Result<Project> {
    selected(path, None)
}

pub fn selected(path: &Path, choice: Option<&str>) -> Result<Project> {
    selected_layout(path, choice, Layout::Worktops)
}

pub(crate) fn selected_layout(
    path: &Path,
    choice: Option<&str>,
    layout: Layout,
) -> Result<Project> {
    ensure!(
        choice.is_none() || matches!(ext(path).as_str(), "caproj" | "zip"),
        "Plan selection requires a CAproj file"
    );
    match ext(path).as_str() {
        "caproj" | "zip" => project(path, choice, layout),
        "plan" => {
            let file = fs::File::open(path).with_context(|| format!("Open {}", path.display()))?;
            let data = checked_plan(path, None, file.metadata()?.len(), file)?;
            crate::plan::read(
                &data,
                Some(crate::plan::Assets::Directory(asset_dir(path))),
                layout,
            )
            .map_err(|e| native_error(path, None, e))
        }
        _ => bail!("Expected a Chief Architect project or plan"),
    }
}
pub(crate) fn asset_dir(path: &Path) -> std::path::PathBuf {
    let dir = path.parent().unwrap_or(Path::new(""));
    let root = if dir.ends_with("Plans and Layouts") {
        dir.parent().unwrap_or(dir)
    } else {
        dir
    };
    root.join("Assets")
}

const PLAN_LIMIT: u64 = 512 * 1024 * 1024;

fn native_error(source: &Path, member: Option<&str>, error: anyhow::Error) -> anyhow::Error {
    let plan = member.map_or_else(String::new, |name| format!(" / {name}"));
    anyhow::anyhow!(
        "Cannot read {}{plan}. {error:#}. Choose an intact supported X17 or X18 plan up to 512 MiB.",
        source.display()
    )
}

// Size metadata permits early rejection of large files. Keep the streaming
// limit in plan_bytes as a separate guard for changed or inaccurate sizes.
fn checked_plan(
    path: &Path,
    member: Option<&str>,
    size: u64,
    reader: impl Read,
) -> Result<Vec<u8>> {
    if size > PLAN_LIMIT {
        return Err(native_error(
            path,
            member,
            anyhow::anyhow!("Plan exceeds 512 MiB"),
        ));
    }
    plan_bytes(reader).map_err(|e| native_error(path, member, e))
}

pub(crate) fn plan_bytes(reader: impl Read) -> Result<Vec<u8>> {
    let mut data = Vec::new();
    reader.take(PLAN_LIMIT + 1).read_to_end(&mut data)?;
    ensure!(data.len() <= PLAN_LIMIT as usize, "Plan exceeds 512 MiB");
    Ok(data)
}

/// Exact archive member names, in the same order as the interactive plan chooser.
pub fn plan_members<R: Read + std::io::Seek>(archive: &zip::ZipArchive<R>) -> Vec<String> {
    let mut names: Vec<_> = archive
        .file_names()
        .filter(|n| ext(Path::new(n)) == "plan")
        .map(String::from)
        .collect();
    names.sort();
    names
}

fn project(path: &Path, choice: Option<&str>, layout: Layout) -> Result<Project> {
    let file = fs::File::open(path)?;
    let mut archive = zip::ZipArchive::new(file).context("Invalid Chief project archive")?;
    let plans = plan_members(&archive);
    if let Some(name) = choice {
        ensure!(
            plans.iter().any(|n| n == name),
            "Plan {name} is missing in {}. Open the original archive or select another plan.",
            path.display()
        );
    } else if plans.len() > 1 {
        return Err(Plans(plans).into());
    }
    if let Some(name) = choice.or_else(|| plans.first().map(String::as_str)) {
        let entry = archive
            .by_name(name)
            .map_err(|e| native_error(path, Some(name), e.into()))?;
        let data = checked_plan(path, Some(name), entry.size(), entry)?;
        eprintln!(
            "Reading {name} • experimental native reconstruction, some elements and finishes omitted"
        );
        let mut project = crate::plan::read(
            &data,
            Some(crate::plan::Assets::Archive(&mut archive)),
            layout,
        )
        .map_err(|e| native_error(path, Some(name), e))?;
        project.member = Some(name.to_owned());
        return Ok(project);
    }
    bail!("No native plan in project")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::{ZipWriter, write::SimpleFileOptions};
    #[test]
    fn multiple_plans_require_an_explicit_member() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let path = temp.path().join("multi.CAproj");
        let mut archive = ZipWriter::new(fs::File::create(&path)?);
        for (name, data) in [
            ("West/Main.PLAN", &b"old"[..]),
            ("East/Main.plan", &b"\x01\xca\x1a\x10\0\0"[..]),
        ] {
            archive.start_file(name, SimpleFileOptions::default())?;
            archive.write_all(data)?;
        }
        archive.finish()?;
        let error = load(&path).err().unwrap();
        assert_eq!(
            error.downcast_ref::<Plans>().unwrap().0,
            ["East/Main.plan", "West/Main.PLAN"]
        );
        for (name, expected) in [
            ("East/Main.plan", "section directory"),
            ("West/Main.PLAN", "version"),
            ("unknown", "missing"),
        ] {
            assert!(
                selected(&path, Some(name))
                    .err()
                    .unwrap()
                    .to_string()
                    .contains(expected)
            );
        }

        Ok(())
    }
}
