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
const HOVER_CREAM: Color32 = Color32::from_rgb(207, 194, 169);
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
    rail: LibraryRail,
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

#[derive(Default)]
struct LibraryRail {
    selected: Option<Id>,
    outer: Segment,
    inner: Segment,
}

#[derive(Default)]
struct Segment {
    target: Option<Id>,
    // Top and bottom in list coordinates, independent of scrolling.
    from: Vec2,
    current: Vec2,
    started: f64,
}

impl Segment {
    fn follow(&mut self, id: Id, edges: Vec2, time: f64) -> bool {
        const TRAVEL: f64 = 0.16;
        if self.target != Some(id) {
            self.started = if self.target.is_none() {
                time - TRAVEL
            } else {
                time
            };
            self.from = self.current;
            self.target = Some(id);
        }
        let t = ((time - self.started) / TRAVEL).clamp(0., 1.) as f32;
        // Interpolate only when switching targets. The target edges already
        // follow the expanding panel, so a second easing would lag behind it.
        self.current = self.from + (edges - self.from) * (t * t * (3. - 2. * t));
        t < 1. && self.current != edges
    }
}

// The game and its children share a panel, but each has its own launch target.
#[derive(Clone, Copy)]
struct Entry {
    game: usize,
    variant: Option<usize>,
    panel_id: Id,
    id: Id,
    panel: Rect,
    row: Rect,
}

impl LibraryRail {
    fn hit_area(&self, row: Rect, panel: Id, id: Id) -> Rect {
        // Reserve the button column only where PLAY can appear.
        if self.selected.is_some() && self.selected != Some(id) && self.selected != Some(panel) {
            row
        } else {
            row.with_max_x(row.right() - 122.)
        }
    }

    fn active(&mut self, entries: &[Entry], hovered: Option<Id>) -> Option<Entry> {
        let find = |id| entries.iter().find(|e| e.id == id);
        let hover = hovered.and_then(find);
        let pinned = self.selected.and_then(find);
        self.selected = pinned.map(|e| e.id);
        // A game pin allows previewing its children. Clicking a mod locks
        // the launch target itself, even when hovering a sibling.
        if let Some(entry) = pinned
            && entry.variant.is_some()
        {
            return Some(*entry);
        }
        let game = pinned
            .or(hover)
            .or_else(|| self.outer.target.and_then(find))
            .or(entries.first())?;
        let same_game = |e: &&Entry| e.panel_id == game.panel_id;
        Some(
            *hover
                .filter(same_game)
                .or_else(|| self.inner.target.and_then(find).filter(same_game))
                .unwrap_or(game),
        )
    }

    fn paint(
        &mut self,
        ui: &Ui,
        entry: Entry,
        preview: Option<Entry>,
        origin: f32,
        light: layers::ShapeIdx,
    ) {
        let time = ui.input(|i| i.time);
        let edges = |r: Rect| vec2(r.top() - origin, r.bottom() - origin);
        let moving = self.outer.follow(entry.panel_id, edges(entry.panel), time);
        if self.inner.follow(entry.id, edges(entry.row), time) || moving {
            ui.ctx().request_repaint();
        }
        let p = ui.painter();
        let bar = |v: Vec2| {
            Rect::from_min_max(
                pos2(entry.panel.left(), origin + v.x),
                pos2(entry.panel.left() + TRACK_WIDTH, origin + v.y),
            )
        };
        let outer = bar(self.outer.current);
        // Keep the brighter segment inside the moving parent on rapid reversals.
        let height = (self.inner.current.y - self.inner.current.x).min(outer.height());
        let y = (origin + self.inner.current.x)
            .min(outer.bottom() - height)
            .max(outer.top());
        let inner = Rect::from_min_size(pos2(outer.left(), y), vec2(TRACK_WIDTH, height));
        let beam =
            |r: Rect| Rect::from_min_max(r.right_top(), pos2(entry.panel.right(), r.bottom()));
        let mut glow = rail_light(beam(outer), AMBER);
        glow.append(rail_light(beam(inner), GOLD));

        p.rect_filled(outer, 2, AMBER);
        p.rect_filled(inner, 2, GOLD);
        p.rect_filled(
            inner.shrink2(vec2(2., 3.)),
            2,
            Color32::from_rgb(255, 239, 177),
        );
        if let Some(preview) = preview {
            let row = preview.row;
            let tick = Rect::from_min_max(
                pos2(outer.right() - 3., row.top() + 3.),
                pos2(outer.right(), row.bottom() - 3.),
            );
            p.rect_filled(tick, 1, HOVER_CREAM);
            glow.append(rail_light(beam(tick), HOVER_CREAM.gamma_multiply(0.62)));
        }
        p.set(light, glow);
    }
}

fn play_button(ui: &mut Ui, entry: Entry) -> bool {
    let area = Rect::from_center_size(entry.row.right_center() - vec2(63., 0.), vec2(90., 32.));
    if !ui.is_rect_visible(area) {
        return false;
    }
    let response = ui
        .interact(area, entry.id.with("play"), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    let p = ui.painter();
    let hover = response.hovered() || response.has_focus();
    if hover {
        let shadow = epaint::Shadow {
            offset: [0, 0],
            blur: 26,
            spread: 2,
            color: Color32::from_rgba_unmultiplied(255, 158, 53, 175),
        };
        p.add(shadow.as_shape(area, BUTTON_RADIUS));
    }
    p.rect_filled(
        area,
        BUTTON_RADIUS,
        if hover {
            Color32::from_rgb(255, 229, 153)
        } else {
            GOLD
        },
    );
    rail_label(p, area, Align2::CENTER_CENTER, "▶   PLAY", 15.);
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, "Play"));
    response.clicked()
}

// A warm pool of light falls off quickly near the rail and feathers at
// both ends. Use the animated bar bounds so the light travels with it.
fn rail_light(area: Rect, tint: Color32) -> Mesh {
    let mut mesh = Mesh::default();
    let stops = [
        (0., 108),
        (0.025, 68),
        (0.10, 39),
        (0.32, 21),
        (0.75, 8),
        (1., 0),
    ];
    let stride = stops.len() as u32;
    for (row, (y, strength)) in [
        (area.top() - 4., 0.),
        (area.top() + 3., 0.65),
        (area.top() + 15., 1.),
        (area.bottom() - 15., 1.),
        (area.bottom() - 3., 0.65),
        (area.bottom() + 4., 0.),
    ]
    .into_iter()
    .enumerate()
    {
        for (col, (x, alpha)) in stops.into_iter().enumerate() {
            let color = Color32::from_rgba_unmultiplied(
                tint.r(),
                tint.g(),
                tint.b(),
                (alpha as f32 * strength) as u8,
            );
            mesh.colored_vertex(pos2(area.left() + x * area.width(), y), color);
            if row > 0 && col > 0 {
                let i = row as u32 * stride + col as u32;
                mesh.add_triangle(i - stride - 1, i - stride, i);
                mesh.add_triangle(i - stride - 1, i, i - 1);
            }
        }
    }
    mesh
}

const GAME_HEIGHT: f32 = 68.;
const MOD_HEIGHT: f32 = 46.;
const TITLE_HEIGHT: f32 = 42.;
const TOTALS_HEIGHT: f32 = 32.;
const LIST_PADDING: f32 = 10.;

// Size to the opening layout (first game expanded). Live expansion must not
// move the footer. Reserve one row for an empty library or a scan in progress.
fn library_height(window: f32, games: usize, first_mods: usize, gap: f32) -> f32 {
    let rows = games.max(1) as f32 * GAME_HEIGHT
        + games.saturating_sub(1) as f32 * gap
        + first_mods as f32 * MOD_HEIGHT;
    let height = TITLE_HEIGHT + TOTALS_HEIGHT + 2. * LIST_PADDING + rows;
    height.min((window * 0.72).round())
}

const TRACK_WIDTH: f32 = 9.;
const TRACK: Color32 = Color32::from_rgb(151, 110, 125);
const PEACH: Color32 = Color32::from_rgb(246, 173, 112);
const SEGMENT_GAP: f32 = 5.;

// Round the inside of each elbow without covering the starfield in the cutout.
fn elbow(p: &Painter, corner: Pos2, direction: f32, color: Color32) {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(corner, color);
    for i in 0..=10 {
        let angle = std::f32::consts::FRAC_PI_2 * i as f32 / 10.;
        let offset = vec2(1. - angle.cos(), direction * (1. - angle.sin()));
        mesh.colored_vertex(corner + offset * 13., color);
        if i > 0 {
            mesh.add_triangle(0, i, i + 1);
        }
    }
    p.add(mesh);
}

fn rail_label(p: &Painter, area: Rect, align: Align2, label: &str, size: f32) {
    // Give the embedded proportional face extra weight without bundling another font.
    let galley = p.layout_no_wrap(label.into(), FontId::proportional(size), DARK);
    let pos = align.align_size_within_rect(galley.size(), area).min;
    p.galley(pos, galley.clone(), DARK);
    p.galley(pos + vec2(1., 0.), galley, DARK);
}

fn rail_button(
    ui: &mut Ui,
    area: Rect,
    label: &str,
    color: Color32,
    radius: CornerRadius,
) -> Response {
    let response = ui
        .interact(area, ui.id().with(label), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    let fill = if response.is_pointer_button_down_on() {
        AMBER
    } else if response.hovered() || response.has_focus() {
        GOLD
    } else {
        color
    };
    ui.painter().rect_filled(area, radius, fill);
    rail_label(ui.painter(), area, Align2::CENTER_CENTER, label, 15.);
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, label));
    response
}

fn panel_progress(ctx: &Context, id: Id, open: bool) -> f32 {
    let t = ctx.animate_bool_with_time(id.with("expand"), open, 0.24);
    // Symmetric easing keeps the height continuous when direction reverses.
    t * t * (3. - 2. * t)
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
            rail: LibraryRail::default(),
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
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 89.), Sense::hover());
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
    }

    // Only the rows scroll. Both ends of the bracket stay in view.
    fn library_frame(&mut self, ui: &mut Ui, window_height: f32) -> Rect {
        let games = self.data.games.len();
        let height = library_height(
            window_height,
            games,
            self.data.games.first().map_or(0, |game| game.mods.len()),
            ui.spacing().item_spacing.y,
        );
        let available = ui.available_rect_before_wrap();
        let frame = available.with_max_y(available.bottom().min(available.top() + height));
        let top = Rect::from_min_size(frame.min, vec2(frame.width(), TITLE_HEIGHT));
        let bottom = Rect::from_min_max(frame.left_bottom() - vec2(0., TOTALS_HEIGHT), frame.max);
        let body = Rect::from_min_max(top.left_bottom(), bottom.right_top());
        let p = ui.painter();
        let glass = body.with_min_x(body.left() + TRACK_WIDTH);
        self.space.frosted_backdrop(p, glass);
        p.rect_filled(
            Rect::from_min_size(body.min, vec2(TRACK_WIDTH, body.height())),
            0,
            TRACK,
        );

        let inset = vec2(TRACK_WIDTH, 0.);
        elbow(p, body.left_top() + inset, 1., PEACH);
        elbow(p, body.left_bottom() + inset, -1., TRACK);
        p.rect_filled(
            Rect::from_min_size(body.min, vec2(TRACK_WIDTH, LIST_PADDING)),
            0,
            PEACH,
        );

        let add = Rect::from_min_max(top.right_top() - vec2(152., 0.), top.max);
        let refresh = add
            .translate(vec2(-116. - SEGMENT_GAP, 0.))
            .with_max_x(add.left() - SEGMENT_GAP);
        let title = top.with_max_x(refresh.left() - SEGMENT_GAP);
        p.rect_filled(
            title,
            CornerRadius {
                nw: 32,
                ..Default::default()
            },
            PEACH,
        );
        rail_label(
            p,
            title.shrink2(vec2(27., 0.)),
            Align2::LEFT_CENTER,
            "GAME LIBRARY",
            21.,
        );

        let cap = CornerRadius {
            ne: 20,
            se: 20,
            ..Default::default()
        };
        let mods: usize = self.data.games.iter().map(|g| g.mods.len()).sum();
        let counts = format!(
            "{games} GAME{}  ·  {mods} MOD{}",
            if games == 1 { "" } else { "S" },
            if mods == 1 { "" } else { "S" }
        );
        let count_width = p
            .layout_no_wrap(counts.clone(), FontId::proportional(14.), DARK)
            .size()
            .x
            + 30.;
        let totals = bottom.with_min_x(bottom.right() - count_width.max(add.width()));
        p.rect_filled(
            bottom.with_max_x(totals.left() - SEGMENT_GAP),
            CornerRadius {
                sw: 26,
                ..Default::default()
            },
            TRACK,
        );
        p.rect_filled(totals, cap, PEACH);
        rail_label(p, totals, Align2::CENTER_CENTER, &counts, 14.);

        if rail_button(ui, refresh, "⟳  REFRESH", LAVENDER, CornerRadius::ZERO)
            .on_hover_text("Rescan folders")
            .clicked()
        {
            self.message.clear();
            self.refresh(ui.ctx());
        }
        if rail_button(ui, add, "+  ADD FOLDER", ICE_BLUE, cap).clicked()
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
        body.shrink2(vec2(0., LIST_PADDING))
    }

    fn library(&mut self, ui: &mut Ui, engine: Option<&std::path::Path>) {
        if self.data.games.is_empty() {
            ui.horizontal(|ui| {
                ui.add_space(19.);
                ui.label(if self.scanning {
                    "Scanning folders…"
                } else {
                    "No games found. Add a folder to get started."
                });
            });
        }
        // Resolve hover after layout, but paint its light underneath all rows.
        let light = ui.painter().add(Shape::Noop);
        let mut entries = Vec::with_capacity(self.data.games.len());
        let mut hovered = None;
        let mut focused = None;
        if !self.picker && ui.input(|i| i.key_pressed(Key::Escape)) {
            self.rail.selected = None;
        }
        for (index, game) in self.data.games.iter().enumerate() {
            let count = game.mods.len();
            let open = count > 0 && self.expanded.contains(&game.path);
            let id = ui.id().with(&game.path);
            let progress = panel_progress(ui.ctx(), id, open);
            let height = GAME_HEIGHT + count as f32 * MOD_HEIGHT * progress;
            let (bounds, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
            let header = Entry {
                game: index,
                variant: None,
                panel_id: id,
                id,
                panel: bounds,
                row: bounds.with_max_y(bounds.top() + GAME_HEIGHT),
            };
            entries.push(header);
            if open {
                for (i, m) in game.mods.iter().enumerate() {
                    let top = header.row.bottom() + i as f32 * MOD_HEIGHT;
                    if top + MOD_HEIGHT > bounds.bottom() + 0.01 {
                        break;
                    }
                    entries.push(Entry {
                        variant: Some(i),
                        id: id.with(&m.path),
                        row: bounds.with_min_y(top).with_max_y(top + MOD_HEIGHT),
                        ..header
                    });
                }
            }
            let mut r = bounds;
            r.min.x += 19.;
            if !ui.is_rect_visible(r) {
                continue;
            }
            let p = ui.painter().clone();
            let center = r.min + vec2(44., GAME_HEIGHT / 2.);
            let right = r.right() - 18.;
            let card = Rect::from_min_size(r.min, vec2(r.width(), GAME_HEIGHT));
            let hit = self.rail.hit_area(card, id, id);
            let response = ui.interact(hit, id, Sense::click());
            if response.has_focus() {
                focused = Some(id);
            }
            if ui.rect_contains_pointer(card) {
                hovered = Some(id);
            }
            if response.clicked() {
                self.rail.selected = if open || self.rail.selected == Some(id) {
                    None
                } else {
                    Some(id)
                };
                if open {
                    self.expanded.remove(&game.path);
                } else if count > 0 {
                    self.expanded.insert(game.path.clone());
                }
                ui.ctx().request_repaint();
            }
            let revealing = r.height() > GAME_HEIGHT;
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
                let dy = 5. * progress - 2.5;
                p.add(Shape::line(
                    vec![
                        chevron + vec2(-5., dy),
                        chevron - vec2(0., dy),
                        chevron + vec2(5., dy),
                    ],
                    Stroke::new(1.6, if open { GOLD } else { SOFT }),
                ));
            }
            response
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(game.path.display().to_string());
            if revealing {
                // Both the painter and hit testing must stop at the reveal edge.
                let clip = Rect::from_min_max(card.left_bottom(), r.max - vec2(0., 1.));
                let mut mods = ui.new_child(UiBuilder::new().id(id.with("mods")).max_rect(clip));
                mods.set_clip_rect(ui.clip_rect().intersect(clip));
                let ui = &mut mods;
                let p = ui.painter().clone();
                let mut top = card.bottom();
                let line = Stroke::new(1., Color32::from_rgba_unmultiplied(161, 181, 222, 90));
                for (i, m) in game.mods.iter().enumerate() {
                    if top >= r.bottom() {
                        break;
                    }
                    let mid = top + MOD_HEIGHT / 2.;
                    let joint = pos2(center.x, mid);
                    p.line_segment([pos2(center.x, top), joint], line);
                    p.line_segment([joint, joint + vec2(23., 0.)], line);
                    if i + 1 < count {
                        p.line_segment([joint, joint + vec2(0., MOD_HEIGHT / 2.)], line);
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
                    let row = r.with_min_y(top).with_max_y(top + MOD_HEIGHT);
                    let mod_id = id.with(&m.path);
                    let mod_response = ui
                        .interact(self.rail.hit_area(row, id, mod_id), mod_id, Sense::click())
                        .on_hover_cursor(CursorIcon::PointingHand);
                    if open && mod_response.has_focus() {
                        focused = Some(mod_id);
                    }
                    if open && ui.rect_contains_pointer(row) {
                        hovered = Some(mod_id);
                    }
                    if open && mod_response.clicked() {
                        self.rail.selected = Some(mod_id);
                    }
                    mod_response.on_hover_text(format!(
                        "{}  {}\n{}",
                        m.name,
                        m.version.as_deref().unwrap_or_default(),
                        m.folder
                    ));
                    top += MOD_HEIGHT;
                }
            }
        }
        let hovered = hovered.or(focused);
        if let Some(entry) = self.rail.active(&entries, hovered) {
            let preview = hovered
                .filter(|id| *id != entry.id)
                .and_then(|id| entries.iter().find(|e| e.id == id))
                .copied();
            self.rail
                .paint(ui, entry, preview, entries[0].panel.top(), light);
            if play_button(ui, entry) {
                let game = &self.data.games[entry.game];
                let selected = entry.variant;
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
                let body = self.library_frame(ui, bounds.height());
                let mut list = ui.new_child(UiBuilder::new().max_rect(body));
                list.set_clip_rect(ui.clip_rect().intersect(body));
                // Keep the open glass edge soft until the pointer reaches the scrollbar.
                list.spacing_mut().scroll.active_handle_opacity = 0.22;
                list.spacing_mut().scroll.active_background_opacity = 0.;
                ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(&mut list, |ui| {
                        self.library(ui, engine.as_ref().map(|(_, path)| path.as_path()));
                    });
            });
        if self.picker {
            self.versions(ui.ctx(), version);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mod_click_locks_play_until_reselection_or_collapse() {
        let mut rail = LibraryRail::default();
        let id = Id::new("base");
        let panel = Rect::from_min_size(Pos2::ZERO, vec2(600., GAME_HEIGHT + MOD_HEIGHT));
        let base = Entry {
            game: 0,
            variant: None,
            panel_id: id,
            id,
            panel,
            row: panel.with_max_y(GAME_HEIGHT),
        };
        let child = Entry {
            variant: Some(0),
            id: id.with("mod"),
            row: panel.with_min_y(GAME_HEIGHT),
            ..base
        };
        let other_id = Id::new("standalone");
        let other = Entry {
            game: 1,
            id: other_id,
            panel_id: other_id,
            panel: base.row,
            ..base
        };
        let sibling = Entry {
            id: id.with("another"),
            variant: Some(1),
            ..child
        };
        let rows = [base, child, sibling, other];
        rail.selected = Some(id);
        let active = rail.active(&rows, Some(child.id)).unwrap();
        assert_eq!(active.variant, Some(0));
        rail.inner.target = Some(active.id);
        assert_eq!(rail.active(&rows, Some(other.id)).unwrap().id, child.id);
        assert_eq!(rail.active(&rows, Some(base.id)).unwrap().id, base.id);
        rail.selected = Some(child.id);
        for hover in [Some(sibling.id), Some(base.id), Some(other.id), None] {
            assert_eq!(rail.active(&rows, hover).unwrap().id, child.id);
        }
        rail.selected = Some(sibling.id);
        assert_eq!(rail.active(&rows, Some(child.id)).unwrap().id, sibling.id);
        assert_eq!(rail.active(&[base, other], None).unwrap().variant, None);
        rail.selected = None;
        let standalone = rail.active(&rows, Some(other.id)).unwrap();
        assert_eq!(standalone.game, 1);
        assert_eq!(standalone.row, standalone.panel);
    }

    #[test]
    fn light_fades_away_from_the_rail_and_stays_clear_of_adjacent_games() {
        for height in [GAME_HEIGHT, GAME_HEIGHT + 4. * MOD_HEIGHT] {
            let area = Rect::from_min_size(pos2(32., 120.), vec2(600., height));
            let mesh = rail_light(area, AMBER);
            assert!(mesh.is_valid());
            let alpha_at = |point| {
                mesh.vertices
                    .iter()
                    .find(|v| v.pos == point)
                    .unwrap()
                    .color
                    .a()
            };
            for y in [area.top() + 15., area.bottom() - 15.] {
                assert!(alpha_at(pos2(area.left(), y)) > 0);
                assert_eq!(alpha_at(pos2(area.right(), y)), 0);
            }
            assert!(
                mesh.vertices
                    .iter()
                    .all(|v| v.color.a() == 0 || area.contains(v.pos))
            );
        }
    }

    #[test]
    fn library_fits_short_lists_and_caps_overflow() {
        assert_eq!(library_height(790., 0, 0, 9.), 162.);
        assert_eq!(library_height(790., 1, 0, 9.), 162.);
        assert_eq!(library_height(790., 3, 4, 9.), 500.);
        assert_eq!(library_height(790., 8, 4, 9.), 569.);
        assert_eq!(library_height(460., 3, 4, 9.), 331.);
    }

    #[test]
    fn rail_tracks_both_edges_and_retargets_from_current_position() {
        let mut rail = Segment::default();
        let a = Id::new("one");
        let b = Id::new("two");
        rail.follow(a, vec2(0., 68.), 0.);
        rail.follow(a, vec2(0., 160.), 0.04);
        assert_eq!(rail.current, vec2(0., 160.));
        rail.follow(b, vec2(169., 237.), 1.);
        rail.follow(b, vec2(169., 237.), 1.08);
        let midway = rail.current;
        assert!(midway.x > 0. && midway.x < 169.);
        rail.follow(a, vec2(0., 160.), 1.08);
        assert_eq!(rail.current, midway);
        rail.follow(a, vec2(0., 160.), 1.3);
        assert_eq!(rail.current, vec2(0., 160.));
    }

    #[test]
    fn expanding_panel_can_reverse_without_snapping() {
        let ctx = Context::default();
        let sample = |frame: u32, open| {
            let input = RawInput {
                time: Some(f64::from(frame) / 60.),
                ..Default::default()
            };
            let mut progress = 0.;
            let mut output = ctx.run_ui(input, |ui| {
                progress = panel_progress(ui.ctx(), Id::new("example"), open);
            });
            output.textures_delta.clear();
            progress
        };
        assert_eq!(sample(0, false), 0.);
        for frame in 1..6 {
            sample(frame, true);
        }
        let partial = sample(6, true);
        assert!(partial > 0. && partial < 1.);
        let reversing = sample(7, false);
        assert!(reversing > 0. && reversing < partial);
        for frame in 8..24 {
            sample(frame, false);
        }
        assert_eq!(sample(24, false), 0.);
    }
}
