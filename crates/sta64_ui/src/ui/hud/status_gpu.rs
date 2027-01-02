//! Status widgets over the existing stock or LCARS information panel.
//! This owns its descendants and never alters the stock info/resource trees.

use bevy::picking::{Pickable, events::PointerClick, pointer::PointerButton};
use bevy::prelude::*;
use sta_sim::command::{BuildQueueId, CommandKind, Order};
use sta_sim::{EntityId, Fixed};

use super::layout::R;
use super::model::{self, HudFeed, Info};
use super::cargo_label;
use super::status::{self, JobState, QueueItem, SelectedStatus, StatusFeed};
use super::stock::{self, layout::StockLayout};
use super::{HudConfig, HudLayoutRes, HudRoot};
use crate::sim_link::CommandQueue;
use crate::render::gui_sprites::{GuiImage, GuiImageSampling};
use crate::ui::notices::Tooltip;
use crate::shared::ui_profile::UiProfile;
use crate::render::sprite_font::{SpriteText, SpriteTextStyle, sprite_text_styled};
use crate::ui::theme::Theme;

#[derive(Component)]
pub(super) struct StatusRoot;

#[derive(Component, Clone, Copy)]
pub(super) struct QueueCancel {
    builder: EntityId,
    slot: u32,
    job: BuildQueueId,
}

#[derive(Message)]
pub(super) struct QueueClick(Entity);

pub(super) fn on_queue_click(
    mut click: On<PointerClick>,
    cells: Query<(), With<QueueCancel>>,
    lifecycle: Option<Res<crate::shared::run::LifecycleGate>>,
    mut clicks: MessageWriter<QueueClick>,
) {
    if cells.contains(click.entity) {
        click.propagate(false);
        // Armada II's build wireframe uses the left_click binding (static executable and Input.map).
        if click.button == PointerButton::Primary
            && lifecycle.is_none_or(|gate| gate.is_foreground())
        {
            clicks.write(QueueClick(click.entity));
        }
    }
}

#[derive(Component, Clone, Copy)]
pub(super) enum LiveValue {
    QueueProgress(usize, f32),
    Construction(f32),
    ConstructionPercent,
    Cargo(f32),
    /// STA64's own cargo text.
    CargoAmount,
    /// The mounted game's cargo text ([`cargo_label`]).
    CargoLabel,
}

#[derive(Clone, Debug, PartialEq)]
struct Shape {
    selected: EntityId,
    stock: bool,
    native_construction_meter: bool,
    queue: Vec<QueueShape>,
    cargo: bool,
    cargo_resource: Option<u8>,
    cargo_carried: Option<u8>,
    cargo_crew: bool,
    construction: bool,
    slots: Vec<(usize, R)>,
    speed_queue: bool,
    progress: Option<R>,
    cargo_bar: Option<R>,
    /// Where the mounted game's own cargo text goes ([`cargo_label`]).
    cargo_label: Option<R>,
    lcars_card: Option<R>,
}

#[derive(Clone, Debug, PartialEq)]
struct QueueShape {
    queue_id: Option<BuildQueueId>,
    def: sta_sim::ContentKey,
    state: JobState,
    name: String,
    model: Option<String>,
    odf: Option<String>,
}

#[cfg(test)]
#[path = "status_frames.rs"]
mod frames;

#[derive(Resource, Default)]
pub(super) struct StatusUiState {
    last: Option<Shape>,
}

impl StatusUiState {
    pub(super) fn fallback_card(&self) -> Option<R> {
        self.last.as_ref().and_then(|shape| shape.lcars_card)
    }
}

fn rect(r: R) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: Val::Px(r.x),
        top: Val::Px(r.y),
        width: Val::Px(r.w),
        height: Val::Px(r.h),
        ..default()
    }
}

#[allow(clippy::too_many_arguments)]
fn text(
    commands: &mut Commands,
    parent: Entity,
    r: R,
    value: String,
    theme: &Theme,
    live: Option<LiveValue>,
    stock: bool,
) {
    let style = SpriteTextStyle::default().centered().wrapped(r.w);
    let style = if stock { style.stock_fallback() } else { style };
    let wrapper = commands
        .spawn((
            Node {
                overflow: Overflow::clip(),
                ..rect(r)
            },
            Pickable::IGNORE,
            ChildOf(parent),
        ))
        .id();
    let mut child = commands.spawn((
        sprite_text_styled(value, theme.micro_size.max(16.0), theme.text, style),
        ChildOf(wrapper),
    ));
    if let Some(live) = live {
        child.insert(live);
    }
}

#[allow(clippy::too_many_arguments)]
fn clipped_bar(
    commands: &mut Commands,
    parent: Entity,
    r: R,
    fraction: f32,
    theme: &Theme,
    sprite: Option<&str>,
    tint: Color,
    kind: LiveValue,
) {
    let track = commands
        .spawn((
            rect(r),
            BackgroundColor(theme.track),
            Pickable::IGNORE,
            ChildOf(parent),
        ))
        .id();
    let clip = commands
        .spawn((
            kind,
            Node {
                width: Val::Px(r.w * fraction.clamp(0.0, 1.0)),
                height: Val::Percent(100.0),
                overflow: Overflow::clip(),
                ..default()
            },
            Pickable::IGNORE,
            ChildOf(track),
        ))
        .id();
    let fill = commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(0.0),
                top: Val::Px(0.0),
                width: Val::Px(r.w),
                height: Val::Px(r.h),
                ..default()
            },
            BackgroundColor(tint),
            Pickable::IGNORE,
            ChildOf(clip),
        ))
        .id();
    if let Some(sprite) = sprite.filter(|s| !s.is_empty()) {
        commands.entity(fill).insert(
            GuiImage::new(sprite)
                .with_color(tint)
                .with_sampling(GuiImageSampling::Linear),
        );
    }
}

/// Armada II keeps the meter's disabled sprite visible while there is no
/// active work. The working fill clips the same sprite over that track.
fn native_construction_bar(
    commands: &mut Commands,
    parent: Entity,
    r: R,
    progress: Option<f32>,
    layout: &StockLayout,
    theme: &Theme,
) {
    let sprite = layout
        .name("infoSingleConstructionBar")
        .unwrap_or("large_construction_bar");
    let track_colour = layout
        .colour("infoSingleConstructionBarDisableColor")
        .unwrap_or(Color::srgb(0.3, 0.3, 0.3));
    let track = commands
        .spawn((
            rect(r),
            GuiImage::new(sprite)
                .with_color(track_colour)
                .with_sampling(GuiImageSampling::Linear),
            Pickable::IGNORE,
            ChildOf(parent),
        ))
        .id();
    let Some(progress) = progress else { return };
    let fill_colour = layout
        .colour("infoSingleConstructionBarColor")
        .unwrap_or(theme.warn);
    let clip = commands
        .spawn((
            LiveValue::QueueProgress(0, r.w),
            Node {
                width: Val::Px(r.w * progress.clamp(0.0, 1.0)),
                height: Val::Percent(100.0),
                overflow: Overflow::clip(),
                ..default()
            },
            Pickable::IGNORE,
            ChildOf(track),
        ))
        .id();
    commands.spawn((
        Node {
            position_type: PositionType::Absolute,
            width: Val::Px(r.w),
            height: Val::Px(r.h),
            ..default()
        },
        GuiImage::new(sprite)
            .with_color(fill_colour)
            .with_sampling(GuiImageSampling::Linear),
        Pickable::IGNORE,
        ChildOf(clip),
    ));
}

/// Number of columns and square size for the compact wireframe card.
fn queue_grid(width: f32, count: usize) -> (usize, f32, usize) {
    let inner = (width - 16.0).max(0.0);
    let columns = (((inner + 4.0) / 68.0).floor() as usize).clamp(1, 5);
    let cell = ((inner - (columns - 1) as f32 * 4.0) / columns as f32).clamp(0.0, 64.0);
    let rows = count.div_ceil(columns);
    (columns, cell, rows)
}

fn queue_card_height(width: f32, count: usize, extra_rows: usize) -> f32 {
    let (_, cell, rows) = queue_grid(width, count);
    rows as f32 * (cell + 12.0) + extra_rows as f32 * 26.0 + 10.0
}

/// `writes_cargo`: the mounted game writes its own cargo text ([`cargo_label::written`]).
fn stock_shape(
    selected: EntityId,
    status: &SelectedStatus,
    layout: &StockLayout,
    info: &Info,
    armada_one: bool,
    writes_cargo: bool,
) -> Shape {
    let variant = layout.info_variant(info);
    let origin = layout.info_origin(variant);
    let compact = !armada_one && variant == 1;
    let panel = layout.info_area(variant);
    // Classic can author a queue for the tall builder card only. A medium
    // research station uses the adjacent card if its entries would spill.
    let queue_rect = |key: &str| {
        layout.at(origin, key).filter(|r| {
            !compact || panel.is_some_and(|p| r.x >= p.x && r.y >= p.y && r.right() <= p.right() && r.bottom() <= p.bottom())
        })
    };
    // The native info panel puts a rig's site build on the compact card. A deployment
    // or weld has no queue ID, even when the active skin is Fleet Operations.
    let inline_rig = !armada_one && status.construction_rig
        && status.queue.first().is_none_or(|head| head.queue_id.is_none());
    let mut slots: Vec<_> = if inline_rig {
        Vec::new()
    } else {
        (0..10).filter_map(|i| queue_rect(&format!("infoBuildQueue_{i}")).map(|r| (i, r))).collect()
    };
    if compact && slots.len() < status.queue.len().min(10) {
        slots.clear();
    }
    let mut speed_queue = false;
    let mut progress = if inline_rig {
        layout.construction_bar(origin).or_else(|| {
            let card = panel?;
            let caption = layout.at(origin, "infoSingleCaptainTextArea")?;
            let w = caption.w.min(card.right() - caption.x);
            let h = caption.h.min(card.bottom() - caption.bottom());
            (w > 0.0 && h > 0.0).then(|| R::new(caption.x, caption.bottom(), w, h))
        })
    } else {
        queue_rect("infoProgressBar")
    };
    if armada_one && slots.is_empty() && !status.queue.is_empty() {
        slots = stock::a1::speed::queue_slots(layout);
        if let Some((_, head)) = slots.first() {
            speed_queue = true;
            let height = (head.h * 0.12).max(3.0);
            progress = Some(R::new(head.x, head.y + head.h - height, head.w, height));
        }
    }
    let cargo_bar = layout.at(origin, "infoSingleDilithiumBarArea");
    let fallback_queue = !inline_rig && slots.is_empty() && !status.queue.is_empty();
    let fallback_progress = !slots.is_empty()
        && progress.is_none()
        && status.queue.first().and_then(|job| job.progress).is_some();
    let fallback_construction = status.construction.is_some()
        && layout.construction_bar(origin).is_none();
    // The game's cargo text has the captain's area, unless the craft has a captain's name to show there.
    let captain = matches!(info, Info::Single(single) if single.captain.as_deref().is_some_and(|name| !name.trim().is_empty()));
    let cargo_label = layout.at(origin, "infoSingleCaptainTextArea").filter(|_| status.cargo.is_some() && writes_cargo && !captain);
    let fallback_cargo = status.cargo.is_some() && cargo_bar.is_none() && cargo_label.is_none();
    // Some stock sheets, notably A1, omit queue slots. Other sheets may omit
    // individual bars. Only the missing widgets use the adjacent card.
    let lcars_card =
        if fallback_queue || fallback_progress || fallback_construction || fallback_cargo {
            layout.info_area(variant).map(|panel| {
                let jobs = if fallback_queue {
                    status.queue.len().min(10)
                } else if fallback_progress {
                    1
                } else {
                    0
                };
                let h = queue_card_height(
                    panel.w,
                    jobs,
                    usize::from(fallback_cargo) + usize::from(fallback_construction),
                );
                R::new(panel.x, (panel.y - h - 8.0).max(0.0), panel.w, h)
            })
        } else {
            None
        };
    Shape {
        selected,
        stock: true,
        native_construction_meter: inline_rig
            || (layout.has_a2_info() && variant == 2 && progress.is_some()),
        queue: status
            .queue
            .iter()
            .map(|q| QueueShape {
                queue_id: q.queue_id,
                def: q.def,
                state: q.state,
                name: q.name.clone(),
                model: q.model.clone(),
                odf: q.odf.clone(),
            })
            .collect(),
        cargo: status.cargo.is_some(),
        cargo_resource: status.cargo.and_then(|c| c.resource),
        cargo_carried: status.cargo.and_then(|c| c.carried),
        cargo_crew: status.cargo.is_some_and(|c| c.crew),
        construction: status.construction.is_some(),
        slots,
        speed_queue,
        progress,
        cargo_bar,
        cargo_label,
        lcars_card,
    }
}

fn lcars_shape(
    selected: EntityId,
    status: &SelectedStatus,
    layout: &HudLayoutRes,
    info: &Info,
    theme: &Theme,
) -> Shape {
    let panel = layout.0.bottom_row(info.height()).info;
    let jobs = status.queue.len().min(10);
    let extras = usize::from(status.cargo.is_some()) + usize::from(status.construction.is_some());
    let height = queue_card_height(panel.w, jobs, extras);
    let card = (jobs + extras > 0).then(|| {
        R::new(
            panel.x,
            (panel.y - height - theme.gap).max(0.0),
            panel.w,
            height,
        )
    });
    Shape {
        selected,
        stock: false,
        native_construction_meter: false,
        queue: status
            .queue
            .iter()
            .map(|q| QueueShape {
                queue_id: q.queue_id,
                def: q.def,
                state: q.state,
                name: q.name.clone(),
                model: q.model.clone(),
                odf: q.odf.clone(),
            })
            .collect(),
        cargo: status.cargo.is_some(),
        cargo_resource: status.cargo.and_then(|c| c.resource),
        cargo_carried: status.cargo.and_then(|c| c.carried),
        cargo_crew: status.cargo.is_some_and(|c| c.crew),
        construction: status.construction.is_some(),
        slots: Vec::new(),
        speed_queue: false,
        progress: None,
        cargo_bar: None,
        cargo_label: None,
        lcars_card: card,
    }
}

fn queue_art(
    commands: &mut Commands,
    root: Entity,
    r: R,
    feed: &HudFeed,
    item: &QueueItem,
    build_icon: bool,
) {
    let officer_upgrade = feed
        .content
        .as_deref()
        .and_then(|db| db.unit(item.def))
        .is_some_and(|def| def.a1_officer_upgrade_gain.is_some());
    if (build_icon || officer_upgrade)
        && let Some(odf) = item.odf.as_deref()
    {
        let mut art = GuiImage::new("");
        art.names = model::build_sprite_names(item.model.as_deref().unwrap_or_default(), odf);
        commands.spawn((rect(r), art, Pickable::IGNORE, ChildOf(root)));
    } else if let Some(model) = item.model.as_deref() {
        stock::queue_wireframe(commands, root, r, model);
    }
}

fn queue_button(
    commands: &mut Commands,
    root: Entity,
    r: R,
    builder: EntityId,
    slot: usize,
    item: &QueueItem,
) {
    let (Some(job), Ok(slot)) = (item.queue_id, u32::try_from(slot)) else {
        return;
    };
    commands.spawn((
        rect(r),
        Pickable::default(),
        QueueCancel { builder, slot, job },
        Tooltip::new(crate::shared::i18n::trf("Cancel {0} from queue", &[&item.name])),
        ChildOf(root),
    ));
}

#[allow(clippy::too_many_arguments)]
fn draw_stock(
    commands: &mut Commands,
    root: Entity,
    feed: &HudFeed,
    status: &SelectedStatus,
    shape: &Shape,
    layout: &StockLayout,
    theme: &Theme,
    info: &Info,
) {
    if shape.lcars_card.is_some() {
        let origin = layout.info_origin(layout.info_variant(info));
        let fallback = SelectedStatus {
            queue: if status.construction_rig && shape.native_construction_meter {
                Vec::new()
            } else if shape.slots.is_empty() {
                status.queue.clone()
            } else if shape.progress.is_none() {
                status
                    .queue
                    .first()
                    .filter(|job| job.progress.is_some())
                    .cloned()
                    .into_iter()
                    .collect()
            } else {
                Vec::new()
            },
            construction: status.construction.filter(|_| layout.construction_bar(origin).is_none()),
            cargo: status.cargo.filter(|_| shape.cargo_bar.is_none() && shape.cargo_label.is_none()),
            ..Default::default()
        };
        draw_lcars(commands, root, feed, &fallback, shape, theme);
    }
    for (index, (item, (slot_index, r))) in status.queue.iter().zip(&shape.slots).enumerate() {
        let slot = commands
            .spawn((rect(*r), Pickable::IGNORE, ChildOf(root)))
            .id();
        if let Some(sprite) = layout.name(&format!("infoBuildQueueSlot_{slot_index}")) {
            commands.spawn((
                Node {
                    width: Val::Percent(100.0),
                    height: Val::Percent(100.0),
                    ..default()
                },
                GuiImage::new(sprite),
                Pickable::IGNORE,
                ChildOf(slot),
            ));
        }
        queue_art(commands, root, *r, feed, item, shape.speed_queue);
        queue_button(commands, root, *r, shape.selected, index, item);
    }
    if status.queue.len() > shape.slots.len()
        && let Some((_, last)) = shape.slots.last()
    {
        text(
            commands,
            root,
            R::new(last.x + last.w - 35.0, last.y, 35.0, 20.0),
            format!("+{}", status.queue.len() - shape.slots.len()),
            theme,
            None,
            true,
        );
    }
    if shape.native_construction_meter && let Some(r) = shape.progress
    {
        native_construction_bar(
            commands,
            root,
            r,
            status.queue.first().and_then(|head| head.progress),
            layout,
            theme,
        );
    } else if let Some(head) = status.queue.first()
        && let Some(value) = head.progress
        && let Some(r) = shape.progress
    {
        clipped_bar(
            commands,
            root,
            r,
            value,
            theme,
            layout
                .name("infoSingleConstructionBar")
                .or(Some("large_construction_bar")),
            layout
                .colour("infoSingleConstructionBarColor")
                .unwrap_or(theme.warn),
            LiveValue::QueueProgress(0, r.w),
        );
    }
    let origin = layout.info_origin(layout.info_variant(info));
    if let Some(value) = status.construction
        && !layout.a1_construction_bar()
        && let Some(r) = layout.construction_bar(origin)
    {
        clipped_bar(
            commands,
            root,
            r,
            value,
            theme,
            layout.name("infoSingleConstructionBar"),
            layout
                .colour("infoSingleConstructionBarColor")
                .unwrap_or(theme.warn),
            LiveValue::Construction(r.w),
        );
    }
    let family = feed.content.as_deref().is_some_and(|db| cargo_label::written(db.profile()));
    if let Some(cargo) = status.cargo
        && let Some(r) = shape.cargo_bar
    {
        clipped_bar(
            commands,
            root,
            r,
            cargo.fraction,
            theme,
            layout.name("infoSingleDilithiumBar"),
            cargo_colour(layout, &cargo, family, theme),
            LiveValue::Cargo(r.w),
        );
        // Thin native bars keep their fill; add the optional numeric label
        // only when a full line fits inside the authored rectangle.
        if shape.cargo_label.is_none() && r.h >= theme.micro_size.max(16.0) {
            let (value, live) = match cargo_label::text(feed, &cargo) {
                Some(label) => (label, LiveValue::CargoLabel),
                None => (cargo_text(feed, cargo.amount, cargo.capacity, cargo.resource), LiveValue::CargoAmount),
            };
            text(commands, root, R::new(r.x, r.y, r.w, r.h), value, theme, Some(live), true);
        }
    }
    if let Some(cargo) = status.cargo
        && let Some(r) = shape.cargo_label
        && let Some(value) = cargo_label::text(feed, &cargo)
    {
        let colour = cargo_colour(layout, &cargo, family, theme);
        let entity = stock::info_text(commands, root, r, value, colour, theme.small_size, None);
        commands.entity(entity).insert(LiveValue::CargoLabel);
    }
}

fn cargo_text(feed: &HudFeed, amount: Fixed, capacity: Fixed, resource: Option<u8>) -> String {
    let name = resource
        .and_then(|id| {
            feed.content
                .as_deref()
                .map(|db| db.resources().name(usize::from(id)))
        })
        .unwrap_or("CARGO");
    format!(
        "{} {:.0}/{:.0}",
        name.to_uppercase(),
        amount.to_f32(),
        capacity.to_f32()
    )
}

/// The colour of a hold's bar and of its text. The Armada II family takes both from the resource readout's palette and
/// reads no key for the bar (read from the executable, static); Armada I's bar has a key of its own.
fn cargo_colour(layout: &StockLayout, cargo: &status::CargoStatus, family: bool, theme: &Theme) -> Color {
    if family {
        // The palette numbers crew 0 and officers 1 before the hold's slots, and has an entry for a hold without a
        // resource: mission goods and an empty cargo ship.
        let id = if cargo.crew { 0 } else { cargo.resource.or(cargo.carried).map_or(stock::NO_RESOURCE, |slot| usize::from(slot) + 2) };
        return stock::resource_colour(layout, id, theme.text);
    }
    layout.colour("infoSingleDilithiumBarColor").filter(|_| cargo.resource.is_none_or(|slot| slot == 0))
        .or_else(|| cargo.resource.and_then(|slot| layout.colour(&format!("resource_{}_color", usize::from(slot) + 2))))
        .unwrap_or(theme.accent3)
}

fn draw_lcars(
    commands: &mut Commands,
    root: Entity,
    feed: &HudFeed,
    status: &SelectedStatus,
    shape: &Shape,
    theme: &Theme,
) {
    let Some(card) = shape.lcars_card else { return };
    commands.spawn((
        rect(card),
        BackgroundColor(theme.panel.with_alpha(0.92)),
        BorderColor::all(theme.accent2),
        Pickable::IGNORE,
        ChildOf(root),
    ));
    let mut y = card.y + 5.0;
    let (columns, cell, rows) = queue_grid(card.w, status.queue.len().min(10));
    for (i, item) in status.queue.iter().take(10).enumerate() {
        let x = card.x + 8.0 + (i % columns) as f32 * (cell + 4.0);
        let top = y + (i / columns) as f32 * (cell + 12.0);
        queue_art(
            commands,
            root,
            R::new(x, top, cell, cell),
            feed,
            item,
            false,
        );
        queue_button(
            commands,
            root,
            R::new(x, top, cell, cell),
            shape.selected,
            i,
            item,
        );
        if let Some(value) = item.progress {
            let bar = R::new(x, top + cell + 2.0, cell, 3.0);
            clipped_bar(
                commands,
                root,
                bar,
                value,
                theme,
                None,
                theme.warn,
                LiveValue::QueueProgress(i, bar.w),
            );
        }
    }
    y += rows as f32 * (cell + 12.0);
    if status.queue.len() > 10 {
        text(
            commands,
            root,
            R::new(card.x + card.w - 55.0, card.y + 3.0, 50.0, 20.0),
            format!("+{}", status.queue.len() - 10),
            theme,
            None,
            false,
        );
    }
    if let Some(value) = status.construction {
        text(
            commands,
            root,
            R::new(card.x + 8.0, y, (card.w - 118.0).max(30.0), 22.0),
            format!("CONSTRUCTION {}%", (value * 100.0).round() as i32),
            theme,
            Some(LiveValue::ConstructionPercent),
            false,
        );
        let bar = R::new(card.x + card.w - 100.0, y + 18.0, 90.0, 3.0);
        clipped_bar(
            commands,
            root,
            bar,
            value,
            theme,
            None,
            theme.warn,
            LiveValue::Construction(bar.w),
        );
        y += 26.0;
    }
    if let Some(cargo) = status.cargo {
        text(
            commands,
            root,
            R::new(card.x + 8.0, y, card.w - 16.0, 22.0),
            cargo_text(feed, cargo.amount, cargo.capacity, cargo.resource),
            theme,
            Some(LiveValue::CargoAmount),
            false,
        );
        let bar = R::new(card.x + card.w - 100.0, y + 18.0, 90.0, 3.0);
        clipped_bar(
            commands,
            root,
            bar,
            cargo.fraction,
            theme,
            None,
            theme.accent3,
            LiveValue::Cargo(bar.w),
        );
    }
}

/// Rebuild only when selection, authored geometry, queue identity, or theme changes.
#[allow(clippy::too_many_arguments)]
pub(super) fn refresh(
    mut commands: Commands,
    feed: Res<HudFeed>,
    source: Res<StatusFeed>,
    config: Res<HudConfig>,
    theme: Res<Theme>,
    profile: Option<Res<UiProfile>>,
    layout: Res<HudLayoutRes>,
    stock_state: Res<stock::StockState>,
    roots: Query<Entity, With<HudRoot>>,
    existing: Query<Entity, With<StatusRoot>>,
    mut state: ResMut<StatusUiState>,
) {
    let Ok(root) = roots.single() else {
        state.last = None;
        return;
    };
    let status = status::selected(&feed, &source);
    let Info::Single(info) = model::info(&feed) else {
        for entity in &existing {
            commands.entity(entity).despawn();
        }
        state.last = None;
        return;
    };
    let stock = stock::enabled(profile.as_deref(), &config);
    let shape = if stock {
        let Some(stock_layout) = stock_state.layout.as_ref() else {
            for entity in &existing {
                commands.entity(entity).despawn();
            }
            state.last = None;
            return;
        };
        let armada_one = profile.as_deref() == Some(&UiProfile::Armada1);
        stock_shape(
            info.id,
            &status,
            stock_layout,
            &Info::Single(info.clone()),
            armada_one,
            feed.content.as_deref().is_some_and(|db| cargo_label::written(db.profile())),
        )
    } else {
        lcars_shape(
            info.id,
            &status,
            &layout,
            &Info::Single(info.clone()),
            &theme,
        )
    };
    if !shape.native_construction_meter && status.queue.is_empty() && status.cargo.is_none() && status.construction.is_none() {
        for entity in &existing {
            commands.entity(entity).despawn();
        }
        state.last = None;
        return;
    }
    if state.last.as_ref() == Some(&shape)
        && !theme.is_changed()
        && !config.is_changed()
        && !layout.is_changed()
        && !existing.is_empty()
    {
        return;
    }
    for entity in &existing {
        commands.entity(entity).despawn();
    }
    let overlay = commands
        .spawn((
            StatusRoot,
            Pickable::IGNORE,
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                ..default()
            },
            ChildOf(root),
        ))
        .id();
    if stock {
        if let Some(stock_layout) = stock_state.layout.as_ref() {
            draw_stock(
                &mut commands,
                overlay,
                &feed,
                &status,
                &shape,
                stock_layout,
                &theme,
                &Info::Single(info),
            );
        }
    } else {
        draw_lcars(&mut commands, overlay, &feed, &status, &shape, &theme);
    }
    state.last = Some(shape);
}

/// Numeric values change each tick without disturbing sprite/glyph owners.
pub(super) fn update_values(
    feed: Res<HudFeed>,
    source: Res<StatusFeed>,
    mut bars: Query<(&LiveValue, &mut Node)>,
    mut texts: Query<(&LiveValue, &mut SpriteText)>,
) {
    let status = status::selected(&feed, &source);
    for (kind, mut node) in &mut bars {
        let value = match kind {
            LiveValue::QueueProgress(i, width) => status
                .queue
                .get(*i)
                .and_then(|q| q.progress)
                .map(|p| p * width),
            LiveValue::Construction(width) => status.construction.map(|p| p * width),
            LiveValue::Cargo(width) => status.cargo.map(|c| c.fraction * width),
            _ => None,
        };
        if let Some(width) = value {
            let width = Val::Px(width.clamp(0.0, f32::MAX));
            if node.width != width {
                node.width = width;
            }
        }
    }
    for (kind, mut text) in &mut texts {
        let value = match kind {
            LiveValue::ConstructionPercent => status
                .construction
                .map(|p| format!("CONSTRUCTION {}%", (p * 100.0).round() as i32)),
            LiveValue::CargoAmount => status
                .cargo
                .map(|c| cargo_text(&feed, c.amount, c.capacity, c.resource)),
            LiveValue::CargoLabel => status.cargo.and_then(|c| cargo_label::text(&feed, &c)),
            _ => None,
        };
        if let Some(value) = value
            && text.text != value
        {
            text.text = value;
        }
    }
}

/// A queue cell is bound to the job shown when it was drawn. Recheck the
/// current selection and job id so a stale cell cannot cancel a shifted slot.
#[allow(clippy::too_many_arguments)]
pub(super) fn press_queue(
    mut clicks: MessageReader<QueueClick>,
    cells: Query<&QueueCancel>,
    feed: Res<HudFeed>,
    source: Res<StatusFeed>,
    avatar: Option<Res<super::avatar::ChoiceState>>,
    cheat: Option<Res<crate::shared::text_entry::CheatInput>>,
    menu: Option<Res<crate::shared::run::InGameMenu>>,
    scene: Option<Res<crate::shared::run::MenuSceneOpen>>,
    cine: Option<Res<crate::shared::run::CineractiveState>>,
    local: Option<Res<crate::shared::local_player::LocalPlayer>>,
    mut commands: ResMut<CommandQueue>,
) {
    if scene.is_some()
        || menu.is_some_and(|m| m.open)
        || cine.is_some_and(|c| c.on)
        || avatar.is_some_and(|a| a.is_open())
        || cheat.is_some_and(|c| c.open || c.blocked_this_frame)
        || local.is_some_and(|p| p.0 != Some(feed.player))
    {
        clicks.read().for_each(drop);
        return;
    }
    let mut clicked = clicks.read().filter_map(|QueueClick(entity)| cells.get(*entity).ok()).peekable();
    if clicked.peek().is_none() {
        return;
    }
    let [builder] = feed.selected.as_slice() else {
        return;
    };
    let selected = status::selected(&feed, &source);
    let mut sent = Vec::new();
    for cell in clicked {
        if cell.builder != *builder || sent.contains(&cell.job) {
            continue;
        }
        let Some(item) = selected.queue.get(cell.slot as usize) else {
            continue;
        };
        if item.queue_id != Some(cell.job) {
            continue;
        }
        // The class of the queued item, not of its builder, refuses the delete (`allowBuildQueuePop`, read from the
        // Fleet Operations hooks, static); the sim's cancel asks the same.
        if feed.content.as_deref().and_then(|db| db.unit(item.def)).is_some_and(|def| def.fleet_policy.lock_queue) {
            continue;
        }
        sent.push(cell.job);
        commands.0.push(CommandKind::Order(Order::CancelBuild {
            builder: cell.builder,
            slot: cell.slot,
            job: cell.job,
        }));
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use sta_content::gui_cfg::{GuiLayout, Panel, Rect};
    use sta_sim::ContentKey;
    use sta_sim::production::view::{ProductionJobView, ProductionView};
    use sta_sim::view::UnitFlags;
    use sta_sim::{PlayerId, UnitView, Vec3, WorldView};

    use super::*;
    use crate::ui::hud::model::Single;

    fn info(builder: bool) -> Info {
        Info::Single(Single {
            id: EntityId(7),
            name: "Yard".into(),
            captain: None,
            registry: None,
            class: "Station".into(),
            own: true,
            hull: 1.0,
            hull_now: 100,
            hull_max: 100,
            shield: None,
            progress: None,
            builder,
            has_build_queue: builder,
            yard: builder,
        })
    }

    fn queued() -> SelectedStatus {
        SelectedStatus {
            queue: vec![
                QueueItem {
                    queue_id: Some(BuildQueueId(1)),
                    def: ContentKey(1),
                    odf: Some("ship.odf".into()),
                    model: Some("models/ship.sod".into()),
                    name: "Ship".into(),
                    state: JobState::Building,
                    progress: Some(0.5),
                },
                QueueItem {
                    queue_id: Some(BuildQueueId(2)),
                    def: ContentKey(2),
                    odf: Some("frigate".into()),
                    model: None,
                    name: "Frigate".into(),
                    state: JobState::Queued,
                    progress: None,
                },
            ],
            ..Default::default()
        }
    }

    fn click_app(stock: bool) -> (App, Entity) {
        use bevy::ecs::system::RunSystemOnce;

        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_message::<QueueClick>()
            .add_observer(on_queue_click)
            .add_systems(Update, press_queue)
            .insert_resource(CommandQueue::default());
        let mut view = WorldView::default();
        view.units.push(UnitView {
            id: EntityId(7),
            def: ContentKey::NONE,
            owner: PlayerId(1),
            pos: Vec3::ZERO,
            heading: (Fixed::ZERO, Fixed::ONE),
            speed: Fixed::ZERO,
            hull: [Fixed::ONE; 2],
            shields: [[Fixed::ZERO; 2]; 4],
            flags: UnitFlags::SELECTABLE,
            progress: None,
            crew: None,
            energy: None,
            autonomy: None,
        });
        view.visibility.push((PlayerId(1), vec![EntityId(7)]));
        app.insert_resource(HudFeed {
            view: Arc::new(view),
            player: PlayerId(1),
            selected: vec![EntityId(7)],
            ..Default::default()
        });
        app.insert_resource(StatusFeed {
            production: vec![ProductionView {
                builder: EntityId(7),
                portal: None,
                research: None,
                officer_upgrades: None,
                jobs: vec![
                    ProductionJobView {
                        queue_id: Some(BuildQueueId(1)),
                        def: ContentKey(1),
                        progress: Fixed::ZERO,
                        paid: true,
                        started: true,
                    },
                    ProductionJobView {
                        queue_id: Some(BuildQueueId(2)),
                        def: ContentKey(2),
                        progress: Fixed::ZERO,
                        paid: false,
                        started: false,
                    },
                ],
                site: None,
            }],
            ..Default::default()
        });
        let root = app.world_mut().spawn_empty().id();
        let status = queued();
        let selected = info(true);
        let theme = Theme::default();
        if stock {
            let mut cfg = GuiLayout {
                canvas: (1600, 1200),
                ..Default::default()
            };
            cfg.rects.insert(
                "infoBuildQueue_0".into(),
                Rect {
                    x: 10,
                    y: 10,
                    w: 96,
                    h: 96,
                },
            );
            cfg.rects.insert(
                "infoBuildQueue_1".into(),
                Rect {
                    x: 110,
                    y: 10,
                    w: 96,
                    h: 96,
                },
            );
            let layout = StockLayout::new(&cfg, Vec2::new(1600.0, 1200.0));
            let shape = stock_shape(EntityId(7), &status, &layout, &selected, false, false);
            app.world_mut()
                .run_system_once(move |mut commands: Commands, feed: Res<HudFeed>| {
                    draw_stock(
                        &mut commands,
                        root,
                        &feed,
                        &status,
                        &shape,
                        &layout,
                        &theme,
                        &selected,
                    );
                })
                .unwrap();
        } else {
            let layout = HudLayoutRes(super::super::layout::HudLayout::new(None, 16.0 / 9.0));
            let shape = lcars_shape(EntityId(7), &status, &layout, &selected, &theme);
            app.world_mut()
                .run_system_once(move |mut commands: Commands, feed: Res<HudFeed>| {
                    draw_lcars(&mut commands, root, &feed, &status, &shape, &theme);
                })
                .unwrap();
        }
        let mut q = app.world_mut().query::<(Entity, &QueueCancel)>();
        let buttons: Vec<_> = q
            .iter(app.world())
            .map(|(entity, cell)| (entity, cell.slot))
            .collect();
        assert_eq!(buttons.len(), 2);
        let clicked = buttons.into_iter().find(|(_, slot)| *slot == 1).unwrap().0;
        (app, clicked)
    }

    fn click(app: &mut App, entity: Entity, button: PointerButton) {
        use bevy::picking::{backend::HitData, events::Pointer, pointer::{Location, PointerId}};
        let camera = app.world_mut().spawn_empty().id();
        app.world_mut().trigger(PointerClick {
            entity,
            pointer: Pointer::new(PointerId::Mouse, Location {
                target: bevy::camera::NormalizedRenderTarget::None { width: 1, height: 1 },
                position: Vec2::ZERO,
            }),
            button,
            hit: HitData::new(camera, 0.0, None, None),
            duration: std::time::Duration::ZERO,
            count: 1,
        });
    }

    #[test]
    fn stock_and_lcars_cells_cancel_one_matching_job() {
        for stock in [true, false] {
            let (mut app, clicked) = click_app(stock);
            click(&mut app, clicked, PointerButton::Secondary);
            app.update();
            assert!(app.world().resource::<CommandQueue>().0.is_empty());
            click(&mut app, clicked, PointerButton::Primary);
            click(&mut app, clicked, PointerButton::Primary);
            app.update();
            let queue = &app.world().resource::<CommandQueue>().0;
            assert_eq!(queue.len(), 1);
            assert!(matches!(
                queue[0],
                CommandKind::Order(Order::CancelBuild {
                    builder: EntityId(7),
                    slot: 1,
                    job: BuildQueueId(2)
                })
            ));
        }
    }

    /// `allowBuildQueuePop` off on the clicked item's class refuses the delete; off on the builder's or another
    /// item's class does not.
    #[test]
    fn a_queue_delete_asks_the_queued_items_class() {
        use sta_content::{ContentDb, UnitDef};
        for locked in ["yard", "head", "waiting"] {
            let mut db = ContentDb::builder().profile(sta_content::Profile::Fo4);
            for name in ["yard", "head", "waiting"] {
                let mut unit = UnitDef::new(name, "craft");
                unit.fleet_policy.lock_queue = name == locked;
                db = db.unit(unit);
            }
            let db = Arc::new(db.build().unwrap());
            let (mut app, clicked) = click_app(true);
            {
                let mut feed = app.world_mut().resource_mut::<HudFeed>();
                Arc::make_mut(&mut feed.view).units[0].def = db.key("yard").unwrap();
                feed.content = Some(Arc::clone(&db));
            }
            {
                let mut status = app.world_mut().resource_mut::<StatusFeed>();
                status.production[0].jobs[0].def = db.key("head").unwrap();
                status.production[0].jobs[1].def = db.key("waiting").unwrap();
            }
            click(&mut app, clicked, PointerButton::Primary);
            app.update();
            assert_eq!(app.world().resource::<CommandQueue>().0.is_empty(), locked == "waiting", "{locked}");
        }
    }

    #[test]
    fn stock_and_lcars_reject_foreign_or_stale_queue_cells() {
        for stock in [true, false] {
            let (mut app, clicked) = click_app(stock);
            Arc::make_mut(&mut app.world_mut().resource_mut::<HudFeed>().view).units[0].owner =
                PlayerId(2);
            click(&mut app, clicked, PointerButton::Primary);
            app.update();
            assert!(app.world().resource::<CommandQueue>().0.is_empty());

            Arc::make_mut(&mut app.world_mut().resource_mut::<HudFeed>().view).units[0].owner =
                PlayerId(1);
            app.world_mut().resource_mut::<StatusFeed>().production[0]
                .jobs
                .swap(0, 1);
            click(&mut app, clicked, PointerButton::Primary);
            app.update();
            assert!(app.world().resource::<CommandQueue>().0.is_empty());
        }
    }

    #[test]
    fn queue_uses_only_authored_stock_slots_and_preserves_overflow() {
        let mut cfg = GuiLayout {
            canvas: (1600, 1200),
            ..Default::default()
        };
        cfg.rects.insert(
            "infoBuildQueue_0".into(),
            Rect {
                x: 10,
                y: 10,
                w: 96,
                h: 96,
            },
        );
        cfg.rects.insert(
            "infoBuildQueue_1".into(),
            Rect {
                x: 110,
                y: 10,
                w: 0,
                h: 96,
            },
        );
        cfg.rects.insert(
            "infoProgressBar".into(),
            Rect {
                x: 10,
                y: 110,
                w: 200,
                h: 12,
            },
        );
        let layout = StockLayout::new(&cfg, Vec2::new(1600.0, 1200.0));
        let shape = stock_shape(EntityId(7), &queued(), &layout, &info(true), false, false);
        assert_eq!(shape.slots.len(), 1);
        assert_eq!(shape.queue.len(), 2); // caller renders the extra-count badge
        assert!(shape.progress.is_some());
        assert_eq!(shape.lcars_card, None);
    }

    #[test]
    fn absent_stock_slots_and_lcars_use_readable_fallback_cards() {
        let mut cfg = GuiLayout {
            canvas: (1600, 1200),
            ..Default::default()
        };
        cfg.panels.insert(
            "info".into(),
            Panel {
                name: "info".into(),
                area: Some(Rect {
                    x: 500,
                    y: 950,
                    w: 400,
                    h: 200,
                }),
                ..Default::default()
            },
        );
        let layout = StockLayout::new(&cfg, Vec2::new(1600.0, 1200.0));
        assert!(
            stock_shape(EntityId(7), &queued(), &layout, &info(true), false, false)
                .lcars_card
                .is_some()
        );
        let lcars = lcars_shape(
            EntityId(7),
            &queued(),
            &HudLayoutRes(super::super::layout::HudLayout::new(None, 16.0 / 9.0)),
            &info(true),
            &Theme::default(),
        );
        assert!(lcars.lcars_card.is_some());
    }

    #[test]
    fn missing_native_cargo_and_construction_bars_use_fallback_with_slots_present() {
        let mut cfg = GuiLayout {
            canvas: (1600, 1200),
            ..Default::default()
        };
        cfg.panels.insert(
            "info".into(),
            Panel {
                name: "info".into(),
                area: Some(Rect {
                    x: 500,
                    y: 950,
                    w: 400,
                    h: 200,
                }),
                ..Default::default()
            },
        );
        cfg.rects.insert(
            "infoBuildQueue_0".into(),
            Rect {
                x: 10,
                y: 10,
                w: 96,
                h: 96,
            },
        );
        let layout = StockLayout::new(&cfg, Vec2::new(1600.0, 1200.0));
        let mut status = queued();
        status.construction = Some(0.3);
        status.cargo = Some(super::super::status::CargoStatus {
            amount: Fixed::ZERO,
            capacity: Fixed::from_int(150),
            resource: None,
            carried: None,
            crew: false,
            fraction: 0.0,
        });
        let shape = stock_shape(EntityId(7), &status, &layout, &info(true), false, false);
        assert_eq!(shape.slots.len(), 1);
        assert!(shape.cargo_bar.is_none());
        assert!(shape.lcars_card.is_some());
    }

    #[test]
    fn active_queue_progress_falls_back_when_stock_has_slots_but_no_bar() {
        let mut cfg = GuiLayout {
            canvas: (1600, 1200),
            ..Default::default()
        };
        cfg.panels.insert(
            "info".into(),
            Panel {
                name: "info".into(),
                area: Some(Rect {
                    x: 500,
                    y: 950,
                    w: 400,
                    h: 200,
                }),
                ..Default::default()
            },
        );
        cfg.rects.insert(
            "infoBuildQueue_0".into(),
            Rect {
                x: 10,
                y: 10,
                w: 96,
                h: 96,
            },
        );
        let layout = StockLayout::new(&cfg, Vec2::new(1600.0, 1200.0));
        assert!(
            stock_shape(EntityId(7), &queued(), &layout, &info(true), false, false)
                .lcars_card
                .is_some()
        );
        cfg.rects.insert(
            "infoProgressBar".into(),
            Rect {
                x: 10,
                y: 110,
                w: 200,
                h: 12,
            },
        );
        let layout = StockLayout::new(&cfg, Vec2::new(1600.0, 1200.0));
        assert!(
            stock_shape(EntityId(7), &queued(), &layout, &info(true), false, false)
                .lcars_card
                .is_none()
        );
    }

    /// The Armada II family's cargo text stands in the captain's area in the resource's colour, and the bar has none;
    /// Armada I keeps STA64's own text in the bar, and so does a craft with a captain's name.
    #[test]
    fn the_games_cargo_text_takes_the_captains_area() {
        use bevy::ecs::system::RunSystemOnce;
        use sta_content::Profile;
        let mut cfg = GuiLayout { canvas: (1600, 1200), ..Default::default() };
        cfg.panels.insert("info".into(), Panel { area: Some(Rect { x: 20, y: 800, w: 800, h: 300 }), ..Default::default() });
        cfg.rects.insert("infoSingleDilithiumBarArea".into(), Rect { x: 100, y: 100, w: 400, h: 64 });
        cfg.rects.insert("infoSingleCaptainTextArea".into(), Rect { x: 100, y: 200, w: 400, h: 40 });
        for (profile, captain, own_area) in [
            (Profile::Sta2Classic, None, true), (Profile::Fo3, None, true), (Profile::FleetOps4, None, true),
            (Profile::Fo4, None, true), (Profile::Fo4, Some("Ada"), false), (Profile::Sta1Classic, None, false),
        ] {
            let db = sta_content::ContentDb::builder().profile(profile).features(profile.features()).build().unwrap();
            let feed = HudFeed { content: Some(std::sync::Arc::new(db)), ..Default::default() };
            let layout = StockLayout::new(&cfg, Vec2::new(1600.0, 1200.0));
            let status = SelectedStatus {
                cargo: Some(status::CargoStatus {
                    amount: Fixed::from_int(50), capacity: Fixed::from_int(100), resource: Some(2), carried: Some(2), crew: false, fraction: 0.5,
                }),
                ..Default::default()
            };
            let mut selected = info(false);
            if let Info::Single(single) = &mut selected { single.captain = captain.map(str::to_owned); }
            let shape = stock_shape(EntityId(7), &status, &layout, &selected, false, cargo_label::written(profile));
            let metal = stock::resource_colour(&layout, 4, Color::BLACK);
            let mut world = World::new();
            let root = world.spawn_empty().id();
            world.run_system_once(move |mut commands: Commands| {
                draw_stock(&mut commands, root, &feed, &status, &shape, &layout, &Theme::default(), &selected);
            }).unwrap();
            let texts: Vec<_> = world.query::<(&LiveValue, &SpriteText)>().iter(&world).map(|(live, text)| (*live, text.text.clone(), text.color)).collect();
            let [(live, text, colour)] = &texts[..] else { panic!("{profile:?}: {} texts", texts.len()) };
            let own = profile == Profile::Sta1Classic;
            assert_eq!(matches!(live, LiveValue::CargoAmount), own, "{profile:?}");
            assert_eq!(text, if own { "METAL 50/100" } else { "Metal: 50" }, "{profile:?}");
            assert_eq!(*colour == metal, own_area, "{profile:?} {captain:?}");
        }
    }

    /// The Armada II family colours the bar and the text from one palette, whatever the sheet's bar keys say; Armada I
    /// reads its bar key.
    #[test]
    fn the_familys_cargo_bar_has_the_colour_of_its_text() {
        use sta_content::Profile;
        let mut cfg = GuiLayout { canvas: (1600, 1200), ..Default::default() };
        cfg.colours.insert("infoSingleDilithiumBarColor".into(), sta_content::gui_cfg::Colour { r: 0.0, g: 0.25, b: 0.75, a: 1.0 });
        let layout = StockLayout::new(&cfg, Vec2::new(1600.0, 1200.0));
        let theme = Theme::default();
        let hold = |resource, carried, crew| status::CargoStatus {
            amount: Fixed::ONE, capacity: Fixed::from_int(2), resource, carried, crew, fraction: 0.5,
        };
        for profile in Profile::ALL {
            let family = cargo_label::written(profile);
            let colour = |cargo| cargo_colour(&layout, &cargo, family, &theme);
            if family {
                for slot in 0..4u8 {
                    assert_eq!(colour(hold(Some(slot), Some(slot), false)), stock::resource_colour(&layout, usize::from(slot) + 2, Color::BLACK), "{profile:?} {slot}");
                }
                assert_eq!(colour(hold(None, None, true)), stock::resource_colour(&layout, 0, Color::BLACK), "{profile:?}: crew");
                assert_eq!(colour(hold(None, Some(2), false)), stock::resource_colour(&layout, 4, Color::BLACK), "{profile:?}: last carried");
                assert_eq!(colour(hold(None, None, false)), Color::srgb(1.0, 0.5, 0.5), "{profile:?}: no resource");
            } else {
                assert_eq!(Some(colour(hold(Some(0), Some(0), false))), layout.colour("infoSingleDilithiumBarColor"), "{profile:?}");
            }
        }
    }

    /// A sheet with the captain's area but no cargo bar shows the hold once: the game's text there, else STA64's card.
    #[test]
    fn a_sheet_without_a_cargo_bar_shows_the_hold_once() {
        use bevy::ecs::system::RunSystemOnce;
        use sta_content::Profile;
        let mut cfg = GuiLayout { canvas: (1600, 1200), ..Default::default() };
        cfg.panels.insert("info".into(), Panel { area: Some(Rect { x: 20, y: 800, w: 800, h: 300 }), ..Default::default() });
        cfg.rects.insert("infoSingleCaptainTextArea".into(), Rect { x: 100, y: 200, w: 400, h: 40 });
        for (profile, captain, label) in [
            (Profile::Sta2Classic, None, true), (Profile::Fo3, None, true), (Profile::FleetOps4, None, true), (Profile::Fo4, None, true),
            (Profile::Fo4, Some("Ada"), false), (Profile::Sta1Classic, None, false), (Profile::Native, None, false),
        ] {
            let db = sta_content::ContentDb::builder().profile(profile).features(profile.features()).build().unwrap();
            let feed = HudFeed { content: Some(std::sync::Arc::new(db)), ..Default::default() };
            let layout = StockLayout::new(&cfg, Vec2::new(1600.0, 1200.0));
            let status = SelectedStatus {
                cargo: Some(status::CargoStatus {
                    amount: Fixed::from_int(50), capacity: Fixed::from_int(100), resource: None, carried: None, crew: true, fraction: 0.5,
                }),
                ..Default::default()
            };
            let mut selected = info(false);
            if let Info::Single(single) = &mut selected { single.captain = captain.map(str::to_owned); }
            let shape = stock_shape(EntityId(7), &status, &layout, &selected, false, cargo_label::written(profile));
            assert_eq!(shape.lcars_card.is_none(), label, "{profile:?} {captain:?}");
            let crew = stock::resource_colour(&layout, 0, Color::BLACK);
            let mut world = World::new();
            let root = world.spawn_empty().id();
            world.run_system_once(move |mut commands: Commands| {
                draw_stock(&mut commands, root, &feed, &status, &shape, &layout, &Theme::default(), &selected);
            }).unwrap();
            let texts: Vec<_> = world.query::<(&LiveValue, &SpriteText)>().iter(&world)
                .filter(|(live, _)| matches!(live, LiveValue::CargoAmount | LiveValue::CargoLabel))
                .map(|(live, text)| (matches!(live, LiveValue::CargoLabel), text.color)).collect();
            let [(own_text, colour)] = texts[..] else { panic!("{profile:?} {captain:?}: {} texts", texts.len()) };
            assert_eq!(own_text, label, "{profile:?} {captain:?}");
            assert!(!label || colour == crew, "{profile:?}: the crew readout's colour");
        }
    }

    #[test]
    fn thin_native_cargo_bar_keeps_its_fill_without_overflowing_text() {
        use bevy::ecs::system::RunSystemOnce;
        for (height, expect_label) in [(12, false), (64, true)] {
            let mut cfg = GuiLayout {
                canvas: (1600, 1200),
                ..Default::default()
            };
            cfg.panels.insert(
                "info".into(),
                Panel {
                    area: Some(Rect {
                        x: 20,
                        y: 800,
                        w: 800,
                        h: 300,
                    }),
                    ..Default::default()
                },
            );
            cfg.rects.insert(
                "infoSingleDilithiumBarArea".into(),
                Rect {
                    x: 100,
                    y: 100,
                    w: 400,
                    h: height,
                },
            );
            let layout = StockLayout::new(&cfg, Vec2::new(1600.0, 1200.0));
            let status = SelectedStatus {
                cargo: Some(status::CargoStatus {
                    amount: Fixed::from_int(50),
                    capacity: Fixed::from_int(100),
                    resource: Some(0),
                    carried: Some(0),
                    crew: false,
                    fraction: 0.5,
                }),
                ..Default::default()
            };
            let selected = info(false);
            let shape = stock_shape(EntityId(7), &status, &layout, &selected, false, false);
            let mut world = World::new();
            let root = world.spawn_empty().id();
            world
                .run_system_once(move |mut commands: Commands| {
                    draw_stock(
                        &mut commands,
                        root,
                        &HudFeed::default(),
                        &status,
                        &shape,
                        &layout,
                        &Theme::default(),
                        &selected,
                    );
                })
                .unwrap();
            let mut values = world.query::<(Entity, &LiveValue)>();
            let values: Vec<_> = values
                .iter(&world)
                .map(|(entity, value)| (entity, *value))
                .collect();
            assert_eq!(
                values
                    .iter()
                    .filter(|(_, value)| matches!(value, LiveValue::Cargo(_)))
                    .count(),
                1
            );
            let labels: Vec<_> = values
                .iter()
                .filter(|(_, value)| matches!(value, LiveValue::CargoAmount))
                .collect();
            assert_eq!(labels.len(), usize::from(expect_label));
            if let Some((entity, _)) = labels.first() {
                let parent = world.get::<ChildOf>(*entity).unwrap().parent();
                assert_eq!(
                    world.get::<Node>(parent).unwrap().overflow,
                    Overflow::clip()
                );
            }
        }
    }

    #[test]
    fn stock_queue_draws_authored_background_five_wireframes_and_native_progress_art() {
        use bevy::ecs::system::RunSystemOnce;

        let mut cfg = GuiLayout {
            canvas: (1600, 1200),
            ..Default::default()
        };
        cfg.rects.insert(
            "infoBuildQueue_0".into(),
            Rect {
                x: 10,
                y: 20,
                w: 96,
                h: 96,
            },
        );
        cfg.rects.insert(
            "infoProgressBar".into(),
            Rect {
                x: 10,
                y: 120,
                w: 200,
                h: 12,
            },
        );
        cfg.names
            .insert("infoBuildQueueSlot_0".into(), "slot_background".into());
        cfg.names.insert(
            "infoSingleConstructionBar".into(),
            "custom_build_bar".into(),
        );
        let layout = StockLayout::new(&cfg, Vec2::new(1600.0, 1200.0));
        let mut status = queued();
        status.queue.truncate(1);
        let selected = info(true);
        let shape = stock_shape(EntityId(7), &status, &layout, &selected, false, false);
        let slot_rect = shape.slots[0].1;
        let progress_rect = shape.progress.unwrap();
        let mut world = World::new();
        let root = world.spawn_empty().id();
        world
            .run_system_once(move |mut commands: Commands| {
                draw_stock(
                    &mut commands,
                    root,
                    &HudFeed::default(),
                    &status,
                    &shape,
                    &layout,
                    &Theme::default(),
                    &selected,
                );
            })
            .unwrap();

        let mut images = world.query::<(&GuiImage, &Node)>();
        let images: Vec<_> = images.iter(&world).collect();
        assert_eq!(images.len(), 7); // slot, five layers, progress
        assert!(
            images
                .iter()
                .any(|(image, _)| image.names == ["slot_background"])
        );
        for layer in 1..=5 {
            let name = format!("shipw{layer}");
            let (_, node) = images
                .iter()
                .find(|(image, _)| image.names[0] == name)
                .unwrap();
            assert_eq!(node.left, Val::Px(slot_rect.x));
            assert_eq!(node.top, Val::Px(slot_rect.y));
            assert_eq!(node.width, Val::Px(slot_rect.w));
            assert_eq!(node.height, Val::Px(slot_rect.h));
        }
        assert!(
            images
                .iter()
                .any(|(image, _)| image.names == ["custom_build_bar"])
        );
        assert!(
            images
                .iter()
                .all(|(image, _)| image.names.iter().all(|name| !name.starts_with("b_")))
        );
        let mut clips = world.query::<(&LiveValue, &Node)>();
        let clips: Vec<_> = clips.iter(&world).collect();
        assert!(clips.iter().any(|(value, node)| matches!(value, LiveValue::QueueProgress(0, width) if *width == progress_rect.w) && node.width == Val::Px(progress_rect.w * 0.5)));
        let mut labels = world.query::<&SpriteText>();
        assert_eq!(labels.iter(&world).count(), 0);
    }

    #[test]
    fn native_construction_meter_keeps_disabled_sprite_when_idle_and_clips_working_fill() {
        use bevy::ecs::system::RunSystemOnce;

        let mut cfg = GuiLayout::default();
        cfg.names.insert(
            "infoSingleConstructionBar".into(),
            "custom_build_bar".into(),
        );
        let r = R::new(442.0, 280.0, 396.0, 12.0);
        for progress in [None, Some(0.5)] {
            let layout = StockLayout::new(&cfg, Vec2::new(1600.0, 1200.0));
            let mut world = World::new();
            let root = world.spawn_empty().id();
            let theme = Theme::default();
            world
                .run_system_once(move |mut commands: Commands| {
                    native_construction_bar(&mut commands, root, r, progress, &layout, &theme);
                })
                .unwrap();

            let mut images = world.query::<(&GuiImage, &Node)>();
            let images: Vec<_> = images.iter(&world).collect();
            assert_eq!(images.len(), if progress.is_some() { 2 } else { 1 });
            assert!(
                images
                    .iter()
                    .all(|(image, _)| image.names == ["custom_build_bar"])
            );
            let mut live = world.query::<(&LiveValue, &Node)>();
            let clips: Vec<_> = live.iter(&world).collect();
            assert_eq!(clips.len(), usize::from(progress.is_some()));
            if let Some((value, node)) = clips.first() {
                assert!(matches!(value, LiveValue::QueueProgress(0, width) if *width == r.w));
                assert_eq!(node.width, Val::Px(r.w * 0.5));
            }
        }
    }

    /// Armada II's layouts carry both keys with different places; the game reads the shorter one.
    #[test]
    fn a_station_being_built_has_its_bar_in_the_construction_area() {
        use bevy::ecs::system::RunSystemOnce;
        use crate::shared::ui_profile::UiProfile;

        let mut cfg = GuiLayout::default();
        cfg.rects.insert("infoSingleConstructionArea".into(), Rect { x: 386, y: 158, w: 340, h: 20 });
        cfg.rects.insert("infoSingleConstructionBarArea".into(), Rect { x: 115, y: 243, w: 120, h: 13 });
        for (profile, drawn) in [(UiProfile::Armada2, true), (UiProfile::FleetOps, true), (UiProfile::Armada1, false)] {
            let layout = StockLayout::new(&cfg, Vec2::new(1600.0, 1200.0)).with_info_profile(profile);
            let origin = layout.info_origin(1);
            let key = if drawn { "infoSingleConstructionArea" } else { "infoSingleConstructionBarArea" };
            assert_eq!(layout.construction_bar(origin), layout.at(origin, key), "{profile:?}");
            let status = SelectedStatus { construction: Some(0.5), ..Default::default() };
            let selected = info(false);
            let shape = stock_shape(EntityId(7), &status, &layout, &selected, false, false);
            let mut world = World::new();
            let root = world.spawn_empty().id();
            world.run_system_once(move |mut commands: Commands| {
                draw_stock(&mut commands, root, &HudFeed::default(), &status, &shape, &layout, &Theme::default(), &selected);
            }).unwrap();
            // Armada I's card draws its own bar (`stock::a1::info`).
            assert_eq!(world.query::<&LiveValue>().iter(&world).filter(|v| matches!(v, LiveValue::Construction(_))).count(), usize::from(drawn), "{profile:?}");
        }
    }

    #[test]
    fn construction_rig_renders_the_medium_meter_when_idle_and_welding() {
        use bevy::ecs::system::RunSystemOnce;

        let mut cfg = GuiLayout::default();
        cfg.rects.insert("infoSingleConstructionArea".into(), Rect {
            x: 386, y: 158, w: 340, h: 20,
        });
        cfg.rects.insert("infoSingleConstructionBarArea".into(), Rect {
            x: 115, y: 243, w: 120, h: 13,
        });
        let layout = StockLayout::new(&cfg, Vec2::new(1600.0, 1200.0))
            .with_info_profile(crate::shared::ui_profile::UiProfile::Armada2);
        let selected = info(false);
        let expected = layout.at(layout.info_origin(1), "infoSingleConstructionArea").unwrap();
        let mut welding = queued().queue.remove(0);
        welding.queue_id = None;
        for queue in [Vec::new(), vec![welding]] {
            let working = !queue.is_empty();
            let status = SelectedStatus { construction_rig: true, queue, ..Default::default() };
            let shape = stock_shape(EntityId(7), &status, &layout, &selected, false, false);
            assert_eq!(shape.progress, Some(expected));
            assert!(shape.native_construction_meter);
            assert!(shape.slots.is_empty() && shape.lcars_card.is_none());

            let mut world = World::new();
            let root = world.spawn_empty().id();
            let layout = layout.clone();
            let selected = selected.clone();
            world.run_system_once(move |mut commands: Commands| {
                draw_stock(&mut commands, root, &HudFeed::default(), &status,
                    &shape, &layout, &Theme::default(), &selected);
            }).unwrap();
            assert!(world.query::<(&GuiImage, &Node)>().iter(&world).any(|(image, node)|
                image.names == ["large_construction_bar"] && node.left == Val::Px(expected.x)
                    && node.top == Val::Px(expected.y) && image.color == Color::srgb(0.3, 0.3, 0.3)));
            assert_eq!(world.query::<(&LiveValue, &Node)>().iter(&world).any(|(value, node)|
                matches!(value, LiveValue::QueueProgress(0, _))
                    && node.width == Val::Px(expected.w * 0.5)), working);
        }
    }

    #[test]
    fn a_compact_rig_keeps_site_progress_inline_when_the_meter_area_is_omitted() {
        let mut cfg = GuiLayout::default();
        cfg.panels.insert("info".into(), Panel {
            area: Some(Rect { x: 400, y: 1000, w: 800, h: 200 }),
            ..Default::default()
        });
        cfg.rects.insert("infoSingleCaptainTextArea".into(), Rect {
            x: 386, y: 130, w: 340, h: 20,
        });
        cfg.rects.insert("infoBuildQueue_0".into(), Rect {
            x: 342, y: 76, w: 96, h: 96,
        });
        let layout = StockLayout::new(&cfg, Vec2::new(1600.0, 1200.0))
            .with_info_profile(crate::shared::ui_profile::UiProfile::FleetOps);
        let mut status = queued();
        status.queue.truncate(1);
        status.construction_rig = true;
        status.queue[0].queue_id = None;
        let shape = stock_shape(EntityId(7), &status, &layout, &info(false), false, false);
        assert_eq!(shape.progress, Some(R::new(786.0, 1150.0, 340.0, 20.0)));
        assert!(shape.native_construction_meter);
        assert!(shape.slots.is_empty() && shape.lcars_card.is_none());

        // A rig capable of producing a real queued unit keeps its queue slot.
        status.queue[0].queue_id = Some(BuildQueueId(1));
        let shape = stock_shape(EntityId(7), &status, &layout, &info(false), false, false);
        assert!(!shape.native_construction_meter);
        assert_eq!(shape.slots.len(), 1);
    }

    #[test]
    fn fallback_queue_uses_bounded_grid_with_live_cell_progress() {
        use bevy::ecs::system::RunSystemOnce;

        let mut status = queued();
        let second = status.queue[1].clone();
        status.queue.extend((0..8).map(|_| second.clone()));
        let card = R::new(100.0, 200.0, 400.0, queue_card_height(400.0, 10, 0));
        let (cols, cell, rows) = queue_grid(card.w, status.queue.len());
        assert_eq!((cols, cell, rows), (5, 64.0, 2));
        assert_eq!(card.h, 162.0);
        let shape = Shape {
            selected: EntityId(7),
            stock: false,
            native_construction_meter: false,
            queue: Vec::new(),
            cargo: false,
            cargo_resource: None,
            cargo_carried: None,
            cargo_crew: false,
            construction: false,
            slots: Vec::new(),
            speed_queue: false,
            progress: None,
            cargo_bar: None,
            cargo_label: None,
            lcars_card: Some(card),
        };
        let mut world = World::new();
        let root = world.spawn_empty().id();
        world
            .run_system_once(move |mut commands: Commands| {
                draw_lcars(
                    &mut commands,
                    root,
                    &HudFeed::default(),
                    &status,
                    &shape,
                    &Theme::default(),
                );
            })
            .unwrap();
        let mut images = world.query::<(&GuiImage, &Node)>();
        let images: Vec<_> = images.iter(&world).collect();
        assert_eq!(images.len(), 5); // only the modeled first job has five layers
        let (_, first) = images
            .iter()
            .find(|(image, _)| image.names[0] == "shipw1")
            .unwrap();
        assert_eq!(first.left, Val::Px(108.0));
        assert_eq!(first.top, Val::Px(205.0));
        assert_eq!(first.width, Val::Px(64.0));
        let mut clips = world.query::<(&LiveValue, &Node)>();
        assert!(clips.iter(&world).any(
            |(value, node)| matches!(value, LiveValue::QueueProgress(0, width) if *width == 64.0)
                && node.width == Val::Px(32.0)
        ));
        let mut labels = world.query::<&SpriteText>();
        assert_eq!(labels.iter(&world).count(), 0);
    }

    #[test]
    fn mod_model_change_invalidates_queue_art_shape() {
        let cfg = GuiLayout {
            canvas: (1600, 1200),
            ..Default::default()
        };
        let layout = StockLayout::new(&cfg, Vec2::new(1600.0, 1200.0));
        let before = queued();
        let mut after = before.clone();
        after.queue[0].model = Some("models/replacement.sod".into());
        assert_ne!(
            stock_shape(EntityId(7), &before, &layout, &info(true), false, false),
            stock_shape(EntityId(7), &after, &layout, &info(true), false, false)
        );
    }

    #[test]
    fn headless_overlay_resets_on_selection_fog_and_theme_changes() {
        use sta_sim::view::UnitFlags;
        use sta_sim::{ContentKey, PlayerId, UnitView, Vec3, WorldView};
        use std::sync::Arc;

        let own = UnitView {
            id: EntityId(7),
            def: ContentKey::NONE,
            owner: PlayerId(1),
            pos: Vec3::ZERO,
            heading: (Fixed::ZERO, Fixed::ONE),
            speed: Fixed::ZERO,
            hull: [Fixed::ONE, Fixed::ONE],
            shields: [[Fixed::ZERO; 2]; 4],
            flags: UnitFlags::SELECTABLE,
            progress: None,
            crew: None,
            energy: None,
            autonomy: None,
        };
        let mut enemy = own.clone();
        enemy.id = EntityId(8);
        enemy.owner = PlayerId(2);
        enemy.progress = Some(Fixed::from_f64(0.4));
        fn roots(app: &mut App) -> Vec<Entity> {
            let world = app.world_mut();
            let mut query = world.query_filtered::<Entity, With<StatusRoot>>();
            query.iter(world).collect()
        }
        let mut app = App::new();
        app.insert_resource(HudFeed {
            view: Arc::new(WorldView {
                units: vec![own, enemy],
                ..Default::default()
            }),
            player: PlayerId(1),
            selected: vec![EntityId(7)],
            content: None,
            production: Vec::new(),
            names: Default::default(),
            texts: Default::default(),
            weapon_waits: Vec::new(),
        });
        app.insert_resource(StatusFeed {
            cargo: vec![sta_sim::economy::view::CargoView {
                entity: EntityId(7),
                amount: Fixed::ZERO,
                capacity: Fixed::from_int(150),
                resource: None,
                carried: None,
                crew: false,
            }],
            ..Default::default()
        });
        app.insert_resource(HudConfig::default());
        app.insert_resource(HudLayoutRes(super::super::layout::HudLayout::new(
            None,
            16.0 / 9.0,
        )));
        app.insert_resource(Theme::default());
        app.insert_resource(stock::StockState::default());
        app.insert_resource(StatusUiState::default());
        app.world_mut().spawn((HudRoot, Node::default()));
        app.add_systems(Update, refresh);
        app.update();
        let first = roots(&mut app)[0];
        app.world_mut().resource_mut::<Theme>().accent = Color::WHITE;
        app.update();
        let second = roots(&mut app)[0];
        assert_ne!(first, second);
        app.world_mut().resource_mut::<HudFeed>().selected = vec![EntityId(7), EntityId(8)];
        app.update();
        assert!(roots(&mut app).is_empty());
        app.world_mut().resource_mut::<HudFeed>().selected = vec![EntityId(8)];
        app.update();
        assert_eq!(roots(&mut app).len(), 1);
        let mut hidden = (*app.world().resource::<HudFeed>().view).clone();
        hidden.visibility = vec![(PlayerId(1), vec![EntityId(7)])];
        app.world_mut().resource_mut::<HudFeed>().view = Arc::new(hidden);
        app.update();
        assert!(roots(&mut app).is_empty());

        app.world_mut().resource_mut::<HudFeed>().selected = vec![EntityId(7)];
        app.update();
        assert_eq!(roots(&mut app).len(), 1);
        app.world_mut().resource_mut::<HudConfig>().gui = Some(GuiLayout::default());
        app.insert_resource(crate::shared::ui_profile::UiProfile::FleetOps);
        app.update();
        assert!(roots(&mut app).is_empty());
        assert!(
            app.world()
                .resource::<StatusUiState>()
                .fallback_card()
                .is_none()
        );
    }
}
