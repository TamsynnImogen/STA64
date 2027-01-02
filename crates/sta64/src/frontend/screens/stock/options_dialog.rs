//! The "Advanced" dialog: the match options of a setup in the mounted game's own panel. Instant
//! Action and the multiplayer lobby draw the same dialog from their own options.

use bevy::math::{Rect, Vec2};
use bevy::prelude::*;
use sta_content::setup_sliders::Slider;
use sta_content::{MapDepth, Profile};
use sta_sim::setup::GameOptions;

use super::layout::{self, Region, Slot};
use super::screens::{Box_, CaptionBox, at_height, frame, put, static_label};
use crate::frontend::match_options as opts;
use crate::frontend::screens::view::Act;
use crate::frontend::screens::{Screen, ScreenData, SetupDraft};
use crate::frontend::shell_art::{AdvancedBackdrop, OptionsSlider, ShellFallbackFrame};
use crate::shared::i18n::{Strings, tr, trf};
use crate::shared::widgets::WidgetState;
use crate::ui::theme::{Theme, disabled_button, kit_button, kit_text, slider_focusable};

/// What the dialog is drawn from. `act` turns a click into the component of the screen it is on.
pub(crate) struct OptionsDialog<'a, A: Component> {
    pub theme: &'a Theme,
    pub data: &'a ScreenData,
    pub strings: Option<&'a Strings>,
    pub options: &'a GameOptions,
    /// The game speed, where the setup offers one.
    pub speed: Option<crate::clock::MatchSpeed>,
    /// `false`: the options are shown and cannot be changed (a room's guest).
    pub editable: bool,
    pub act: fn(Act) -> A,
}

/// Stock Armada II's map depth slider: skinny, normal and deep from left to right.
#[derive(Component, Debug, Clone, Copy)]
pub(crate) struct MapDepthSlider;

const DEPTHS: [MapDepth; 3] = [MapDepth::Skinny, MapDepth::Normal, MapDepth::Deep];

/// The section of the label data with the captions of the game settings' sliders (fixed lookup
/// name; read from the executable, static).
const SETTINGS_SECTION: &str = "game_settings";

impl<A: Component> OptionsDialog<'_, A> {
    fn profile(&self) -> Profile {
        self.data.content.profile()
    }

    fn fleet_ops(&self) -> bool {
        !self.theme.caps_buttons && self.profile().has_fo_hook()
    }

    fn armada_i(&self) -> bool {
        self.profile() == Profile::Sta1Classic
    }

    fn armada_ii(&self) -> bool {
        self.profile() == Profile::Sta2Classic
    }

    /// The controls are as tall as their regions on the picture.
    fn art_sized(&self) -> bool {
        self.fleet_ops() || self.armada_i() || self.armada_ii()
    }

    fn region(&self, slot: Slot) -> Region {
        if self.armada_ii() {
            layout::armada_ii_region(slot)
        } else if self.fleet_ops() {
            layout::fleet_ops_region(slot)
        } else if self.armada_i() {
            layout::armada_i_region(slot)
        } else {
            layout::region(slot)
        }
    }

    /// The box the dialog is laid out in, within a screen's box `b`: the picture's 4:3 area for the
    /// stock games.
    pub(crate) fn design_box(&self, b: Vec2) -> Vec2 {
        if self.art_sized() { layout::art_box(b) } else { b }
    }

    /// A button of the dialog; `on: false` shows its caption only.
    fn button(&self, p: &mut Box_, b: Vec2, slot: Slot, text: &str, act: Act, on: bool) {
        let r = self.region(slot).px(b);
        let height = if self.art_sized() { r.height() } else { self.theme.button_h.min(r.height()) };
        let mut theme = at_height(self.theme, height);
        let mut style = CaptionBox::Plain;
        if self.armada_i() {
            theme.caps_buttons = false;
            style = CaptionBox::ArmadaOneButton;
        }
        if on {
            put(p, slot, r, (style, kit_button(&theme, text, r.width()), (self.act)(act)));
        } else {
            put(p, slot, r, (style, disabled_button(&theme, text, r.width())));
        }
    }

    pub(crate) fn draw(&self, p: &mut Box_, b: Vec2) {
        self.panel(p, b);
        self.lists(p, b);
        self.sliders(p, b);
        self.button(p, b, Slot::AdvancedDefault, &tr("Default"), Act::DefaultOptions, self.editable);
        self.button(p, b, Slot::AdvancedClose, &tr("OK"), Act::CloseAdvanced(true), true);
        self.button(p, b, Slot::AdvancedCancel, &tr("Cancel"), Act::CloseAdvanced(false), true);
    }

    fn panel(&self, p: &mut Box_, b: Vec2) {
        let t = self.theme;
        let k = b / layout::DESIGN;
        let scaled = |x: f32, y: f32, w: f32, h: f32| Rect::new(x * k.x, y * k.y, (x + w) * k.x, (y + h) * k.y);
        let panel = if self.fleet_ops() {
            layout::FO_ADVANCED_PANEL
        } else if self.armada_i() {
            layout::A1_ADVANCED_PANEL
        } else {
            layout::ADVANCED_PANEL
        };
        frame(p, panel.px(b), t.panel, t.accent).insert(AdvancedBackdrop(t.panel));
        if !self.art_sized() {
            frame(p, scaled(168.0, 177.0, 225.0, 286.0), t.panel.with_alpha(0.55), t.accent2);
            frame(p, scaled(407.0, 177.0, 225.0, 286.0), t.panel.with_alpha(0.55), t.accent2);
            static_label(p, scaled(177.0, 162.0, 205.0, 31.0), t, tr("Match settings"));
            if self.speed.is_some() {
                static_label(p, scaled(415.0, 162.0, 205.0, 31.0), t, tr("Game speed"));
            }
        } else if self.fleet_ops() {
            // Fallback inner blue-bordered panes when AdvoptBG.png is not mounted.
            for r in [scaled(118.0, 108.0, 250.0, 376.0), scaled(408.0, 108.0, 260.0, 376.0)] {
                frame(p, r, Color::srgba_u8(0, 0, 0, 210), t.accent2).insert(ShellFallbackFrame);
            }
        }
        let title = self.region(Slot::AdvancedTitle).px(b);
        let text = kit_text(t, t.caps(&tr("Advanced"), t.caps_titles), t.title_size, t.title);
        if self.fleet_ops() {
            put(p, Slot::AdvancedTitle, title, (text, ShellFallbackFrame));
        } else {
            put(p, Slot::AdvancedTitle, title, text);
        }
    }

    /// The choices that are lists or switches in the original; a click steps to the next value.
    fn lists(&self, p: &mut Box_, b: Vec2) {
        let (data, options, strings, on) = (self.data, self.options, self.strings, self.editable);
        if let Some(rows) = crate::frontend::a1_start::rows(&data.content, options, strings) {
            for row in rows {
                let slot = Slot::AdvancedArmadaOneStart(row.field);
                self.button(p, b, slot, &row.caption, Act::ArmadaOneStart(row.field), on && row.enabled);
            }
        } else {
            self.button(p, b, Slot::AdvancedResources, &opts::resources_caption(options, strings), Act::CycleResources, on);
        }
        if !self.armada_i() && data.show_officer_limit {
            let caption = opts::officer_caption(data, options, strings);
            let known = caption.is_some();
            let caption = caption.unwrap_or_else(|| tr("Officer limit unavailable"));
            self.button(p, b, Slot::AdvancedOfficers, &caption, Act::CycleOfficerLimit, on && known);
        }
        if crate::frontend::tech_level::count(self.profile()) > 1 {
            let caption = crate::frontend::tech_level::caption(self.profile(), options.tech_level, strings);
            self.button(p, b, Slot::AdvancedTechLevel, &caption, Act::CycleTechLevel, on);
        }
        if let Some(speed) = self.speed {
            self.button(p, b, Slot::AdvancedSpeed, &trf("Game speed: {0}", &[&speed.label()]), Act::CycleMatchSpeed, on);
        }
        // Director's Cut and warp share a slot: they belong to different games.
        for (slot, caption, act) in [
            (Slot::AdvancedDirectorsCut, opts::directors_caption(data, options, strings), Act::ToggleDirectorsCut),
            (Slot::AdvancedDirectorsCut, opts::warp_caption(data, options, strings), Act::ToggleWarp),
            (Slot::AdvancedFerengi, opts::ferengi_caption(data, options, strings), Act::ToggleFerengi),
            (Slot::AdvancedAutoSpecials, opts::auto_specials_caption(data, options, strings), Act::ToggleAutoSpecials),
        ] {
            if let Some(caption) = caption {
                self.button(p, b, slot, &caption, act, on);
            }
        }
    }

    fn sliders(&self, p: &mut Box_, b: Vec2) {
        let act = self.act;
        let r = self.region(Slot::AdvancedBuildTime).px(b);
        if let Some(control) = crate::frontend::build_time::control(
            self.theme, r.size(), self.profile(), self.options.build_time_percent, self.editable, move |percent| act(Act::SetBuildTime(percent)),
        ) {
            put(p, Slot::AdvancedBuildTime, r, control);
        }
        for slider in Slider::ALL {
            let r = self.region(Slot::AdvancedSlider(slider)).px(b);
            if let Some(control) = crate::frontend::build_time::slider_control(
                self.theme, r.size(), self.profile(), slider, self.options.slider_percent(slider), self.editable,
                move |slider, percent| act(Act::SetSlider(slider, percent)),
            ) {
                put(p, Slot::AdvancedSlider(slider), r, control);
            }
        }
        let Some(caption) = opts::map_depth_caption(self.data, self.options) else { return };
        if self.armada_ii() && self.editable {
            self.depth_slider(p, b);
        } else {
            self.button(p, b, Slot::AdvancedMapDepth, &caption, Act::CycleMapDepth, self.editable);
        }
    }

    /// Stock Armada II's depth slider under its caption, with the names of its two ends (place and
    /// steps read from the executable, static; the ends' names beside the caption are arranged).
    fn depth_slider(&self, p: &mut Box_, b: Vec2) {
        let r = self.region(Slot::AdvancedMapDepth).px(b);
        // Of the 32 lines, 16 for the captions and 14 for the slider, 183 of the 200 columns wide.
        let line = r.height() / 32.0;
        let mut theme = at_height(self.theme, 16.0 * line);
        theme.track_h = 14.0 * line;
        let caption_of = |key: &str, fallback: &str| {
            self.strings.and_then(|strings| strings.section_label(SETTINGS_SECTION, key))
                .filter(|text| !text.trim().is_empty()).map_or_else(|| tr(fallback), str::to_owned)
        };
        let captions = [caption_of("shallow", "Skinny"), caption_of("depth", "Map depth"), caption_of("deep", "Deep")];
        let at = DEPTHS.iter().position(|depth| *depth == self.options.map_depth).unwrap_or(1);
        let width = r.width() * 183.0 / 200.0;
        p.spawn((
            super::screens::Placed(Slot::AdvancedMapDepth),
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(r.min.x),
                top: Val::Px(r.min.y),
                width: Val::Px(r.width()),
                height: Val::Px(r.height()),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::SpaceBetween,
                ..default()
            },
        )).with_children(|column| {
            column.spawn(Node {
                width: Val::Px(width),
                height: Val::Px(16.0 * line),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::SpaceBetween,
                ..default()
            }).with_children(|row| {
                for caption in captions {
                    row.spawn(kit_text(&theme, caption, theme.text_size, theme.text));
                }
            });
            column.spawn((slider_focusable(&theme, width, 0.0, 2.0, at as f32, 1.0), MapDepthSlider, OptionsSlider));
        });
    }
}

/// The depth slider was moved and let go: the setup's options follow, on the nearest of the three
/// steps. While it is dragged nothing changes, because a change draws the dialog again
/// (the lobby holds back its own redraws too).
pub(crate) fn on_depth_slider(
    mut sliders: Query<(&mut crate::ui::theme::Slider, Ref<WidgetState>), With<MapDepthSlider>>,
    screen: Res<State<Screen>>,
    data: Res<ScreenData>,
    mut draft: Option<ResMut<SetupDraft>>,
    mut room: ResMut<crate::frontend::lobby::Multiplayer>,
) {
    for (mut slider, state) in &mut sliders {
        if *state == WidgetState::Pressed || slider.is_added() || !(slider.is_changed() || state.is_changed()) {
            continue;
        }
        let step = (slider.value.round().max(0.0) as usize).min(DEPTHS.len() - 1);
        let depth = DEPTHS[step];
        // Without a new choice nothing is drawn again: the thumb goes to the step here.
        if slider.value != step as f32 {
            slider.value = step as f32;
        }
        if *screen.get() == Screen::Lobby {
            // Look without marking the room changed: only a new choice draws it again.
            if room.bypass_change_detection().depth_differs(depth) {
                room.change_options(|options| opts::set_map_depth(&data, options, depth));
            }
        } else if let Some(draft) = &mut draft
            && draft.options.map_depth != depth
        {
            opts::set_map_depth(&data, &mut draft.options, depth);
        }
    }
}
