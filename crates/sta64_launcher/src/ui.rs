use super::{
    Launcher, Result, library, releases,
    space::{Space, side_shade},
};
use eframe::egui::*;
use std::{collections::HashSet, path::PathBuf, sync::mpsc, thread};

const BUTTON_RADIUS: u8 = 4;
const PANEL_RADIUS: u8 = 7;
const IVORY: Color32 = Color32::from_rgb(249, 242, 226);
const SOFT: Color32 = Color32::from_rgb(194, 182, 170);
const CHAMPAGNE: Color32 = Color32::from_rgb(229, 202, 158);
const MAUVE: Color32 = Color32::from_rgb(195, 164, 183);
const GOLD: Color32 = Color32::from_rgb(255, 202, 105);
const HOVER_CREAM: Color32 = Color32::from_rgb(207, 194, 169);
const AMBER: Color32 = Color32::from_rgb(255, 155, 74);
const BORDER: Color32 = Color32::from_rgb(98, 73, 84);
const DARK: Color32 = Color32::from_rgb(32, 24, 29);

enum Event {
    FolderOpened(Result<()>),
    GameExited(std::io::Result<std::process::ExitStatus>),
    Releases(Result<Vec<releases::Release>>),
    Installed(Result<()>),
    Scanned(Vec<library::Game>),
}

enum LibraryAction {
    Open(PathBuf),
    Hide(PathBuf),
}

fn entry_menu(response: &Response, path: &std::path::Path, action: &mut Option<LibraryAction>) {
    response.context_menu(|ui| {
        if ui.button("Open folder").clicked() {
            *action = Some(LibraryAction::Open(path.into()));
            ui.close();
        }
        let logs = library::logs_dir();
        if ui
            .add_enabled(logs.is_dir(), Button::new("Open logs"))
            .on_disabled_hover_text("No STA64 session logs yet")
            .on_hover_text("Open the shared STA64 session logs folder")
            .clicked()
        {
            *action = Some(LibraryAction::Open(logs));
            ui.close();
        }
        ui.separator();
        if ui
            .button("Remove from launcher")
            .on_hover_text("Hide this entry. Its files stay on disk.")
            .clicked()
        {
            *action = Some(LibraryAction::Hide(path.into()));
            ui.close();
        }
    });
}

pub struct App {
    data: Launcher,
    engine: Option<(String, PathBuf)>,
    space: Space,
    expanded: HashSet<PathBuf>,
    rail: LibraryRail,
    picker: bool,
    installed: Vec<semver::Version>,
    checking: bool,
    installing: bool,
    scanning: bool,
    launched: Option<std::time::Instant>,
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
    // The pointer crosses other entries on its way to the footer. Only a
    // click changes the launch target, including when a whole game is selected.
    fn active(&mut self, entries: &[Entry]) -> Option<Entry> {
        let entry = entries
            .iter()
            .find(|e| Some(e.id) == self.selected)
            .or(entries.first());
        self.selected = entry.map(|e| e.id);
        entry.copied()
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
                pos2(entry.panel.left() + TRACK_WIDTH - 4., origin + v.x),
                pos2(entry.panel.left() + TRACK_WIDTH, origin + v.y),
            )
        };
        let outer = bar(self.outer.current);
        // Keep the brighter segment inside the moving parent on rapid reversals.
        let height = (self.inner.current.y - self.inner.current.x).min(outer.height());
        let y = (origin + self.inner.current.x)
            .min(outer.bottom() - height)
            .max(outer.top());
        let inner = Rect::from_min_size(pos2(outer.left(), y), vec2(outer.width(), height));
        let beam =
            |r: Rect| Rect::from_min_max(r.right_top(), pos2(entry.panel.right(), r.bottom()));
        let mut glow = rail_light(beam(outer), AMBER);
        glow.append(rail_light(beam(inner), GOLD));

        // The narrow shadow under the violet lip recesses the lamp into the frame.
        p.rect_filled(
            outer.translate(vec2(-1., 0.)),
            1,
            Color32::from_rgb(63, 39, 43),
        );
        p.rect_filled(outer, 1, AMBER);
        p.rect_filled(inner, 2, GOLD);
        p.rect_filled(
            inner.shrink2(vec2(0., 3.)).with_min_x(inner.right() - 1.5),
            2,
            Color32::from_rgb(255, 239, 177),
        );
        if let Some(preview) = preview {
            let row = preview.row;
            let tick = Rect::from_min_max(
                pos2(outer.right() - 2., row.top() + 3.),
                pos2(outer.right(), row.bottom() - 3.),
            );
            p.rect_filled(tick, 1, HOVER_CREAM);
            glow.append(rail_light(beam(tick), HOVER_CREAM.gamma_multiply(0.62)));
        }
        p.set(light, glow);
    }
}

// A filament heats quickly and cools more slowly. Keep press feedback
// independent so a click can briefly brighten an already warm button.
fn filament(response: &Response, enabled: bool) -> (f32, f32) {
    let warm = enabled && (response.hovered() || response.has_focus());
    let pressed = enabled && (response.is_pointer_button_down_on() || response.clicked());
    let animate = |key, on, rise, fall| {
        response
            .ctx
            .animate_bool_with_time(response.id.with(key), on, if on { rise } else { fall })
    };
    (
        animate("heat", warm, 0.10, 0.25),
        animate("pulse", pressed, 0.035, 0.16),
    )
}

fn launch_button(ui: &Ui, area: Rect, enabled: bool, running: bool, label: &str) -> bool {
    let response = ui.interact(
        area,
        ui.id().with("launch"),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let p = ui.painter();
    let (heat, pulse) = filament(&response, enabled);
    let heat = if running { 1. } else { heat };
    let cap = CornerRadius {
        ne: 34,
        se: 34,
        ..Default::default()
    };
    if heat > 0. {
        let shadow = epaint::Shadow {
            offset: [0, 0],
            blur: 28,
            spread: 1,
            color: Color32::from_rgba_unmultiplied(255, 158, 53, (150. * heat) as u8),
        };
        p.add(shadow.as_shape(area, cap));
    }
    let fill = if enabled || running {
        GOLD.lerp_to_gamma(Color32::from_rgb(255, 232, 161), heat)
            .lerp_to_gamma(Color32::from_rgb(255, 248, 213), pulse)
    } else {
        SOFT
    };
    p.rect_filled(area, cap, fill);
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, enabled, label));
    enabled && response.on_hover_cursor(CursorIcon::PointingHand).clicked()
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

const GAME_HEIGHT: f32 = 64.;
const MOD_HEIGHT: f32 = 41.;
const TITLE_HEIGHT: f32 = 42.;
const FOOTER_HEIGHT: f32 = 68.;
const LIST_PADDING: f32 = 10.;

// Size to the opening layout (first game expanded). Live expansion must not
// move the footer. Reserve one row for an empty library or a scan in progress.
fn library_height(window: f32, games: usize, first_mods: usize, gap: f32) -> f32 {
    let rows = games.max(1) as f32 * GAME_HEIGHT
        + games.saturating_sub(1) as f32 * gap
        + first_mods as f32 * MOD_HEIGHT;
    let height = TITLE_HEIGHT + FOOTER_HEIGHT + 2. * LIST_PADDING + rows;
    height.min((window * 0.72).round())
}

const TRACK_WIDTH: f32 = 9.;
const VIOLET: Color32 = Color32::from_rgb(109, 74, 88);
const PEACH: Color32 = Color32::from_rgb(246, 173, 112);
const SEGMENT_GAP: f32 = 5.;

// Carry the vignette through the inside curves, then ease into the rail.
// Horizontal strips keep the shade continuous across the entire joint.
fn rail_backdrop(body: Rect, pixel: f32) -> Mesh {
    let mut mesh = Mesh::default();
    let radius = 13.;
    let blend = (body.height() * 0.5).min(36.);
    for (edge, direction, bar) in [(body.top(), 1., PEACH), (body.bottom(), -1., VIOLET)] {
        let start = mesh.vertices.len() as u32;
        for i in 0..=24 {
            let (depth, width) = if i <= 16 {
                let angle = std::f32::consts::FRAC_PI_2 * i as f32 / 16.;
                (
                    radius * (1. - angle.cos()),
                    TRACK_WIDTH + radius * (1. - angle.sin()),
                )
            } else {
                (lerp(radius..=blend, (i - 16) as f32 / 8.), TRACK_WIDTH)
            };
            let t = depth / blend;
            let mix = t * t * (3. - 2. * t);
            let y = edge + direction * depth;
            // Center the antialias fringe on the curve and taper it to
            // zero at the straight, pixel-aligned edge.
            let fringe = (pixel * 0.5).min(width - TRACK_WIDTH);
            for x in [0., width - fringe] {
                let shade = side_shade(x / body.width());
                let shaded = bar.lerp_to_gamma(Color32::BLACK, shade / 255.);
                mesh.colored_vertex(pos2(body.left() + x, y), shaded.lerp_to_gamma(VIOLET, mix));
            }
            mesh.colored_vertex(pos2(body.left() + width + fringe, y), Color32::TRANSPARENT);
            if i > 0 {
                for j in [start + 3 * i, start + 3 * i + 1] {
                    mesh.add_triangle(j - 3, j - 2, j);
                    mesh.add_triangle(j - 2, j + 1, j);
                }
            }
        }
    }
    mesh.add_colored_rect(
        Rect::from_min_max(
            body.min + vec2(0., blend),
            body.left_bottom() + vec2(TRACK_WIDTH, -blend),
        ),
        VIOLET,
    );
    mesh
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
    let (heat, pulse) = filament(&response, true);
    let fill = color
        .lerp_to_gamma(GOLD, heat)
        .lerp_to_gamma(Color32::from_rgb(255, 242, 189), pulse);
    ui.painter().rect_filled(area, radius, fill);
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
        (
            if hover {
                GOLD
            } else {
                Color32::from_rgb(219, 170, 127)
            },
            DARK,
            PEACH,
        )
    } else {
        (
            Color32::from_rgba_unmultiplied(48, 34, 45, 237),
            if hover {
                GOLD
            } else {
                Color32::from_rgb(244, 227, 203)
            },
            Color32::from_rgb(132, 99, 112),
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
        IVORY,
        Stroke::NONE,
    ));
    p.add(Shape::convex_polygon(
        vec![pt(25., 1.), pt(25., 22.), pt(39., 33.)],
        IVORY,
        Stroke::NONE,
    ));
    p.add(Shape::convex_polygon(
        vec![pt(18., 31.), pt(25., 26.), pt(40., 44.)],
        CHAMPAGNE,
        Stroke::NONE,
    ));
    let orbit = (0..60)
        .map(|i| {
            let t = i as f32 * 0.076 - 1.25;
            pt(24. + 24. * t.cos(), 23. - 11. * t.cos() + 5. * t.sin())
        })
        .collect();
    p.add(Shape::line(
        orbit,
        Stroke::new(1.7, Color32::from_rgb(178, 153, 175)),
    ));
    let mark = p.text(
        pt(60., 23.),
        Align2::LEFT_CENTER,
        "STA",
        FontId::proportional(31.),
        IVORY,
    );
    text(p, mark.right_center(), "64", 31., CHAMPAGNE);
}

impl App {
    pub fn new(ctx: &Context, data: Launcher) -> Self {
        let mut visuals = Visuals::dark();
        visuals.override_text_color = Some(IVORY);
        visuals.window_fill = DARK;
        visuals.panel_fill = DARK;
        visuals.extreme_bg_color = Color32::from_rgb(23, 18, 20);
        visuals.selection.bg_fill = VIOLET;
        visuals.selection.stroke.color = GOLD;
        visuals.hyperlink_color = CHAMPAGNE;
        visuals.widgets.inactive.weak_bg_fill = BORDER;
        visuals.widgets.hovered.weak_bg_fill = VIOLET;
        visuals.widgets.active.weak_bg_fill = VIOLET;
        visuals.widgets.hovered.bg_stroke.color = CHAMPAGNE;
        visuals.widgets.active.bg_stroke.color = GOLD;
        ctx.set_visuals(visuals);
        let (tx, rx) = mpsc::channel();
        let mut app = Self {
            engine: data.engine(),
            data,
            space: Space::new(ctx),
            expanded: HashSet::new(),
            rail: LibraryRail::default(),
            picker: false,
            installed: Vec::new(),
            checking: false,
            installing: false,
            launched: None,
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
    fn start_install(&mut self, ctx: &Context, release: releases::Release) {
        self.installing = true;
        self.error.clear();
        self.message.clear();
        let root = self.data.root.clone();
        self.run(ctx, move || {
            Event::Installed(releases::install(&release, &root))
        });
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
                Event::FolderOpened(result) => {
                    if let Err(e) = result {
                        self.message = e.to_string();
                    }
                }
                Event::Scanned(games) => {
                    let was_empty = self.data.games.is_empty();
                    self.data.games = games;
                    self.data.filter_library();
                    if was_empty && let Some(game) = self.data.games.first() {
                        self.expanded.insert(game.path.clone());
                    }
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
                Event::GameExited(status) => {
                    self.launched = None;
                    if let Err(e) = status {
                        self.message = format!("Could not monitor STA64. {e}");
                    }
                }
                Event::Installed(result) => {
                    self.installing = false;
                    match result {
                        Ok(()) => {
                            self.engine = self.data.engine();
                            self.picker = false;
                        }
                        Err(e) => {
                            self.error = format!("Install failed. {e}");
                            self.message.clone_from(&self.error);
                        }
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
        let version = current.map_or_else(|| "Versions".to_owned(), |v| format!("v{v}"));
        let font = FontId::proportional(13.);
        let width = ui
            .painter()
            .layout_no_wrap(version.clone(), font.clone(), SOFT)
            .size()
            .x
            + 8.;
        let area = button(
            if self.installing {
                116.
            } else if update {
                98.
            } else {
                0.
            },
            12.,
            width,
        );
        let link = ui
            .interact(area, ui.id().with("version-link"), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text("Choose a STA64 release");
        link.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, &version));
        ui.painter().text(
            area.right_center(),
            Align2::RIGHT_CENTER,
            version,
            font,
            if link.hovered() || link.has_focus() {
                GOLD
            } else {
                HOVER_CREAM
            },
        );
        if link.clicked() {
            self.open_picker();
        }
        if self.installing {
            ui.painter().text(
                button(0., 12., 108.).right_center(),
                Align2::RIGHT_CENTER,
                "Installing…",
                FontId::proportional(14.),
                HOVER_CREAM,
            );
        } else if update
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
            && let Some(release) = self.data.releases.first().cloned()
        {
            self.start_install(ui.ctx(), release);
        }
    }

    // Only the rows scroll. Both ends of the bracket stay in view.
    fn library_frame(&mut self, ui: &mut Ui, window_height: f32) -> (Rect, Rect) {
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
        let bottom = Rect::from_min_max(frame.left_bottom() - vec2(0., FOOTER_HEIGHT), frame.max);
        let body = Rect::from_min_max(top.left_bottom(), bottom.right_top());
        let p = ui.painter();
        // Feather the black backing around the entire frame, including the
        // open right edge, while keeping the frosted texture inside the bars.
        let shadow = epaint::Shadow {
            offset: [0, 3],
            blur: 32,
            spread: 3,
            color: Color32::from_black_alpha(165),
        };
        p.add(shadow.as_shape(
            frame,
            CornerRadius {
                nw: 32,
                ne: 21,
                sw: 42,
                se: 34,
            },
        ));
        let glass = body.with_min_x(body.left() + TRACK_WIDTH);
        self.space.frosted_backdrop(p, glass);
        p.add(rail_backdrop(body, 1. / p.pixels_per_point()));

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
        let cap = CornerRadius {
            ne: 20,
            se: 20,
            ..Default::default()
        };
        if rail_button(ui, refresh, "⟳  REFRESH", MAUVE, CornerRadius::ZERO)
            .on_hover_text("Rescan folders")
            .clicked()
        {
            self.message.clear();
            self.refresh(ui.ctx());
        }
        if rail_button(
            ui,
            add,
            "+  ADD FOLDER",
            Color32::from_rgb(208, 161, 161),
            cap,
        )
        .clicked()
            && let Some(path) = rfd::FileDialog::new()
                .set_title("Select a game or library folder")
                .pick_folder()
        {
            match path.canonicalize().map_err(Into::into).and_then(|path| {
                if !self.data.hidden.contains(&path) {
                    library::add(&path, &mut self.data.folders, &self.data.root)?;
                }
                self.data
                    .update_hidden(|hidden| hidden.retain(|p| !p.starts_with(&path)))
            }) {
                Ok(()) => {
                    self.message.clear();
                    self.refresh(ui.ctx());
                }
                Err(e) => self.message = e.to_string(),
            }
        }
        self.space
            .vignette(ui.painter(), top, title.right(), 32, false);
        rail_label(
            ui.painter(),
            title.shrink2(vec2(27., 0.)),
            Align2::LEFT_CENTER,
            "GAME LIBRARY",
            21.,
        );

        rail_label(
            ui.painter(),
            refresh,
            Align2::CENTER_CENTER,
            "⟳  REFRESH",
            15.,
        );
        rail_label(
            ui.painter(),
            add,
            Align2::CENTER_CENTER,
            "+  ADD FOLDER",
            15.,
        );
        (body.shrink2(vec2(0., LIST_PADDING)), bottom)
    }

    fn library(&mut self, ui: &mut Ui) -> Option<Entry> {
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
        let mut action = None;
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
            let response = ui.interact(card, id, Sense::click());
            entry_menu(&response, &game.path, &mut action);
            if response.has_focus() {
                focused = Some(id);
            }
            if ui.rect_contains_pointer(card) {
                hovered = Some(id);
            }
            if response.clicked() {
                self.rail.selected = Some(id);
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
            let end = right - if count > 0 { 106. } else { 0. };
            let label = p.with_clip_rect(Rect::from_min_max(r.min, pos2(end, card.bottom())));
            text(&label, start, &game.name, 18., IVORY);
            if count > 0 {
                let anchor = pos2(right - 80., center.y);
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
                let line = Stroke::new(1., Color32::from_rgba_unmultiplied(200, 185, 164, 90));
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
                        p.with_clip_rect(Rect::from_min_max(r.min, pos2(right, r.bottom())));
                    let name_pos = origin + vec2(18., 0.);
                    text(&label, name_pos, &m.name, 15., IVORY);
                    if let Some(v) = &m.version {
                        let width = label
                            .layout_no_wrap(m.name.clone(), FontId::proportional(15.), IVORY)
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
                        .interact(row, mod_id, Sense::click())
                        .on_hover_cursor(CursorIcon::PointingHand);
                    if open {
                        entry_menu(&mod_response, &m.path, &mut action);
                    }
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
        match action {
            Some(LibraryAction::Open(path)) => self.run(ui.ctx(), move || {
                Event::FolderOpened(library::open_folder(&path))
            }),
            Some(LibraryAction::Hide(path)) => {
                match self.data.update_hidden(|hidden| {
                    hidden.insert(path);
                }) {
                    Ok(()) => {
                        self.data.filter_library();
                        ui.ctx().request_repaint();
                        return None;
                    }
                    Err(e) => self.message = format!("Could not remove entry: {e}"),
                }
            }
            None => {}
        }
        let hovered = hovered.or(focused);
        let entry = self.rail.active(&entries)?;
        let preview = hovered
            .filter(|id| *id != entry.id)
            .and_then(|id| entries.iter().find(|e| e.id == id))
            .copied();
        self.rail
            .paint(ui, entry, preview, entries[0].panel.top(), light);
        Some(entry)
    }

    fn footer(
        &mut self,
        ui: &mut Ui,
        bottom: Rect,
        entry: Option<Entry>,
        engine: Option<&std::path::Path>,
    ) {
        let launch = bottom.with_min_x(bottom.right() - 246.);
        let info = bottom.with_max_x(launch.left() - SEGMENT_GAP);
        let p = ui.painter();
        p.rect_filled(
            info,
            CornerRadius {
                sw: 42,
                ..Default::default()
            },
            VIOLET,
        );
        let running = self.launched.is_some();
        let label = match self.launched {
            Some(t) if t.elapsed().as_secs_f32() < 1.5 => "LAUNCHING…",
            Some(_) => "IN FLIGHT",
            None => "▶   LAUNCH",
        };
        let clicked = launch_button(ui, launch, entry.is_some() && !running, running, label);
        self.space
            .vignette(ui.painter(), bottom, info.right(), 42, true);
        rail_label(p, launch, Align2::CENTER_CENTER, label, 26.);
        if let Some(entry) = entry {
            let game = &self.data.games[entry.game];
            let name = entry.variant.map_or(&game.name, |i| &game.mods[i].name);
            let label = p.with_clip_rect(info.shrink2(vec2(18., 0.)));
            let origin = info.left_center() + vec2(32., 0.);
            text(&label, origin - vec2(0., 12.), "SELECTED", 13., GOLD);
            text(&label, origin + vec2(0., 9.), name, 19., IVORY);
            if !clicked {
                return;
            }
            if let Some(path) = engine {
                match library::command(path, game, entry.variant)
                    .and_then(|mut cmd| Ok(cmd.spawn()?))
                {
                    Ok(mut child) => {
                        self.launched = Some(std::time::Instant::now());
                        self.run(ui.ctx(), move || Event::GameExited(child.wait()));
                        ui.ctx().request_repaint();
                        self.message.clear();
                    }
                    Err(e) => self.message = format!("Could not start STA64. {e}"),
                }
            } else {
                self.open_picker()
            }
        }
    }

    fn open_picker(&mut self) {
        self.installed = releases::installed(&self.data.root);
        self.picker = true;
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
                    ui.heading(RichText::new("STA64 versions").size(23.).color(IVORY));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add_sized(
                                [64., 28.],
                                Button::new(RichText::new("Close").color(IVORY))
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
                    ui.add(Spinner::new().color(CHAMPAGNE));
                } else if self.data.releases.is_empty() {
                    if self.error.is_empty() {
                        ui.label("No compatible releases found.");
                    }
                    if ui.button("Retry").clicked() {
                        self.check(ctx);
                    }
                }
                ScrollArea::vertical().max_height(240.).show(ui, |ui| {
                    let mut chosen = None;
                    let current_path = self.engine.as_ref().map(|(_, path)| path);
                    if let Some(local) = &self.data.local
                        && Some(local) != current_path
                        && ui
                            .add_enabled(!self.installing, Button::new("Use bundled engine"))
                            .clicked()
                    {
                        match std::fs::remove_file(self.data.root.join("active")) {
                            Ok(()) => {
                                self.engine = self.data.engine();
                                self.picker = false;
                            }
                            Err(e) => self.error = format!("Could not select bundled engine. {e}"),
                        }
                    }
                    for version in &self.installed {
                        let v = version.to_string();
                        if self.data.releases.iter().any(|r| r.version == v) {
                            continue;
                        }
                        ui.horizontal(|ui| {
                            ui.label(format!("v{v}   ·   Installed"));
                            if current == Some(v.as_str()) {
                                ui.label("Current");
                            } else if ui
                                .add_enabled(!self.installing, Button::new("Use"))
                                .clicked()
                            {
                                chosen = Some(v);
                            }
                        });
                    }
                    if let Some(v) = chosen {
                        match releases::select_installed(&self.data.root, &v) {
                            Ok(()) => {
                                self.engine = self.data.engine();
                                self.picker = false;
                            }
                            Err(e) => self.error = e.to_string(),
                        }
                    }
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
                            IVORY,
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
                                CHAMPAGNE,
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
                                self.start_install(ctx, release.clone());
                                break;
                            }
                        }
                    }
                });
                if self.installing {
                    ui.horizontal(|ui| {
                        ui.add(Spinner::new().color(CHAMPAGNE));
                        ui.label("Downloading and verifying STA64…");
                    });
                }
                if !self.error.is_empty() {
                    ui.colored_label(Color32::from_rgb(253, 166, 145), &self.error);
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
        self.space
            .paint(ui.painter(), bounds, self.launched.is_some());
        let inset = ((bounds.width() - 920.) * 0.5).max(28.) as i8;
        CentralPanel::default()
            .frame(Frame::NONE.inner_margin(Margin::symmetric(inset, 20)))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 9.;
                self.header(ui, version);
                if !self.message.is_empty() {
                    ui.colored_label(CHAMPAGNE, &self.message);
                }
                let (body, bottom) = self.library_frame(ui, bounds.height());
                let mut list = ui.new_child(UiBuilder::new().max_rect(body));
                list.set_clip_rect(ui.clip_rect().intersect(body));
                // Keep the open glass edge soft until the pointer reaches the scrollbar.
                list.spacing_mut().scroll.active_handle_opacity = 0.22;
                list.spacing_mut().scroll.active_background_opacity = 0.;
                let entry = ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(&mut list, |ui| self.library(ui))
                    .inner;
                self.footer(
                    ui,
                    bottom,
                    entry,
                    engine.as_ref().map(|(_, path)| path.as_path()),
                );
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
    fn both_rail_joins_match_the_shaded_bars_and_straight_track() {
        let body = Rect::from_min_size(Pos2::ZERO, vec2(884., 450.));
        let mesh = rail_backdrop(body, 1.);
        assert!(mesh.is_valid());
        for (edge, bar) in [(body.left_top(), PEACH), (body.left_bottom(), VIOLET)] {
            let at_edge = mesh.vertices.iter().find(|v| v.pos == edge).unwrap();
            assert_eq!(
                at_edge.color,
                bar.lerp_to_gamma(Color32::BLACK, side_shade(0.) / 255.)
            );
        }
        for v in &mesh.vertices {
            if v.pos.y >= 36. && v.pos.y <= body.bottom() - 36. {
                assert!(v.pos.x <= TRACK_WIDTH);
                assert!(v.color == VIOLET || v.color == Color32::TRANSPARENT);
            }
        }
    }

    #[test]
    fn launch_target_follows_identity_across_reordering_and_collapse() {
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
        assert_eq!(rail.active(&rows).unwrap().id, id);
        rail.selected = Some(child.id);
        assert_eq!(rail.active(&rows).unwrap().variant, Some(0));
        assert_eq!(rail.active(&[other, base, child]).unwrap().id, child.id);
        rail.selected = Some(sibling.id);
        assert_eq!(rail.active(&rows).unwrap().variant, Some(1));
        assert_eq!(rail.active(&[base, other]).unwrap().id, id);
        rail.selected = Some(other.id);
        assert_eq!(rail.active(&rows).unwrap().game, 1);
        assert!(rail.active(&[]).is_none());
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
        assert_eq!(library_height(790., 0, 0, 9.), 194.);
        assert_eq!(library_height(790., 1, 0, 9.), 194.);
        assert_eq!(library_height(790., 3, 4, 9.), 504.);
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
