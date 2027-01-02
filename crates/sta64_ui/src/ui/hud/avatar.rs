//! Fleet Ops opens a local choice dialog for an owned craft. Its command info bar
//! loads its CFG and walks the craft's weapons in order, filling up to five special
//! buttons (read from the executable, static).

use bevy::{picking::Pickable, prelude::*};
use sta_content::{ContentDb, UnitDef, WeaponDef};
use sta_sim::specials::specials_of;
use sta_sim::view::UnitFlags;
use sta_sim::{
    ContentKey, EntityId, Fixed, Tick,
    command::{CommandKind, Order, Target},
};

use super::{
    HudFeed,
    layout::R,
    model::finished,
    panels::HudRoot,
    stock::{StockState, layout::StockLayout},
};
use crate::shared::local_player::LocalPlayer;
use crate::sim_link::CommandQueue;
use crate::ui::{notices::Tooltip, theme::{ButtonClicked, Theme, label}};
use crate::render::gui_sprites::{GuiButton, GuiButtonLabel};
use crate::shared::{i18n::tr, widgets::{UiButton, WidgetState}};

#[derive(Component)]
pub(super) struct Dialog;

#[derive(Component, Clone, Copy)]
pub(super) struct Portrait {
    starter: EntityId,
    slot: u8,
    weapon: ContentKey,
}

#[derive(Resource, Default)]
pub(crate) struct ChoiceState {
    current: Option<(EntityId, ContentKey)>,
    geometry: Option<Geometry>,
    submitted: Option<Tick>,
}

impl ChoiceState {
    pub(super) fn is_open(&self) -> bool {
        self.current.is_some()
    }
}

pub(crate) fn closed(state: Option<Res<ChoiceState>>) -> bool {
    state.is_none_or(|s| !s.is_open())
}

#[derive(Clone, Copy, PartialEq)]
struct Geometry {
    panel: R,
    first: R,
    stride: f32,
}

fn authored_geometry(layout: &StockLayout) -> Option<Geometry> {
    let panel = layout.panel("CommandInfoBar")?;
    let origin = Vec2::new(panel.x, panel.y);
    let first = layout.at(origin, "CommandInfoBarButtonRect")?;
    let stride = layout
        .number("CommandInfoBarButtonDistance")
        .map_or(first.w, |n| n as f32 * layout.scale_x);
    Some(Geometry {
        panel,
        first,
        stride,
    })
}

/// `showChoiceDialog`: only the Fleet Operations hooks read it (read from the hooks, static);
/// Armada I, stock Armada II and Native ignore it.
fn shows_choice_dialog(db: &ContentDb, def: &UnitDef) -> bool {
    db.profile().has_fo_hook() && def.raw.bool("showChoiceDialog").unwrap_or(false)
}

/// Whether the unit's special `slot` is a button of its choice dialog (so the palette leaves it out).
pub(super) fn choice_weapon(db: &ContentDb, def: &UnitDef, view: &sta_sim::WorldView, id: EntityId, slot: usize) -> bool {
    shows_choice_dialog(db, def) && choices(db, def, view, id).iter().any(|(s, _)| usize::from(*s) == slot)
}

/// The dialog's buttons: the first five entries of the craft's special-weapon list, in entry order (the hooks
/// fill the bar from the craft's special-weapon buttons, read from the hooks, static;
/// [`super::commands::special_list`]).
fn choices<'a>(db: &'a ContentDb, def: &'a UnitDef, view: &sta_sim::WorldView, id: EntityId) -> Vec<(u8, &'a WeaponDef)> {
    if !shows_choice_dialog(db, def) {
        return Vec::new();
    }
    let Some(entries) = super::commands::special_list(db, def, view, id) else { return Vec::new() };
    let mut listed: Vec<(usize, u8, &WeaponDef)> = specials_of(db, def)
        .enumerate()
        .filter_map(|(slot, (_, weapon))| Some((entries.get(slot).copied().flatten()?, u8::try_from(slot).ok()?, weapon)))
        .collect();
    listed.sort_by_key(|(entry, _, _)| *entry);
    listed.into_iter().take(CHOICE_BUTTONS).map(|(_, slot, weapon)| (slot, weapon)).collect()
}

/// Buttons the command info bar holds (read from the hooks, static).
const CHOICE_BUTTONS: usize = 5;

fn starter(feed: &HudFeed) -> Option<(EntityId, ContentKey)> {
    let db = feed.content.as_deref()?;
    feed.view.units.iter().find_map(|unit| {
        if unit.owner != feed.player
            || unit.hull[0] <= Fixed::ZERO
            || unit.flags.contains(UnitFlags::DYING)
            || !finished(unit)
        {
            return None;
        }
        let def = db.unit(unit.def)?;
        shows_choice_dialog(db, def).then_some(())?;
        (!choices(db, def, &feed.view, unit.id).is_empty()).then_some((unit.id, unit.def))
    })
}

#[allow(clippy::too_many_arguments)] // Bevy injects the current match and UI state.
pub(super) fn refresh(
    mut commands: Commands,
    root: Query<Entity, With<HudRoot>>,
    dialogs: Query<Entity, With<Dialog>>,
    feed: Res<HudFeed>,
    local: Option<Res<LocalPlayer>>,
    theme: Res<Theme>,
    stock: Option<Res<StockState>>,
    scene: Option<Res<crate::shared::run::MenuSceneOpen>>,
    (menu, window): (Option<Res<crate::shared::run::InGameMenu>>, Option<Res<crate::shared::run::MissionWindow>>),
    cine: Option<Res<crate::shared::run::CineractiveState>>,
    mut state: ResMut<ChoiceState>,
) {
    let available = local.and_then(|local| local.0) == Some(feed.player)
        && scene.is_none()
        && crate::shared::run::menu_closed(menu, window)
        && !crate::shared::run::cutscene_running(cine);
    let next = if available && root.single().is_ok() {
        starter(&feed)
    } else {
        None
    };
    let layout = stock.as_ref().and_then(|stock| stock.layout.as_ref());
    let geometry = next.and(layout.and_then(authored_geometry));
    if state.current == next
        && state.geometry == geometry
        && (next.is_none() || !dialogs.is_empty())
    {
        return;
    }
    state.geometry = geometry;
    if state.current != next {
        state.current = next;
        state.submitted = None;
    }
    for dialog in &dialogs {
        commands.entity(dialog).despawn();
    }
    let (Some((starter, def)), Some(db), Ok(root)) = (next, feed.content.as_deref(), root.single())
    else {
        return;
    };
    let Some(def) = db.unit(def) else { return };
    let dialog = commands
        .spawn((
            Dialog,
            ChildOf(root),
            GlobalZIndex(20),
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.35)),
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(16.0),
                ..default()
            },
        ))
        .id();
    let parent = if let (Some(geometry), Some(layout)) = (geometry, layout) {
        for piece in layout.pieces("CommandInfoBarBackgroundPanel") {
            let r = piece.rect;
            commands.spawn((
                super::stock::node(R::new(
                    geometry.panel.x + r.x,
                    geometry.panel.y + r.y,
                    r.w,
                    r.h,
                )),
                crate::render::gui_sprites::GuiImage::new(piece.name).with_frame(piece.frame),
                Pickable::IGNORE,
                ChildOf(dialog),
            ));
        }
        dialog
    } else {
        commands.spawn((
            label(&theme, &tr("Choose an avatar")),
            Pickable::IGNORE,
            ChildOf(dialog),
        ));
        commands
            .spawn((
                Node {
                    max_width: Val::Percent(90.0),
                    flex_wrap: FlexWrap::Wrap,
                    justify_content: JustifyContent::Center,
                    column_gap: Val::Px(18.0),
                    row_gap: Val::Px(18.0),
                    ..default()
                },
                Pickable::IGNORE,
                ChildOf(dialog),
            ))
            .id()
    };
    for (index, (slot, weapon)) in choices(db, def, &feed.view, starter).into_iter().enumerate() {
        let caption = caption(weapon);
        let mut tip = Tooltip::new(caption);
        // The weapon class reads `verboseTooltip` only; `verbose` is a command definition's key.
        if let Some(verbose) = weapon.raw.quoted("verboseTooltip") {
            tip = tip.verbose(verbose);
        }
        let node = if let Some(geometry) = geometry {
            let mut r = geometry.first;
            r.x = (r.x + geometry.stride * index as f32).round();
            super::stock::node(r)
        } else {
            Node {
                width: Val::Px(256.0),
                height: Val::Px(256.0),
                ..default()
            }
        };
        commands
            .spawn((
                Portrait {
                    starter,
                    slot,
                    weapon: weapon.key,
                },
                UiButton,
                WidgetState::Normal,
                GuiButton {
                    names: vec![format!("b_{}", weapon.odf)],
                    keep_label: false,
                },
                tip,
                BackgroundColor(theme.button),
                Node {
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    ..node
                },
                ChildOf(parent),
            ))
            .with_child((GuiButtonLabel, Pickable::IGNORE, label(&theme, caption)));
    }
}

/// A choice's name: `tooltip`, else `wpnName`, as on the ship's card (`stock::effect_bar::weapon_tooltip`), else the
/// weapon's file name (ours).
fn caption(weapon: &WeaponDef) -> &str {
    let named = |key: &str| weapon.raw.quoted(key).filter(|value| !value.trim().is_empty());
    named("tooltip").or_else(|| named("wpnName")).unwrap_or(&weapon.odf)
}

pub(super) fn press(
    mut clicks: MessageReader<ButtonClicked>,
    portraits: Query<&Portrait>,
    feed: Res<HudFeed>,
    mut state: ResMut<ChoiceState>,
    mut queue: ResMut<CommandQueue>,
    cheat: Option<Res<crate::shared::text_entry::CheatInput>>,
) {
    let selected = clicks
        .read()
        .find_map(|ButtonClicked(entity)| portraits.get(*entity).ok());
    clicks.clear();
    let Some(&Portrait {
        starter,
        slot,
        weapon,
    }) = selected
    else {
        return;
    };
    let Some((source, def)) = state.current else {
        return;
    };
    if starter != source
        || state.submitted == Some(feed.view.tick)
        || cheat.is_some_and(|c| c.open || c.blocked_this_frame)
    {
        return;
    }
    let valid = feed.content.as_deref().is_some_and(|db| {
        db.unit(def)
            .is_some_and(|def| choices(db, def, &feed.view, starter).iter().any(|(s, w)| *s == slot && w.key == weapon))
    });
    if valid {
        queue.0.push(CommandKind::Order(Order::Special {
            units: vec![starter],
            slot,
            target: Target::None,
        }));
        state.submitted = Some(feed.view.tick);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sta_sim::setup::{Control, GameOptions, GameSetup, PlayerSetup};
    use sta_sim::{PlayerId, Sim, TeamId, Vec3, WorldSource, command::Command};
    use std::sync::Arc;

    /// `showChoiceDialog` counts only where a Fleet Operations hook runs (invented names).
    #[test]
    fn the_choice_dialog_key_counts_only_under_a_fleet_operations_hook() {
        use sta_content::Profile;
        let mut unit = UnitDef::new("starter", "starbase");
        unit.raw = Arc::new(sta_odf::resolve("starter", &mut |_| Some("showChoiceDialog = 1\n".into())).unwrap());
        for profile in Profile::ALL {
            let db = ContentDb::builder().profile(profile).unit(unit.clone()).build().unwrap();
            let def = db.unit(db.key("starter").unwrap()).unwrap();
            assert_eq!(shows_choice_dialog(&db, def), profile.has_fo_hook(), "{profile:?}");
        }
    }

    #[test]
    fn a_choice_is_named_by_its_tooltip_then_its_weapon_name_then_its_file() {
        let named = |odf: &str| {
            let mut weapon = WeaponDef::new("choice_a", "myotron", sta_content::WeaponKind::Projectile);
            weapon.raw = Arc::new(sta_odf::resolve("choice_a", &mut |_| Some(odf.to_owned())).unwrap());
            caption(&weapon).to_owned()
        };
        assert_eq!(named("tooltip = \"First\"\nwpnName = \"Second\"\n"), "First");
        assert_eq!(named("wpnName = \"Second\"\n"), "Second");
        assert_eq!(named("buttonSlot = 1\n"), "choice_a");
    }

    /// The dialog holds the craft's special-weapon list entries, in entry order, whatever their class
    /// (invented names).
    #[test]
    fn the_choice_dialog_holds_the_special_list_in_entry_order() {
        use sta_content::{A2Effect, A2SpecialDef, A2Target, Profile, WeaponKind, def::{DefRef, Hardpoint}};
        let mut build = ContentDb::builder().profile(Profile::Fo4).features(Profile::Fo4.features());
        let mut unit = UnitDef::new("starter", "starbase");
        unit.raw = Arc::new(sta_odf::resolve("starter", &mut |_| Some("showChoiceDialog = 1\n".into())).unwrap());
        for (index, slot) in [2, 1, 0].into_iter().enumerate() {
            let name = format!("choice_{index}");
            let mut weapon = WeaponDef::new(&name, "myotron", WeaponKind::Projectile);
            weapon.a2_special = Some(A2SpecialDef {
                target: A2Target::Immediate, effect: A2Effect::RestoreShields(Fixed::ONE),
                duration: 0, flight: 0, max_targets: 1, hit_condition: 0, projectile: false,
            });
            weapon.raw = Arc::new(sta_odf::resolve(&name, &mut |_| Some(format!("buttonSlot = {slot}\n"))).unwrap());
            weapon.base.special = Some(true);
            unit.hardpoints.push(Hardpoint { weapon: DefRef::new(&name), node: String::new(), arc: None });
            build = build.weapon(weapon);
        }
        let db = build.unit(unit).build().unwrap();
        let def = db.unit(db.key("starter").unwrap()).unwrap();
        let view = sta_sim::WorldView::default();
        let slots: Vec<u8> = choices(&db, def, &view, EntityId(1)).iter().map(|(slot, _)| *slot).collect();
        assert_eq!(slots, vec![1, 0], "entry 1, then entry 2; slot 0 has no entry");
        assert!(choice_weapon(&db, def, &view, EntityId(1), 0) && !choice_weapon(&db, def, &view, EntityId(1), 2));
    }

    /// With the variables of the Roots install and of its mod that has the choice: each portrait's click turns the
    /// starting station into the station that choice stands for.
    #[test]
    fn installed_fo4_avatar_choices_replace_the_local_starter() {
        let Some(install) = sta_testkit::install_with_mod(sta_testkit::Kind::ModFamily) else { return };
        let Some(active_mod) = install.active_mod.as_deref() else {
            sta_testkit::skip("set STA64_TEST_ROOTS_MOD (this test needs the mod with the choice dialog)");
            return;
        };
        let vfs = sta_vfs::Vfs::mount_install(&install.root, Some(active_mod)).unwrap();
        let (index, _) = sta_content::OdfIndex::build(&vfs);
        let (db, _) = ContentDb::load(&vfs, &index).unwrap();
        let (map_db, _) = db.with_named_map_tech_tree(&vfs, "3ys");
        let db = Arc::new(map_db.unwrap_or(db));
        // Every class whose file sets the key, and how many choices it holds. The key is read here, not through
        // `choices`, so that a broken `choices` fails instead of skipping.
        let starters: Vec<_> = db.units()
            .filter(|def| def.raw.bool("showChoiceDialog").unwrap_or(false))
            .map(|def| (def, choices(&db, def, &sta_sim::WorldView::default(), EntityId(1)).len()))
            .collect();
        if starters.is_empty() {
            sta_testkit::skip("STA64_TEST_ROOTS_MOD names a mod without the choice dialog");
            return;
        }
        for (starter, count) in starters {
            let source = &starter.odf;
            assert!(count > 0, "{source} asks for the choice dialog and has no choices");
            let source_key = db.key(source).unwrap();
            let player = PlayerId(0);
            let setup = GameSetup {
                content: db.clone(),
                seed: 74,
                map: Arc::new(sta_content::MapDef::empty()),
                players: vec![PlayerSetup {
                    id: player,
                    team: TeamId(0),
                    race: db.unit(source_key).unwrap().race.clone(),
                    control: Control::Human,
                }],
                options: GameOptions::default(),
            };
            for choice in 0..count {
                let mut sim = Sim::from_setup(&setup);
                let station = sim
                    .spawn_def(source_key, player, Vec3::ZERO, (Fixed::ONE, Fixed::ZERO))
                    .unwrap();
                // A replacement weapon does not fire in its first second.
                for _ in 0..=sta_sim::TICK_HZ {
                    sim.step(&[]);
                }
                let mut app = App::new();
                app.insert_resource(crate::ui::theme::Theme::from(crate::shared::ui_profile::UiProfile::FleetOps))
                    .insert_resource(HudFeed {
                        content: Some(db.clone()),
                        view: sim.view(),
                        player,
                        ..default()
                    })
                    .insert_resource(LocalPlayer(None))
                    .init_resource::<ChoiceState>()
                    .init_resource::<CommandQueue>()
                    .add_message::<ButtonClicked>()
                    .add_systems(Update, (refresh, press).chain());
                app.world_mut().spawn((HudRoot, Node::default()));
                app.update();
                assert!(
                    !app.world().resource::<ChoiceState>().is_open(),
                    "spectating {source}"
                );
                app.world_mut().insert_resource(LocalPlayer(Some(player)));
                app.update();
                assert!(
                    app.world().resource::<ChoiceState>().is_open(),
                    "{source} without a selection"
                );
                let world = app.world_mut();
                let mut query = world.query::<(Entity, &Portrait, &GuiButton, &Node)>();
                let buttons: Vec<_> = query
                    .iter(world)
                    .map(|(entity, portrait, picture, node)| {
                        assert_eq!((node.width, node.height), (Val::Px(256.0), Val::Px(256.0)));
                        let weapon = db.weapon(portrait.weapon).unwrap();
                        assert_eq!(picture.names[0], format!("b_{}", weapon.odf));
                        assert_eq!(portrait.starter, station);
                        let rule = weapon.replace.as_ref().unwrap_or_else(|| panic!("{} replaces nothing", weapon.odf));
                        (entity, rule.entries[0].classes[0].odf.clone())
                    })
                    .collect();
                assert_eq!(buttons.len(), count, "{source}");
                {
                    let mut feed = world.resource_mut::<HudFeed>();
                    feed.selected.push(station);
                    assert!(
                        super::super::commands::shared(&feed).specials.is_empty(),
                        "{source} choice weapons stayed on the command bar"
                    );
                }
                let (button, expected) = &buttons[choice];
                world.write_message(ButtonClicked(*button));
                world.write_message(ButtonClicked(buttons[(choice + 1) % count].0));
                app.update();
                let queued = std::mem::take(&mut app.world_mut().resource_mut::<CommandQueue>().0);
                assert_eq!(queued.len(), 1);
                sim.step(&[Command {
                    player,
                    seq: 1,
                    kind: queued.into_iter().next().unwrap(),
                }]);
                let view = sim.view();
                assert!(view.unit(station).is_none(), "{source} should be replaced");
                assert!(
                    view.units
                        .iter()
                        .any(|u| u.owner == player && db.name(u.def) == Some(expected.as_str())),
                    "{source} should become {expected}"
                );
                app.world_mut().resource_mut::<HudFeed>().view = view;
                app.update();
                assert!(
                    !app.world().resource::<ChoiceState>().is_open(),
                    "{source} was chosen"
                );
            }
        }
    }
}
