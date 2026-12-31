mod ai;
mod chief;
mod preview;
mod ui;
use ai::{Api, Palette};
use anyhow::{Context as _, Result, ensure};
use chief::{Design, House, Room};
use eframe::egui::{self, TextureHandle};
use egui_file_dialog::FileDialog;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::Write,
    path::PathBuf,
    sync::mpsc::{self, Receiver},
};

#[derive(Default, Serialize, Deserialize)]
struct Studio {
    source: Option<String>,
    room: usize,
    refs: Vec<String>,
    palettes: Vec<Palette>,
    selected: usize,
    revisions: Vec<Revision>,
    current: usize,
    brief: String,
}
#[derive(Serialize, Deserialize)]
struct Revision {
    image: String,
    prompt: String,
    room: usize,
    palette: Palette,
    design: Option<Design>,
}
impl Studio {
    fn validate(&self, house: Option<&House>) -> Result<()> {
        ensure!(
            self.source == house.map(|h| h.identity()),
            "Open the matching Chief project and plan before restoring this session"
        );
        let count = house.map_or(1, |h| h.rooms.len());
        ensure!(
            (self.revisions.is_empty() || !self.palettes.is_empty())
                && self.room < count
                && self.current < self.revisions.len().max(1)
                && self.selected < self.palettes.len().max(1),
            "Invalid session selection"
        );
        for r in &self.revisions {
            ensure!(r.room < count, "Invalid room");
            ai::decode(&r.image)?;
        }
        for i in &self.refs {
            ai::decode(i)?;
        }
        Ok(())
    }
}
#[derive(Default, Copy, Clone, PartialEq)]
enum Action {
    #[default]
    Open,
    Refs,
    Save,
    Restore,
    Photo,
    Wire,
    Chief,
    Schedule,
    Import,
}
enum Done {
    House(Box<House>),
    Plans(PathBuf, Vec<String>),
    Palettes(Vec<Palette>),
    Render(Revision),
    Extract(Design),
    Saved,
}
#[derive(Default)]
struct App {
    house: Option<Box<House>>,
    demo: bool,
    plans: Option<(PathBuf, Vec<String>)>,
    session: Studio,
    step: usize,
    key: String,
    dialog: FileDialog,
    action: Action,
    job: Option<Receiver<Result<Done>>>,
    message: String,
    refs: Vec<TextureHandle>,
    photo: Option<TextureHandle>,
    perspective: bool,
    angle: f32,
    preview: Option<(String, TextureHandle)>,
    wire: Option<TextureHandle>,
}
fn write_new(mut path: PathBuf, ext: &str, data: &[u8]) -> Result<()> {
    path.set_extension(ext);
    let mut file =
        fs::File::create_new(&path).context("Choose a new filename in a writable folder")?;
    file.write_all(data)?;
    file.sync_all()?;
    Ok(())
}
impl App {
    fn room(&self) -> Room {
        self.house
            .as_ref()
            .map(|h| h.rooms[self.session.room].clone())
            .unwrap_or_else(Room::demo)
    }
    fn run(
        &mut self,
        ctx: &egui::Context,
        label: &str,
        task: impl FnOnce() -> Result<Done> + Send + 'static,
    ) {
        let (tx, rx) = mpsc::channel();
        self.job = Some(rx);
        self.message = label.into();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(task());
            ctx.request_repaint();
        });
    }
    fn open(&mut self, ctx: &egui::Context, path: PathBuf, plan: Option<String>) {
        self.plans = None;
        self.run(ctx, "Reading Chief project…", move || {
            match House::read(&path, plan.as_deref()) {
                Ok(h) => Ok(Done::House(Box::new(h))),
                Err(e) => {
                    if let Some(list) = e.downcast_ref::<atelier::import::Plans>() {
                        Ok(Done::Plans(path, list.0.clone()))
                    } else {
                        Err(e)
                    }
                }
            }
        });
    }
    fn poll(&mut self) {
        let Some(rx) = &self.job else { return };
        let result = match rx.try_recv() {
            Ok(v) => v,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(_) => Err(anyhow::anyhow!("Background operation interrupted")),
        };
        self.job = None;
        self.message.clear();
        match result {
            Err(e) => self.message = format!("{e:#}"),
            Ok(Done::House(h)) => {
                self.session = Studio {
                    source: Some(h.identity()),
                    refs: std::mem::take(&mut self.session.refs),
                    ..Default::default()
                };
                self.house = Some(h);
                self.demo = false;
                self.clear_images();
                self.step = 0;
            }
            Ok(Done::Plans(p, list)) => self.plans = Some((p, list)),
            Ok(Done::Palettes(v)) => {
                self.session.palettes = v;
                self.session.selected = 0;
                self.step = 1;
            }
            Ok(Done::Render(r)) => {
                self.session.current = self.session.revisions.len();
                self.session.revisions.push(r);
                self.session.brief.clear();
                self.photo = None;
                self.step = 3;
            }
            Ok(Done::Extract(mut v)) => {
                if let Some(h) = &self.house {
                    let r = &self.session.revisions[self.session.current];
                    v.decorate(&h.rooms[r.room], &h.doc, r.palette.colors);
                }
                self.session.revisions[self.session.current].design = Some(v);
                self.step = 4;
            }
            Ok(Done::Saved) => {
                self.message = "Chief copy written. Check it in Chief Architect before use.".into()
            }
        }
    }
    fn clear_images(&mut self) {
        self.photo = None;
        self.wire = None;
        self.refs.clear();
    }
    fn choose(&mut self, action: Action) {
        self.action = action;
        self.message.clear();
        self.dialog = FileDialog::new();
        match action {
            Action::Open | Action::Restore | Action::Import => self.dialog.pick_file(),
            Action::Refs => self.dialog.pick_multiple(),
            _ => {
                let name = match action {
                    Action::Save => "design.studio",
                    Action::Wire => "plan.png",
                    Action::Photo => "render.png",
                    Action::Chief => "furnished.CAproj",
                    _ => "schedule.json",
                };
                self.dialog = FileDialog::new().default_file_name(name);
                self.dialog.save_file();
            }
        }
    }
    fn files(&mut self, ctx: &egui::Context) -> Result<()> {
        self.dialog.update(ctx);
        if let Some(paths) = self.dialog.take_picked_multiple() {
            self.add_refs(paths)?;
        }
        let Some(mut path) = self.dialog.take_picked() else {
            return Ok(());
        };
        match self.action {
            Action::Open => self.open(ctx, path, None),
            Action::Refs => self.add_refs(vec![path])?,
            Action::Save => {
                write_new(path, "studio", &serde_json::to_vec(&self.session)?)?;
                self.message = "Session saved".into();
            }
            Action::Restore => {
                let session: Studio = serde_json::from_slice(&fs::read(path)?)?;
                session.validate(self.house.as_deref())?;
                self.demo = self.house.is_none();
                self.session = session;
                self.clear_images();
                self.step = if self.session.revisions.is_empty() {
                    0
                } else {
                    3
                };
            }
            Action::Wire => {
                write_new(path, "png", &png(&ai::wire(&self.room())?)?)?;
                self.message = "Wireframe saved".into();
            }
            Action::Import => {
                let img = image::load_from_memory(&fs::read(path)?)?;
                let r = Revision {
                    image: ai::encode(img, image::ImageFormat::Png)?,
                    prompt: "Imported image".into(),
                    room: self.session.room,
                    palette: self.session.palettes[self.session.selected].clone(),
                    design: None,
                };
                self.session.current = self.session.revisions.len();
                self.session.revisions.push(r);
                self.photo = None;
                self.step = 3;
            }
            action => {
                let r = self
                    .session
                    .revisions
                    .get(self.session.current)
                    .context("Select a render")?;
                if action == Action::Photo {
                    write_new(path, "png", &png(&r.image)?)?;
                    self.message = "Image saved".into();
                    return Ok(());
                }
                let d = r.design.as_ref().context("Extract the design first")?;
                if action == Action::Schedule {
                    write_new(path, "json", &serde_json::to_vec_pretty(d)?)?;
                    self.message = "Schedule saved".into();
                } else {
                    path.set_extension("CAproj");
                    let house = self.house.as_ref().context("Open a Chief project first")?;
                    let (doc, history) = house.apply(&house.rooms[r.room], d)?;
                    self.run(ctx, "Writing and checking the new archive…", move || {
                        doc.export_chief(&path, &history, false)?;
                        Ok(Done::Saved)
                    });
                }
            }
        }
        Ok(())
    }
    fn add_refs(&mut self, paths: Vec<PathBuf>) -> Result<()> {
        let data: Vec<_> = paths
            .iter()
            .map(|p| {
                ai::reference(&fs::read(p)?).with_context(|| format!("Cannot read {}", p.display()))
            })
            .collect::<Result<_>>()?;
        self.session.refs.extend(data);
        Ok(())
    }
    fn generate(&mut self, ctx: &egui::Context, edit: bool) {
        let api = Api::new(self.key.clone());
        let room = self.room();
        let index = self.session.room;
        let refs = self.session.refs.clone();
        let prev = edit.then(|| &self.session.revisions[self.session.current]);
        let palette = prev
            .map(|r| &r.palette)
            .unwrap_or_else(|| &self.session.palettes[self.session.selected])
            .clone();
        let prior = prev.map(|r| r.image.clone());
        let prompt = ai::prompt(&room, &palette, &self.session.brief, edit);
        self.run(ctx, "Rendering with OpenAI…", move || {
            let image = api?.render(prompt.clone(), ai::wire(&room)?, &refs, prior.as_deref())?;
            Ok(Done::Render(Revision {
                image,
                prompt,
                room: index,
                palette,
                design: None,
            }))
        });
    }
}
fn png(data: &str) -> Result<Vec<u8>> {
    use base64::Engine;
    Ok(base64::engine::general_purpose::STANDARD.decode(data)?)
}
fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1190., 810.])
            .with_min_inner_size([900., 640.]),
        ..Default::default()
    };
    eframe::run_native(
        "Atelier  /  Interior design",
        options,
        Box::new(|cc| {
            ui::style(&cc.egui_ctx);
            let mut app = App {
                key: std::env::var("OPENAI_API_KEY")
                    .or_else(|_| std::env::var("ASTRA_API_KEY"))
                    .unwrap_or_default(),
                ..Default::default()
            };
            if let Some(p) = std::env::args_os().nth(1) {
                app.open(&cc.egui_ctx, p.into(), None);
            }
            Ok(Box::new(app))
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use atelier::{
        library::Furniture,
        model::{Floor, ObjectId, Opening, OpeningKind, Wall},
    };
    use chief::Piece;
    #[test]
    fn inches_to_room_and_openings() {
        let floor = Floor {
            index: 2,
            rooms: vec![atelier::model::Room {
                name: "Den".into(),
                center: three_d_asset::prelude::vec3(1.27, 4.524, 0.),
                extent: [2.54, 2.54],
                size: 3.6,
            }],
            walls: vec![Wall {
                origin: [0., 50.],
                direction: [1., 0.],
                length: 100.,
                depth: 4.,
                profiles: vec![],
                openings: vec![Opening {
                    kind: OpeningKind::Window,
                    sections: vec![[25., 36., 72.], [75., 36., 72.]],
                }],
            }],
        };
        let room = &chief::rooms(&floor)[0];
        assert_eq!(room.floor, 2);
        assert!((room.pivot[1] - 3.).abs() < 1e-5);
        assert_eq!(room.wire().get_pixel(512, 62).0, [55, 148, 183]);
    }
    #[test]
    fn model_transform_finish_and_preview() -> Result<()> {
        let room = Room::demo();
        let house = House {
            rooms: vec![room.clone()],
            first: 0,
            doc: Default::default(),
        };
        let mut piece = Piece::new(Furniture::Sofa);
        piece.at = [0.5, 0.2];
        piece.size[0] *= 1.2;
        piece.turn = 90.;
        let mut design = Design {
            items: vec![piece],
            ..Default::default()
        };
        let (doc, h) = house.apply(&room, &design)?;
        let id = ObjectId::Imported { floor: 1, index: 0 };
        assert_eq!(doc.symbol_frame(id).unwrap().0, [0.5, 0., 0.2]);
        assert_eq!(h.placement(id).yaw, 90.);
        assert_eq!(h.placement(id).scale[0], 1.2);
        assert_eq!(h.finish(0).tint, design.items[0].rgb);
        assert!(h.finish(0).solid_colour);
        let im = preview::render(&room, &design, [220; 3], 30.)?;
        assert!(
            im.pixels()
                .filter(|p| p.0[0] != p.0[1] && p.0[0] != 242)
                .count()
                > 2000
        );
        design.items[0].at[0] = 6.;
        assert!(house.apply(&room, &design).is_err());
        design.items[0].include = false;
        assert!(house.apply(&room, &design).is_err());
        Ok(())
    }
    #[test]
    fn session_round_trip_and_source_guard() -> Result<()> {
        let mut s = Studio {
            palettes: ui::samples(),
            ..Default::default()
        };
        s.revisions.push(Revision {
            room: 0,
            image: ai::wire(&Room::demo())?,
            prompt: "Oak".into(),
            palette: s.palettes[0].clone(),
            design: Some(Design::default()),
        });
        let data = serde_json::to_vec(&s)?;
        let mut restored: Studio = serde_json::from_slice(&data)?;
        restored.validate(None)?;
        assert_eq!(restored.revisions[0].prompt, "Oak");
        restored.source = Some("another plan".into());
        assert!(restored.validate(None).is_err());
        Ok(())
    }
    #[test]
    fn invalid_archive_and_no_overwrite() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let p = dir.path().join("test.caproj");
        fs::write(&p, b"invalid")?;
        assert!(House::read(&p, None).is_err());
        assert!(write_new(p.clone(), "caproj", b"replacement").is_err());
        assert_eq!(fs::read(p)?, b"invalid");
        Ok(())
    }
    #[test]
    #[ignore = "Requires a local compatible X17/X18 project"]
    fn chief_copy_roundtrip() -> Result<()> {
        let path = PathBuf::from(std::env::var_os("CHIEF_SAMPLE").context("Set CHIEF_SAMPLE")?);
        let plan = std::env::var("CHIEF_PLAN").ok();
        let house = House::read(&path, plan.as_deref())?;
        let temp = tempfile::tempdir()?;
        let out = std::env::var_os("CHIEF_OUTPUT")
            .map(PathBuf::from)
            .unwrap_or_else(|| temp.path().join("copy.CAproj"));
        let room = house
            .rooms
            .iter()
            .filter(|r| r.width > 2. && r.depth > 2. && r.floor == 1)
            .max_by_key(|r| r.name.eq_ignore_ascii_case("living"))
            .context("No first-floor room")?;
        let design = Design {
            items: vec![Piece {
                turn: 90.,
                size: [0.6, 0.95, 0.48],
                ..Piece::new(Furniture::Chair)
            }],
            ..Default::default()
        };
        let (doc, h) = house.apply(room, &design)?;
        doc.export_chief(&out, &h, false)?;
        assert!(doc.export_chief(&out, &h, false).is_err());
        let selected = house
            .doc
            .selected_plan()
            .context("Expected embedded plan")?;
        // A furniture edit should leave every other member byte-for-byte intact.
        let mut before = zip::ZipArchive::new(fs::File::open(&path)?)?;
        let mut after = zip::ZipArchive::new(fs::File::open(&out)?)?;
        assert_eq!(before.len(), after.len());
        for i in 0..before.len() {
            let mut a = before.by_index_raw(i)?;
            let index = after
                .index_for_name(a.name())
                .context("Missing archive member")?;
            let mut b = after.by_index_raw(index)?;
            if a.name() != selected {
                let hash = |r: &mut dyn std::io::Read| -> Result<blake3::Hash> {
                    let mut h = blake3::Hasher::new();
                    std::io::copy(r, &mut h)?;
                    Ok(h.finalize())
                };
                assert_eq!(hash(&mut a)?, hash(&mut b)?, "Changed member {}", a.name());
            }
        }
        eprintln!(
            "Checked {} unrelated members, room {} on floor {}",
            before.len() - 1,
            room.name,
            room.floor
        );
        // Verify an actual inserted symbol, since any archive edit changes its digest.
        let reopened = atelier::document::open(&out, plan.as_deref())?;
        assert!(
            reopened.project.owners.values().any(|&id| {
                if reopened.document.symbol_name(id) != Some(Furniture::Chair.label()) {
                    return false;
                }
                let Some((pivot, yaw, size)) = reopened.document.symbol_frame(id) else {
                    return false;
                };
                (yaw.to_degrees() - 90.).abs() < 1e-5
                    && pivot
                        .into_iter()
                        .chain(size)
                        .zip(room.pivot.into_iter().chain(design.items[0].size))
                        .all(|(a, b)| (a - b).abs() < 1e-5)
            }),
            "Inserted chair or its transform missing after reimport"
        );
        let rooms: Vec<_> = reopened
            .project
            .floors
            .iter()
            .flat_map(chief::rooms)
            .collect();
        assert_eq!(rooms, house.rooms);
        assert_eq!(reopened.document.selected_plan(), Some(selected));
        assert_ne!(reopened.document.source_digest(), house.doc.source_digest());
        let mut original = blake3::Hasher::new();
        original.update_reader(fs::File::open(&path)?)?;
        assert_eq!(
            original.finalize().to_hex().as_str(),
            house.doc.source_digest()
        );
        Ok(())
    }
}
