use super::*;
use atelier::library::Furniture;
use egui::*;
const INK: Color32 = Color32::from_rgb(32, 57, 51);
const PAPER: Color32 = Color32::from_rgb(248, 247, 242);
const MOSS: Color32 = Color32::from_rgb(53, 91, 76);
const CLAY: Color32 = Color32::from_rgb(166, 78, 43);
const FAINT: Color32 = Color32::from_rgb(226, 231, 221);
const TITLES: [&str; 5] = [
    "Project & inspiration",
    "Colour direction",
    "Room wireframe",
    "Render studio",
    "Furniture & finishes",
];
pub fn style(ctx: &Context) {
    let mut s = Style {
        visuals: Visuals::light(),
        ..Default::default()
    };
    s.visuals.override_text_color = Some(INK);
    s.visuals.panel_fill = PAPER;
    s.visuals.selection.bg_fill = Color32::from_rgb(191, 211, 193);
    s.visuals.widgets.inactive.bg_fill = FAINT;
    s.visuals.widgets.inactive.weak_bg_fill = FAINT;
    s.visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(210, 222, 210);
    s.spacing.item_spacing = vec2(10., 10.);
    s.spacing.button_padding = vec2(14., 9.);
    s.spacing.interact_size.y = 30.;
    s.text_styles
        .insert(TextStyle::Body, FontId::proportional(16.));
    s.text_styles
        .insert(TextStyle::Button, FontId::proportional(15.));
    ctx.set_style(s);
}
fn primary(ui: &mut Ui, label: &str) -> bool {
    ui.add(
        Button::new(RichText::new(label).color(Color32::WHITE))
            .fill(MOSS)
            .corner_radius(6),
    )
    .clicked()
}
fn room_label(rooms: &[Room], index: usize) -> String {
    let room = &rooms[index];
    let same = |r: &&Room| r.floor == room.floor && r.name.eq_ignore_ascii_case(&room.name);
    let suffix = if rooms.iter().filter(same).count() > 1 {
        format!(" ({})", rooms[..=index].iter().filter(same).count())
    } else {
        String::new()
    };
    format!(
        "Floor {}   /   {}{}   •   {:.2} × {:.2} m",
        room.floor, room.name, suffix, room.width, room.depth
    )
}
fn tag(ui: &mut Ui, label: &str) {
    ui.label(RichText::new(label).size(12.).strong().color(CLAY));
}
fn card() -> Frame {
    Frame::new()
        .fill(Color32::WHITE)
        .inner_margin(20)
        .corner_radius(12)
        .stroke(Stroke::new(1., FAINT))
}
fn texture(ctx: &Context, data: &str) -> Result<TextureHandle> {
    let img = ai::decode(data)?.to_rgba8();
    Ok(ctx.load_texture(
        "studio",
        ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], &img),
        TextureOptions::LINEAR,
    ))
}
fn picture(ui: &mut Ui, img: &TextureHandle, width: f32, height: f32) {
    ui.add(
        Image::new(img)
            .fit_to_exact_size(
                img.size_vec2() * (width / img.size_vec2().x).min(height / img.size_vec2().y),
            )
            .corner_radius(7),
    );
}
fn swatches(ui: &mut Ui, p: &Palette) {
    let w = ui.available_width() / 5.;
    let (r, _) = ui.allocate_exact_size(vec2(w * 5., 64.), Sense::hover());
    for (i, &[a, b, c]) in p.colors.iter().enumerate() {
        let tile = Rect::from_min_size(r.min + vec2(i as f32 * w, 0.), vec2(w - 2., 42.));
        ui.painter()
            .rect_filled(tile, 4, Color32::from_rgb(a, b, c));
        ui.painter().text(
            tile.center_bottom() + vec2(0., 5.),
            Align2::CENTER_TOP,
            format!("#{a:02X}{b:02X}{c:02X}"),
            FontId::monospace(11.),
            INK,
        );
    }
}
// A small mid-century elevation drawn at the current panel width.
fn illustration(ui: &mut Ui) {
    let w = ui.available_width();
    let (r, _) = ui.allocate_exact_size(vec2(w, 154.), Sense::hover());
    let p = ui.painter_at(r);
    let at = |x: f32, y: f32| pos2(r.center().x + x, r.top() + y);
    let color = |n: u32| Color32::from_rgb((n >> 16) as u8, (n >> 8) as u8, n as u8);
    let block = |x, y, w, h, d, c| {
        p.rect_filled(Rect::from_min_size(at(x, y), vec2(w, h)), d, color(c));
    };
    p.rect_filled(r, 10, color(0xebe2d4));
    block(-w / 2., 126., w, 28., 0, 0xd6bd9f);
    block(-198., 12., 86., 114., 0, 0xfaf5dc);
    for x in [-172., -143.] {
        block(x, 12., 3., 114., 0, 0xebe2d4);
    }
    block(-198., 48., 86., 3., 0, 0xebe2d4);
    block(-58., 14., 90., 55., 1, 0x885539);
    block(-55., 17., 84., 49., 0, 0xf9f4e6);
    p.circle_filled(at(-26., 39.), 16., color(0xc3653e));
    block(-22., 35., 39., 24., 11, 0x9aab88);
    block(-128., 133., 262., 12., 5, 0xf2e6c9);
    for x in [-90., 61.] {
        block(x, 120., 6., 12., 0, 0x493522);
    }
    block(-93., 78., 161., 42., 11, 0x587064);
    for x in [-83., -10.] {
        block(x, 81., 71., 29., 7, 0x839781);
    }
    block(-92., 106., 158., 15., 5, 0x9ba88e);
    for x in [-102., 59.] {
        block(x, 95., 18., 27., 6, 0x526c5c);
    }
    block(-76., 90., 23., 19., 5, 0xc87547);
    block(21., 89., 25., 20., 5, 0xf0d4ae);
    block(110., 0., 2., 41., 0, 0x554631);
    p.circle_filled(at(111., 51.), 21., color(0xfff8de));
    block(85., 39., 52., 16., 7, 0xaa5d38);
    block(109., 106., 5., 22., 0, 0x6c432a);
    block(85., 102., 52., 6., 3, 0x915b38);
    for i in -3..=3 {
        let q = at(179. + i as f32 * 7., 59. + (i * i) as f32 * 3.);
        p.line_segment([at(179., 110.), q], Stroke::new(2., MOSS));
        p.circle_filled(q, 8., MOSS);
    }
    block(165., 101., 29., 27., 6, 0xaf6044);
    block(-26., 119., 5., 21., 0, 0x865633);
    block(40., 119., 5., 21., 0, 0x865633);
    block(-36., 116., 91., 7., 4, 0xaa7043);
}
impl eframe::App for App {
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        self.poll();
        let busy = self.job.is_some();
        SidePanel::left("nav")
            .exact_width(217.)
            .resizable(false)
            .frame(Frame::new().fill(INK).inner_margin(20))
            .show(ctx, |ui| {
                if busy {
                    ui.disable()
                }
                ui.add_space(14.);
                ui.label(RichText::new("Atelier").size(35.).color(PAPER).strong());
                ui.label(
                    RichText::new("I N T E R I O R S")
                        .color(Color32::from_rgb(222, 181, 143))
                        .size(12.),
                );
                ui.add_space(32.);
                let s = &self.session;
                let enabled = [
                    true,
                    !s.palettes.is_empty(),
                    !s.palettes.is_empty() && (self.demo || self.house.is_some()),
                    !s.revisions.is_empty(),
                    s.revisions
                        .get(s.current)
                        .is_some_and(|r| r.design.is_some()),
                ];
                for (i, label) in ["Project", "Palettes", "Room", "Renders", "Model"]
                    .iter()
                    .enumerate()
                {
                    let fill = if i == self.step {
                        MOSS
                    } else {
                        Color32::TRANSPARENT
                    };
                    if ui
                        .add_enabled(
                            enabled[i],
                            Button::new(
                                RichText::new(format!("0{}     {label}", i + 1)).color(PAPER),
                            )
                            .fill(fill)
                            .min_size(vec2(176., 42.)),
                        )
                        .clicked()
                    {
                        self.step = i;
                    }
                }
                ui.add_space(18.);
                if ui.button("Restore session").clicked() {
                    self.choose(Action::Restore)
                }
                if ui
                    .add_enabled(
                        self.demo || self.house.is_some(),
                        Button::new("Save session"),
                    )
                    .clicked()
                {
                    self.choose(Action::Save)
                }
                ui.add_space(16.);
                ui.label(RichText::new("OpenAI API key").color(PAPER));
                ui.add(
                    TextEdit::singleline(&mut self.key)
                        .password(true)
                        .hint_text("Session only"),
                );
                ui.label(
                    RichText::new(
                        "AI actions send images and design notes to OpenAI. Charges may apply.",
                    )
                    .color(FAINT)
                    .size(13.),
                );
            });
        if !self.message.is_empty() {
            TopBottomPanel::bottom("notice")
                .frame(Frame::new().inner_margin(14).fill(FAINT))
                .show(ctx, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        if busy {
                            ui.spinner();
                        } else if ui.small_button("Dismiss").clicked() {
                            self.message.clear();
                        }
                        ui.label(&self.message);
                    });
                });
        }
        CentralPanel::default()
            .frame(Frame::new().fill(PAPER).inner_margin(30))
            .show(ctx, |ui| {
                if busy {
                    ui.disable()
                }
                ScrollArea::vertical().id_salt(self.step).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    tag(
                        ui,
                        &format!("DESIGN WORKSPACE     /     0{}   OF   05", self.step + 1),
                    );
                    ui.label(RichText::new(TITLES[self.step]).size(32.).strong());
                    ui.add_space(6.);
                    let result = match self.step {
                        0 => self.start(ui),
                        1 => self.palettes(ui),
                        2 => self.plan(ui),
                        3 => self.renders(ui),
                        _ => self.model(ui),
                    };
                    if let Err(e) = result {
                        self.message = format!("{e:#}");
                    }
                });
            });
        if !busy && let Err(e) = self.files(ctx) {
            self.message = format!("{e:#}");
        }
    }
}
impl App {
    fn start(&mut self, ui: &mut Ui) -> Result<()> {
        let ready = self.house.is_some() || self.demo;
        if !ready {
            illustration(ui);
        }
        if let Some((path, plans)) = self.plans.clone() {
            tag(ui, "SELECT A PLAN");
            for plan in plans {
                if ui.button(&plan).clicked() {
                    self.open(ui.ctx(), path.clone(), Some(plan))
                }
            }
        }
        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            tag(ui, "01    /    THE HOUSE");
            if let Some(h) = &self.house {
                ui.heading(
                    h.doc
                        .source
                        .as_ref()
                        .and_then(|p| p.file_name())
                        .unwrap_or_default()
                        .to_string_lossy(),
                );
                ui.label(format!(
                    "{} rooms   •   {}",
                    h.rooms.len(),
                    h.doc.selected_plan().unwrap_or_default()
                ));
            } else if self.demo {
                ui.heading("Sample living room   /   5 × 4 m");
            } else {
                ui.label(
                    "Open your Chief Architect project to read its floors, rooms and openings.",
                );
            }
            ui.horizontal(|ui| {
                if primary(
                    ui,
                    if ready {
                        "Replace project…"
                    } else {
                        "Open .CAproj"
                    },
                ) {
                    self.choose(Action::Open)
                }
                if !ready && ui.button("Try sample room").clicked() {
                    self.demo = true;
                }
            });
            if ready {
                ui.small(
                    "Opening another project resets the session. Save first to keep your work.",
                );
            }
        });
        let inspiration = |ui: &mut Ui| -> Result<()> {
            ui.set_width(ui.available_width());
            tag(ui, "02    /    INSPIRATION");
            ui.label("Add rooms, materials and details you like. Select multiple JPEG, PNG or WebP files.");
            while self.refs.len() < self.session.refs.len() {
                self.refs
                    .push(texture(ui.ctx(), &self.session.refs[self.refs.len()])?)
            }
            let mut remove = None;
            ui.horizontal_wrapped(|ui| {
                for (i, img) in self.refs.iter().enumerate() {
                    ui.vertical(|ui| {
                        ui.set_width(110.);
                        picture(ui, img, 110., 82.);
                        if ui.small_button("Remove").clicked() {
                            remove = Some(i)
                        }
                    });
                }
            });
            if let Some(i) = remove {
                drop(self.refs.remove(i));
                self.session.refs.remove(i);
            }
            ui.horizontal_wrapped(|ui| {
                if ui
                    .button(format!("+   Add images   ({})", self.refs.len()))
                    .clicked()
                {
                    self.choose(Action::Refs)
                }
                ui.add_enabled_ui(ready && !self.refs.is_empty(), |ui| {
                    if primary(ui, "Generate palettes with AI") {
                        let refs = self.session.refs.clone();
                        let api = Api::new(self.key.clone());
                        self.run(ui.ctx(), "Analysing inspiration…", move || {
                            Ok(Done::Palettes(api?.palettes(&refs)?))
                        });
                    }
                });
                if ready && ui.button("Use sample palettes").clicked() {
                    self.session.palettes = samples();
                    self.session.selected = 0;
                    self.step = 1;
                }
            });
            Ok(())
        };
        card().show(ui, inspiration).inner
    }
    fn palettes(&mut self, ui: &mut Ui) -> Result<()> {
        ui.label("Select one scheme. Swatches run from walls and floors to upholstery, wood and accents.");
        for (i, p) in self.session.palettes.iter_mut().enumerate() {
            card()
                .stroke(Stroke::new(
                    2.,
                    if self.session.selected == i {
                        MOSS
                    } else {
                        FAINT
                    },
                ))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.radio_value(
                        &mut self.session.selected,
                        i,
                        RichText::new(&p.name).size(19.).strong(),
                    );
                    swatches(ui, p);
                    ui.label(&p.style);
                });
        }
        if primary(ui, "Choose a room") {
            self.step = 2;
        }
        Ok(())
    }
    fn plan(&mut self, ui: &mut Ui) -> Result<()> {
        if let Some(h) = &self.house {
            ComboBox::from_id_salt("room")
                .width(380.)
                .selected_text(room_label(&h.rooms, self.session.room))
                .show_ui(ui, |ui| {
                    for i in 0..h.rooms.len() {
                        if ui
                            .selectable_value(&mut self.session.room, i, room_label(&h.rooms, i))
                            .changed()
                        {
                            self.wire = None;
                        }
                    }
                });
        }
        let room = self.room();
        if self.wire.is_none() {
            self.wire = Some(texture(ui.ctx(), &ai::wire(&room)?)?)
        }
        ui.columns(2, |cols| -> Result<()> {
            let left = &mut cols[0];
            picture(
                left,
                self.wire.as_ref().unwrap(),
                left.available_width(),
                480.,
            );
            left.label("Blue  /  Windows      Orange  /  Doors & openings");
            if left.button("Save wireframe").clicked() {
                self.choose(Action::Wire)
            }
            let right = &mut cols[1];
            tag(right, "SELECTED SCHEME");
            let palette = &mut self.session.palettes[self.session.selected];
            right.heading(&palette.name);
            swatches(right, palette);
            right.add(
                TextEdit::multiline(&mut palette.style)
                    .desired_rows(4)
                    .desired_width(f32::INFINITY),
            );
            tag(right, "CAMERA & DESIGN NOTES");
            right.add(
                TextEdit::multiline(&mut self.session.brief)
                    .hint_text("View from the doorway, morning sun…")
                    .desired_rows(3)
                    .desired_width(f32::INFINITY),
            );
            right.small("Sends the plan, style, notes and up to 14 inspiration images to OpenAI.");
            if room.lines.is_empty() {
                right.label("No nearby walls decoded. Check the source plan.");
            } else if primary(right, "Render with AI") {
                self.generate(right.ctx(), false)
            }
            if right.button("Start a manual layout").clicked() {
                let palette = self.session.palettes[self.session.selected].clone();
                let mut design = Design::default();
                if self.demo {
                    for (k, x, z, turn, i) in [
                        (Furniture::Rug, 0., 0., 0., 0),
                        (Furniture::Sofa, -1.65, 0., 0., 2),
                        (Furniture::CoffeeTable, -0.25, 0., 0., 3),
                        (Furniture::Armchair, 1., -0.75, -140., 4),
                        (Furniture::FloorLamp, -1.9, 1.5, 0., 3),
                    ] {
                        design.items.push(chief::Piece {
                            at: [x, z],
                            turn,
                            rgb: palette.colors[i],
                            ..chief::Piece::new(k)
                        });
                    }
                }
                self.session.current = self.session.revisions.len();
                self.session.revisions.push(Revision {
                    image: ai::wire(&room)?,
                    prompt: "Manual layout from wireframe".into(),
                    room: self.session.room,
                    palette,
                    design: Some(design),
                });
                self.photo = None;
                self.perspective = true;
                self.step = 4;
            }
            if right.button("Import an existing render").clicked() {
                self.choose(Action::Import)
            }
            Ok(())
        })?;
        Ok(())
    }
    fn renders(&mut self, ui: &mut Ui) -> Result<()> {
        let s = &mut self.session;
        ui.horizontal_wrapped(|ui| {
            for i in 0..s.revisions.len() {
                if ui
                    .selectable_value(&mut s.current, i, format!("View {:02}", i + 1))
                    .changed()
                {
                    self.photo = None;
                }
            }
        });
        let r = &s.revisions[s.current];
        if s.room != r.room {
            s.room = r.room;
            self.wire = None;
        }
        if self.photo.is_none() {
            self.photo = Some(texture(ui.ctx(), &r.image)?)
        }
        ui.label(format!(
            "{}   /   {}",
            self.house.as_ref().map_or_else(
                || "Living room".to_owned(),
                |h| room_label(&h.rooms, r.room)
            ),
            r.palette.name
        ));
        picture(ui, self.photo.as_ref().unwrap(), ui.available_width(), 400.);
        ui.collapsing("View generation prompt", |ui| {
            ui.label(&r.prompt);
        });
        ui.add(
            TextEdit::multiline(&mut self.session.brief)
                .desired_rows(2)
                .hint_text("Describe changes to this view…")
                .desired_width(f32::INFINITY),
        );
        ui.horizontal_wrapped(|ui| {
            if primary(ui, "Revise with AI") {
                self.generate(ui.ctx(), true)
            }
            if ui.button("Save PNG").clicked() {
                self.choose(Action::Photo)
            }
            let r = &self.session.revisions[self.session.current];
            if r.design.is_some() {
                if ui.button("Review model").clicked() {
                    self.step = 4
                }
            } else {
                if ui.button("Extract items with AI").clicked() {
                    let api = Api::new(self.key.clone());
                    let room = self.room();
                    let img = r.image.clone();
                    self.run(
                        ui.ctx(),
                        "Identifying furnishings and finishes…",
                        move || Ok(Done::Extract(api?.extract(&room, img)?)),
                    );
                }
                if ui.button("Furnish manually").clicked() {
                    self.session.revisions[self.session.current].design = Some(Design::default());
                    self.step = 4;
                }
            }
        });
        Ok(())
    }
    fn model(&mut self, ui: &mut Ui) -> Result<()> {
        let index = self.session.revisions[self.session.current].room;
        if self.session.room != index {
            self.session.room = index;
            self.wire = None;
        }
        let room = self.room();
        if self.wire.is_none() {
            self.wire = Some(texture(ui.ctx(), &ai::wire(&room)?)?);
        }
        let r = &mut self.session.revisions[self.session.current];
        if self.photo.is_none() {
            self.photo = Some(texture(ui.ctx(), &r.image)?);
        }
        let d = r.design.as_mut().unwrap();
        if let Some(h) = &self.house {
            ui.label(room_label(&h.rooms, index));
        }
        if d.items.iter().any(|p|p.include&&p.kind().is_some_and(Furniture::studio)) &&
            ui.button("Fit detailed models with AI").on_hover_text("Send the reference image, wireframe and model sizes and colours to OpenAI. Save the fit as a new revision.").clicked(){
            let api=Api::new(self.key.clone());
            let (image,palette,prompt,design)=(r.image.clone(),r.palette.clone(),r.prompt.clone(),d.clone());
            self.run(ui.ctx(),"Fitting furniture to the reference…",move || {
                let fitted=api?.fit(&room,image.clone(),design)?;
                Ok(Done::Render(Revision{image,palette,prompt,room:index,design:Some(fitted)}))
            });
            return Ok(());
        }
        ui.label("Check estimated footprints against walls and existing furniture.");
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.perspective, false, "Source image");
            ui.selectable_value(&mut self.perspective, true, "3D furniture preview");
            if self.perspective {
                ui.add(Slider::new(&mut self.angle, -180.0..=180.0).text("Orbit °"));
            }
        });
        if self.perspective {
            let key = serde_json::to_string(&(index, &d.items, r.palette.colors[1], self.angle))?;
            if self.preview.as_ref().is_none_or(|(k, _)| k != &key) {
                let img = preview::render(&room, d, r.palette.colors[1], self.angle)?;
                let texture = ui.ctx().load_texture(
                    "preview",
                    ColorImage::from_rgb(
                        [img.width() as usize, img.height() as usize],
                        img.as_raw(),
                    ),
                    TextureOptions::LINEAR,
                );
                self.preview = Some((key, texture));
            }
            ui.small(
                "New pieces only. The rectangular floor shows the palette colour for context.",
            );
        }
        ui.horizontal(|ui| {
            let side = (ui.available_width() * 0.43).min(380.);
            let rect = ui
                .add(Image::new(self.wire.as_ref().unwrap()).fit_to_exact_size(Vec2::splat(side)))
                .rect;
            let painter = ui.painter_at(rect);
            let k = (room.scale() * side as f64 / 1024.) as f32;
            for (i, p) in d.items.iter().enumerate().filter(|(_, p)| p.include) {
                let pos = rect.center() + vec2(p.at[0] as f32, p.at[1] as f32) * k;
                let rot = egui::emath::Rot2::from_angle(-(p.turn as f32).to_radians());
                let points = [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)]
                    .into_iter()
                    .map(|(x, y)| {
                        pos + rot * vec2(x * p.size[0] as f32, y * p.size[2] as f32) * k * 0.5
                    })
                    .collect();
                let [a, b, c] = p.rgb;
                painter.add(Shape::convex_polygon(
                    points,
                    Color32::from_rgba_unmultiplied(a, b, c, 196),
                    Stroke::new(1., INK),
                ));
                painter.circle_filled(pos, 9., INK);
                painter.text(
                    pos,
                    Align2::CENTER_CENTER,
                    (i + 1).to_string(),
                    FontId::proportional(12.),
                    PAPER,
                );
            }
            let image = if self.perspective {
                self.preview.as_ref().map(|(_, t)| t)
            } else {
                self.photo.as_ref()
            };
            if let Some(img) = image {
                picture(ui, img, ui.available_width(), side);
            }
        });
        if let Some(h) = &self.house {
            if ui.button("Add room details from schedule").clicked() {
                d.decorate(&room, &h.doc, r.palette.colors);
            }
            if ui.button("Reconstruct detailed furniture").on_hover_text("Upgrade meshes and replace matching sofas and coffee tables in the export copy. Uncheck a replacement to keep its original.").clicked(){
                d.reconstruct(&room,&h.doc);
            }
            if !d.replacements.is_empty() {
                ui.label("Checked replacements will remove the matched originals in the exported copy. Uncheck a row to keep the original.");
            }
            ui.small("Wall colour uses removable paint panels. Check openings, cushions and tabletop heights before export.");
        }
        tag(ui, "INCLUDED FURNITURE    /    METRES");
        ui.small("X right and Z down from room centre. Turn counterclockwise from right. Expand an item to adjust.");
        for (i, p) in d.items.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                ui.checkbox(&mut p.include, format!("{:02}", i + 1));
                if d.replacements.contains_key(&i) {
                    ui.label("Replace");
                }
                ui.color_edit_button_srgb(&mut p.rgb);
                ComboBox::from_id_salt(("kind", i))
                    .selected_text(if p.kind().is_none() {
                        "Unmapped"
                    } else {
                        &p.model
                    })
                    .show_ui(ui, |ui| {
                        for k in Furniture::ALL {
                            if ui
                                .selectable_value(&mut p.model, k.label().into(), k.label())
                                .changed()
                            {
                                p.size = k.size();
                            }
                        }
                    });
                CollapsingHeader::new(&p.name).id_salt(i).show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        for (v, l) in
                            p.at.iter_mut()
                                .chain([&mut p.lift, &mut p.turn])
                                .zip(["X ", "Z ", "Lift ", "Turn ° "])
                        {
                            ui.add(DragValue::new(v).prefix(l).speed(if l == "Turn ° " {
                                1.
                            } else {
                                0.01
                            }));
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        for (v, l) in p.size.iter_mut().zip(["Depth ", "Height ", "Width "]) {
                            ui.add(DragValue::new(v).prefix(l).speed(0.01).range(0.001..=30.));
                        }
                    });
                });
            });
        }
        if ui.button("+   Add piece").clicked() {
            d.items.push(chief::Piece::new(Furniture::Chair));
        }
        if self.house.is_some()
            && d.materials.is_empty()
            && ui.button("Match existing finishes to palette").clicked()
        {
            d.materials = chief::materials::Request::from_palette(r.palette.colors);
        }
        if let Some(house) = &self.house
            && !d.materials.is_empty()
        {
            tag(ui, "NATIVE MATERIAL CHANGES");
            for request in &mut d.materials {
                ui.horizontal(|ui| {
                    ui.color_edit_button_srgb(&mut request.rgb);
                    let mut keys = request.keywords.join(",");
                    if ui
                        .add(
                            TextEdit::singleline(&mut keys)
                                .hint_text("Material names, comma separated"),
                        )
                        .changed()
                    {
                        request.keywords = keys.split(',').map(str::to_owned).collect();
                    }
                });
                let edits = request.resolve(&house.doc, &room);
                let mut enabled = !request.skip;
                let names = edits
                    .iter()
                    .map(|(_, id)| house.doc.palette()[id].name.as_str())
                    .collect::<std::collections::BTreeSet<_>>()
                    .into_iter()
                    .collect::<Vec<_>>()
                    .join(", ");
                let label = if edits.is_empty() {
                    format!("{:?} · No change", request.surface)
                } else {
                    format!("{:?} · {} slots · {names}", request.surface, edits.len())
                };
                ui.checkbox(&mut enabled, label);
                request.skip = !enabled;
            }
        }
        tag(ui, "FINISH SCHEDULE");
        for f in &mut d.finishes {
            ui.add(TextEdit::singleline(f).desired_width(f32::INFINITY));
        }
        if ui.button("+   Add finish").clicked() {
            d.finishes.push(String::new());
        }
        ui.label("Export adds checked furniture and applies checked matches to existing objects in the room bounds and X18 room layers. Check the placement of paint panels and review unmatched finishes. Schedule text is descriptive.");
        if self.demo {
            ui.label("Sample room only. Open a Chief project to export a furnished copy.");
        }
        ui.horizontal(|ui| {
            if ui.button("Save schedule").clicked() {
                self.choose(Action::Schedule)
            }
            ui.add_enabled_ui(self.house.is_some(), |ui| {
                if primary(ui, "Export new .CAproj") {
                    self.choose(Action::Chief)
                }
            });
        });
        Ok(())
    }
}
pub(crate) fn samples() -> Vec<Palette> {
    [
        (
            "Olive grove",
            "Limewashed walls, blonde oak, textured linen and olive velvet.",
            [
                [235, 231, 213],
                [183, 149, 105],
                [201, 196, 169],
                [117, 91, 60],
                [82, 101, 73],
            ],
        ),
        (
            "Kiln",
            "Warm plaster, terracotta tile, walnut and sculptural ceramics.",
            [
                [245, 223, 199],
                [186, 105, 74],
                [218, 181, 137],
                [90, 58, 40],
                [142, 62, 38],
            ],
        ),
        (
            "Tidal",
            "Pale stone, soft blue cotton and dark stained ash.",
            [
                [233, 234, 228],
                [177, 168, 145],
                [133, 161, 170],
                [62, 69, 68],
                [43, 77, 94],
            ],
        ),
    ]
    .into_iter()
    .map(|(name, style, colors)| Palette {
        name: name.into(),
        style: style.into(),
        colors,
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn duplicate_room_labels_are_numbered_per_floor() {
        let rooms = [
            Room::demo(),
            Room::demo(),
            Room {
                floor: 2,
                ..Room::demo()
            },
        ];
        assert!(room_label(&rooms, 0).contains("Living room (1)"));
        assert!(room_label(&rooms, 1).contains("Living room (2)"));
        assert!(!room_label(&rooms, 2).contains('('));
    }
    #[test]
    fn all_workspace_pages_paint_with_a_design() -> Result<()> {
        let ctx = Context::default();
        style(&ctx);
        let mut app = App {
            demo: true,
            perspective: true,
            ..Default::default()
        };
        app.session.palettes = samples();
        app.session.revisions.push(Revision {
            image: ai::wire(&Room::demo())?,
            palette: samples()[0].clone(),
            room: 0,
            prompt: "Manual".into(),
            design: Some(Design {
                items: vec![chief::Piece::new(Furniture::Armchair)],
                finishes: vec!["Oak".into()],
                ..Default::default()
            }),
        });
        for step in 0..5 {
            let out = ctx.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1160., 760.))),
                    ..Default::default()
                },
                |ctx| {
                    CentralPanel::default().show(ctx, |ui| {
                        match step {
                            0 => app.start(ui),
                            1 => app.palettes(ui),
                            2 => app.plan(ui),
                            3 => app.renders(ui),
                            _ => app.model(ui),
                        }
                        .unwrap();
                    });
                },
            );
            assert!(!out.shapes.is_empty());
        }
        assert!(app.preview.is_some());
        Ok(())
    }
}
