use super::{Launcher, Result, library, releases, space::Space};
use eframe::egui::*;
use std::{collections::HashSet, path::PathBuf, sync::mpsc, thread};

const BUTTON_RADIUS: u8 = 4;
const PANEL_RADIUS: u8 = 7;
const WHITE: Color32 = Color32::from_rgb(241, 246, 255);
const SOFT: Color32 = Color32::from_rgb(165, 181, 216);
const ICE_BLUE: Color32 = Color32::from_rgb(118, 191, 255);
const LAVENDER: Color32 = Color32::from_rgb(177, 174, 255);
const GOLD: Color32 = Color32::from_rgb(255, 202, 105);
const AMBER: Color32 = Color32::from_rgb(255, 155, 74);
const BORDER: Color32 = Color32::from_rgb(46, 60, 94);
const DARK: Color32 = Color32::from_rgb(12, 19, 40);

enum Event {
    Releases(Result<Vec<releases::Release>>),
    Installed(Result<()>),
    Scanned(Vec<library::Game>),
}

pub struct App {
    data: Launcher,
    engine: Option<(String, PathBuf)>,
    space: Space,
    expanded: HashSet<PathBuf>,
    picker: bool,
    checking: bool,
    installing: bool,
    scanning: bool,
    message: String,
    error: String,
    tx: mpsc::Sender<Event>,
    rx: mpsc::Receiver<Event>,
}

fn text(p: &Painter, pos: Pos2, s: &str, size: f32, color: Color32) {
    let mut job = text::LayoutJob::simple_singleline(s.into(), FontId::proportional(size), color);
    job.wrap = text::TextWrapping::truncate_at_width((p.clip_rect().right() - pos.x).max(0.));
    let galley = p.layout_job(job);
    p.galley(pos - vec2(0., galley.size().y / 2.), galley, color);
}

fn artwork(p: &Painter, texture: &TextureHandle, center: Pos2, size: f32) {
    let dims = texture.size_vec2();
    let area = Rect::from_center_size(center, dims * (size / dims.max_elem()));
    p.image(
        texture.id(),
        area,
        Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
        Color32::WHITE,
    );
}

// Draw inside row bounds so the scroll clip never cuts off the corners.
fn brackets(p: &Painter, response: &Response, bounds: Rect, color: Color32, length: f32) {
    let active = response.hovered() || response.has_focus() || response.is_pointer_button_down_on();
    let t = p
        .ctx()
        .animate_bool_with_time(response.id.with("brackets"), active, 0.12);
    if t <= 0. {
        return;
    }
    let press = if response.is_pointer_button_down_on() {
        1.5
    } else {
        0.
    };
    let frame = bounds.shrink(3. * t + press);
    let stroke = Stroke::new(1.6, color.gamma_multiply(t));
    for (corner, dx, dy) in [
        (frame.left_top(), 1., 1.),
        (frame.right_top(), -1., 1.),
        (frame.left_bottom(), 1., -1.),
        (frame.right_bottom(), -1., -1.),
    ] {
        p.add(Shape::line(
            vec![
                corner + vec2(dx * length, 0.),
                corner,
                corner + vec2(0., dy * length.min(10.)),
            ],
            stroke,
        ));
    }
}

fn expanded_rail(p: &Painter, card: Rect) {
    let x = card.left() + 2.;
    let y = card.top() + 2.;
    let bottom = card.bottom() - 2.;
    let rail = Stroke::new(4., AMBER);
    p.vline(x, y + 5.0..=bottom - 5., rail);
    for (edge, sign) in [(y, 1.), (bottom, -1.)] {
        p.add(Shape::line(
            vec![
                pos2(x, edge + sign * 5.),
                pos2(x + 2., edge + sign * 1.),
                pos2(x + 5., edge),
                pos2(x + 18., edge),
            ],
            rail,
        ));
        p.hline(x + 21.0..=x + 26., edge, Stroke::new(4., GOLD));
    }
}

fn control(ui: &mut Ui, area: Rect, label: &str, primary: bool) -> Response {
    let response = ui
        .interact(area, ui.next_auto_id(), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    ui.skip_ahead_auto_ids(1);
    let p = ui.painter();
    let hover = response.hovered() || response.has_focus();
    let (fill, color, edge) = if primary {
        (if hover { AMBER } else { GOLD }, DARK, GOLD)
    } else {
        (
            Color32::from_rgba_unmultiplied(23, 34, 60, 208),
            if hover { GOLD } else { WHITE },
            Color32::from_rgb(61, 81, 118),
        )
    };
    p.rect(
        area,
        BUTTON_RADIUS,
        fill,
        Stroke::new(1., edge),
        StrokeKind::Inside,
    );
    brackets(p, &response, area.expand(6.), GOLD, 7.);
    p.text(
        area.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(14.),
        color,
    );
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, label));
    response
}

fn logo(p: &Painter, origin: Pos2) {
    let pt = |x, y| origin + vec2(x, y);
    p.add(Shape::convex_polygon(
        vec![pt(2., 43.), pt(25., 1.), pt(25., 22.)],
        WHITE,
        Stroke::NONE,
    ));
    p.add(Shape::convex_polygon(
        vec![pt(25., 1.), pt(25., 22.), pt(39., 33.)],
        WHITE,
        Stroke::NONE,
    ));
    p.add(Shape::convex_polygon(
        vec![pt(18., 31.), pt(25., 26.), pt(40., 44.)],
        ICE_BLUE,
        Stroke::NONE,
    ));
    let orbit = (0..60)
        .map(|i| {
            let t = i as f32 * 0.076 - 1.25;
            pt(24. + 24. * t.cos(), 23. - 11. * t.cos() + 5. * t.sin())
        })
        .collect();
    p.add(Shape::line(orbit, Stroke::new(1.7, LAVENDER)));
    let mark = p.text(
        pt(60., 23.),
        Align2::LEFT_CENTER,
        "STA",
        FontId::proportional(31.),
        WHITE,
    );
    text(p, mark.right_center(), "64", 31., ICE_BLUE);
}

impl App {
    pub fn new(ctx: &Context, data: Launcher) -> Self {
        ctx.set_visuals(Visuals::dark());
        let (tx, rx) = mpsc::channel();
        let mut app = Self {
            engine: data.engine(),
            data,
            space: Space::new(ctx),
            expanded: HashSet::new(),
            picker: false,
            checking: false,
            installing: false,
            scanning: false,
            message: String::new(),
            error: String::new(),
            tx,
            rx,
        };
        app.refresh(ctx);
        app.check(ctx);
        app
    }
    fn run(&self, ctx: &Context, work: impl FnOnce() -> Event + Send + 'static) {
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        thread::spawn(move || {
            let _ = tx.send(work());
            ctx.request_repaint();
        });
    }
    fn check(&mut self, ctx: &Context) {
        self.checking = true;
        self.error.clear();
        self.run(ctx, || Event::Releases(releases::fetch()));
    }
    fn refresh(&mut self, ctx: &Context) {
        if self.scanning {
            return;
        }
        self.scanning = true;
        let folders = self.data.folders.clone();
        let textures = ctx.clone();
        self.run(ctx, move || {
            let mut games = library::scan(&folders);
            for game in &mut games {
                crate::icons::load(&textures, game);
            }
            Event::Scanned(games)
        });
    }
    fn receive(&mut self) {
        while let Ok(event) = self.rx.try_recv() {
            match event {
                Event::Scanned(games) => {
                    if self.data.games.is_empty()
                        && let Some(game) = games.first()
                    {
                        self.expanded.insert(game.path.clone());
                    }
                    self.data.games = games;
                    self.engine = self.data.engine();
                    self.scanning = false;
                }
                Event::Releases(result) => {
                    self.checking = false;
                    match result {
                        Ok(list) => self.data.releases = list,
                        Err(e) => self.error = format!("Could not load GitHub releases. {e}"),
                    }
                }
                Event::Installed(result) => {
                    self.installing = false;
                    match result {
                        Ok(()) => {
                            self.engine = self.data.engine();
                            self.picker = false;
                            self.message = "STA64 is ready to play.".into();
                        }
                        Err(e) => self.error = format!("Install failed. {e}"),
                    }
                }
            }
        }
    }

    fn header(&mut self, ui: &mut Ui, current: Option<&str>) {
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 161.), Sense::hover());
        logo(ui.painter(), r.min + vec2(0., 6.));
        let button = |right: f32, y: f32, w: f32| {
            Rect::from_min_size(pos2(r.right() - right - w, r.top() + y), vec2(w, 34.))
        };
        let update = match current {
            None => !self.data.releases.is_empty(),
            Some(v) => self
                .data
                .releases
                .first()
                .is_some_and(|r| releases::newer(&r.version, v)),
        };
        let version = current.map_or("STA64 versions".to_string(), |v| format!("STA64  v{v}"));
        let width = ui
            .painter()
            .layout_no_wrap(version.clone(), FontId::proportional(14.), WHITE)
            .size()
            .x
            + 32.;
        if control(
            ui,
            button(if update { 97. } else { 0. }, 12., width),
            &version,
            false,
        )
        .on_hover_text("Choose a GitHub release")
        .clicked()
        {
            self.picker = true;
        }
        if update
            && control(
                ui,
                button(0., 12., 89.),
                if current.is_some() {
                    "Update"
                } else {
                    "Install"
                },
                true,
            )
            .clicked()
        {
            self.picker = true;
        }
        text(
            ui.painter(),
            r.min + vec2(0., 123.),
            "Game library",
            28.,
            WHITE,
        );
        if control(ui, button(126., 106., 40.), "⟳", false)
            .on_hover_text("Rescan folders")
            .clicked()
        {
            self.message.clear();
            self.refresh(ui.ctx());
        }
        if control(ui, button(0., 106., 118.), "+  Add folder", false).clicked()
            && let Some(path) = rfd::FileDialog::new()
                .set_title("Select a game or library folder")
                .pick_folder()
        {
            match library::add(&path, &mut self.data.folders, &self.data.root) {
                Ok(()) => {
                    self.message.clear();
                    self.refresh(ui.ctx());
                }
                Err(e) => self.message = e.to_string(),
            }
        }
    }

    fn library(&mut self, ui: &mut Ui, engine: Option<&std::path::Path>) {
        if self.data.games.is_empty() {
            ui.label(if self.scanning {
                "Scanning folders…"
            } else {
                "No games found. Add a folder to get started."
            });
        }
        for (index, game) in self.data.games.iter().enumerate() {
            let count = game.mods.len();
            let open = count > 0 && self.expanded.contains(&game.path);
            let row_height = 68.;
            let height = row_height + if open { count as f32 * 46. } else { 0. };
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
            if !ui.is_rect_visible(r) {
                continue;
            }
            let p = ui.painter().clone();
            let center = r.min + vec2(44., row_height / 2.);
            let right = r.right() - 18.;
            let card = Rect::from_min_size(r.min, vec2(r.width(), row_height));
            let hit = Rect::from_min_max(r.min, pos2(right - 104., card.bottom()));
            let response = ui.interact(
                hit,
                ui.id().with(&game.path),
                if count > 0 {
                    Sense::click()
                } else {
                    Sense::hover()
                },
            );
            let edge = if open {
                Color32::from_rgb(74, 97, 150)
            } else {
                BORDER
            };
            self.space.frosted_backdrop(&p, r, PANEL_RADIUS);
            if open {
                p.rect_filled(
                    Rect::from_min_max(card.left_bottom(), r.max),
                    CornerRadius {
                        nw: 0,
                        ne: 0,
                        sw: PANEL_RADIUS,
                        se: PANEL_RADIUS,
                    },
                    Color32::from_rgba_unmultiplied(14, 21, 44, 158),
                );
            }
            let bottom = if open { 0 } else { PANEL_RADIUS };
            p.rect_filled(
                card,
                CornerRadius {
                    nw: PANEL_RADIUS,
                    ne: PANEL_RADIUS,
                    sw: bottom,
                    se: bottom,
                },
                Color32::from_rgba_unmultiplied(22, 36, 68, 157),
            );
            p.rect_stroke(r, PANEL_RADIUS, Stroke::new(1., edge), StrokeKind::Inside);
            if open {
                expanded_rail(&p, card);
            }
            brackets(&p, &response, card.shrink(4.), ICE_BLUE, 16.);
            if let Some(texture) = &game.icon {
                artwork(&p, texture, center, 48.);
            } else {
                self.space.planet(&p, center, index, 66.);
            }
            let start = center + vec2(45., 0.);
            let end = right - if count > 0 { 216. } else { 115. };
            let label = p.with_clip_rect(Rect::from_min_max(r.min, pos2(end, card.bottom())));
            text(&label, start, &game.name, 18., WHITE);
            if count > 0 {
                let anchor = pos2(right - 190., center.y);
                let caption = format!("{count} mod{}", if count == 1 { "" } else { "s" });
                text(&p, anchor, &caption, 14., if open { GOLD } else { SOFT });
                let chevron = anchor + vec2(64., 0.);
                let dy = if open { 2.5 } else { -2.5 };
                p.add(Shape::line(
                    vec![
                        chevron + vec2(-5., dy),
                        chevron - vec2(0., dy),
                        chevron + vec2(5., dy),
                    ],
                    Stroke::new(1.6, if open { GOLD } else { SOFT }),
                ));
                if response.clicked() {
                    if open {
                        self.expanded.remove(&game.path);
                    } else {
                        self.expanded.insert(game.path.clone());
                    }
                }
                response
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_text(game.path.display().to_string());
            } else {
                response.on_hover_text(game.path.display().to_string());
            }
            let play = |y, h| Rect::from_center_size(pos2(right - 45., y), vec2(90., h));
            let mut launch = control(ui, play(center.y, 35.), "▶   Play", index == 0)
                .clicked()
                .then_some(None);
            if open {
                let mut top = card.bottom();
                let line = Stroke::new(1., BORDER);
                for (i, m) in game.mods.iter().enumerate() {
                    let mid = top + 23.;
                    p.hline(
                        if i == 0 { r.left() + 1. } else { start.x }..=if i == 0 {
                            r.right() - 1.
                        } else {
                            right
                        },
                        top,
                        line,
                    );
                    let joint = pos2(center.x, mid);
                    p.line_segment([pos2(center.x, top), joint], line);
                    p.line_segment([joint, joint + vec2(23., 0.)], line);
                    if i + 1 < count {
                        p.line_segment([joint, joint + vec2(0., 23.)], line);
                    }
                    let origin = pos2(start.x, mid);
                    let icon = origin - vec2(2., 0.);
                    if let Some(texture) = &m.icon {
                        artwork(&p, texture, icon, 24.);
                    } else {
                        let mut points = vec![];
                        for k in 0..=6 {
                            let pt = icon
                                + Vec2::angled(std::f32::consts::TAU * (k as f32 / 6. + 0.25)) * 8.;
                            points.push(pt);
                            if k % 2 == 0 {
                                p.line_segment([icon, pt], Stroke::new(1.3, SOFT));
                            }
                        }
                        p.add(Shape::line(points, Stroke::new(1.3, SOFT)));
                    }
                    let label =
                        p.with_clip_rect(Rect::from_min_max(r.min, pos2(right - 108., r.bottom())));
                    let name_pos = origin + vec2(18., 0.);
                    text(&label, name_pos, &m.name, 15., WHITE);
                    if let Some(v) = &m.version {
                        let width = label
                            .layout_no_wrap(m.name.clone(), FontId::proportional(15.), WHITE)
                            .size()
                            .x;
                        let version_pos = name_pos + vec2(width + 12., 0.);
                        if version_pos.x + 60. < label.clip_rect().right() {
                            text(&label, version_pos, v, 12., SOFT);
                        }
                    }
                    let row = Rect::from_min_max(pos2(start.x, top), pos2(right - 100., top + 46.));
                    let mod_response =
                        ui.interact(row, ui.id().with((&game.path, i)), Sense::hover());
                    let frame = Rect::from_min_max(
                        pos2(start.x - 26., top + 2.),
                        pos2(r.right() - 4., top + 44.),
                    );
                    brackets(&p, &mod_response, frame, LAVENDER, 10.);
                    mod_response.on_hover_text(format!(
                        "{}  {}\n{}",
                        m.name,
                        m.version.as_deref().unwrap_or_default(),
                        m.folder
                    ));
                    if control(ui, play(mid, 29.), "▶   Play", false).clicked() {
                        launch = Some(Some(i));
                    }
                    top += 46.;
                }
            }
            if let Some(selected) = launch {
                if let Some(path) = engine {
                    match library::command(path, game, selected)
                        .and_then(|mut cmd| Ok(cmd.spawn()?))
                    {
                        Ok(mut child) => {
                            thread::spawn(move || {
                                let _ = child.wait();
                            });
                            self.message.clear();
                        }
                        Err(e) => self.message = format!("Could not start STA64. {e}"),
                    }
                } else {
                    self.picker = true
                }
            }
        }
        let mods: usize = self.data.games.iter().map(|g| g.mods.len()).sum();
        ui.label(
            RichText::new(format!("{} games   ·   {mods} mods", self.data.games.len())).color(SOFT),
        );
    }
    fn versions(&mut self, ctx: &Context, current: Option<&str>) {
        let frame = Frame::new()
            .fill(DARK)
            .stroke(Stroke::new(1., BORDER))
            .corner_radius(PANEL_RADIUS)
            .inner_margin(24);
        let modal = Modal::new(Id::new("versions"))
            .frame(frame)
            .show(ctx, |ui| {
                ui.set_width(410.);
                ui.spacing_mut().item_spacing.y = 12.;
                ui.horizontal(|ui| {
                    ui.heading(RichText::new("STA64 versions").size(23.).color(WHITE));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add_sized(
                                [64., 28.],
                                Button::new(RichText::new("Close").color(WHITE))
                                    .fill(BORDER)
                                    .corner_radius(BUTTON_RADIUS),
                            )
                            .clicked()
                        {
                            self.picker = false;
                        }
                    });
                });
                ui.label(
                    RichText::new(format!("GitHub releases   ·   {}", releases::platform()))
                        .color(SOFT),
                );
                if self.checking {
                    ui.spinner();
                } else if self.data.releases.is_empty() {
                    if self.error.is_empty() {
                        ui.label("No compatible releases found.");
                    }
                    if ui.button("Retry").clicked() {
                        self.check(ctx);
                    }
                }
                ScrollArea::vertical().max_height(240.).show(ui, |ui| {
                    for (i, release) in self.data.releases.iter().enumerate() {
                        let (r, _) =
                            ui.allocate_exact_size(vec2(ui.available_width(), 48.), Sense::hover());
                        let pos = r.left_center();
                        text(
                            ui.painter(),
                            pos - vec2(0., 11.),
                            &format!(
                                "v{}{}",
                                release.version,
                                if i == 0 { "   ·   Latest" } else { "" }
                            ),
                            16.,
                            WHITE,
                        );
                        text(
                            ui.painter(),
                            pos + vec2(0., 11.),
                            &format!("{}   ·   {:.1} MB", release.date, release.size as f32 / 1e6),
                            13.,
                            SOFT,
                        );
                        let area = Rect::from_center_size(
                            r.right_center() - vec2(47., 0.),
                            vec2(94., 33.),
                        );
                        if current == Some(&release.version) {
                            text(
                                ui.painter(),
                                area.left_center() + vec2(20., 0.),
                                "Current",
                                14.,
                                ICE_BLUE,
                            );
                        } else if !self.installing {
                            let cached =
                                releases::managed(&self.data.root, &release.version).is_some();
                            let label = if cached {
                                "Use"
                            } else if i == 0
                                && current.is_some_and(|v| releases::newer(&release.version, v))
                            {
                                "Update"
                            } else {
                                "Install"
                            };
                            if control(ui, area, label, i == 0).clicked() {
                                self.installing = true;
                                self.error.clear();
                                let root = self.data.root.clone();
                                let release = release.clone();
                                self.run(ctx, move || {
                                    Event::Installed(releases::install(&release, &root))
                                });
                            }
                        }
                    }
                });
                if self.installing {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Downloading and verifying STA64…");
                    });
                }
                if !self.error.is_empty() {
                    ui.colored_label(Color32::LIGHT_RED, &self.error);
                }
            });
        if modal.should_close() {
            self.picker = false
        }
    }
}
impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.receive();
        let engine = self.engine.clone();
        let version = engine.as_ref().map(|(v, _)| v.as_str());
        let bounds = ui.max_rect();
        self.space.paint(ui.painter(), bounds);
        let inset = ((bounds.width() - 920.) * 0.5).max(28.) as i8;
        CentralPanel::default()
            .frame(Frame::NONE.inner_margin(Margin::symmetric(inset, 20)))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 9.;
                self.header(ui, version);
                if !self.message.is_empty() {
                    ui.colored_label(ICE_BLUE, &self.message);
                }
                ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        self.library(ui, engine.as_ref().map(|(_, path)| path.as_path()));
                    });
            });
        if self.picker {
            self.versions(ui.ctx(), version);
        }
    }
}
