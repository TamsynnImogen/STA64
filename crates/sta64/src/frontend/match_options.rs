//! The match options a setup offers (`GameOptions`): their captions and what a click on one does,
//! shared by Instant Action and the multiplayer lobby so both follow the same rules.

use sta_content::{MapDepth, Profile, StartingResources};
use sta_sim::match_switches::MatchSwitches;
use sta_sim::setup::GameOptions;

use super::screens::{Act, ScreenData};
use crate::shared::i18n::{Strings, tr};

/// The mounted `label.map`'s text for `key`, else the translated `fallback`.
fn mounted_label(strings: Option<&Strings>, key: &str, fallback: &str) -> String {
    strings.and_then(|strings| strings.native_label(key)).filter(|text| !text.trim().is_empty())
        .map_or_else(|| tr(fallback), str::to_owned)
}

pub(crate) fn resources_caption(options: &GameOptions, strings: Option<&Strings>) -> String {
    let (key, fallback) = match options.starting_resources {
        StartingResources::Normal => ("sr_normal", "Resources: Normal"),
        StartingResources::Lots => ("sr_lots", "Resources: Lots"),
        StartingResources::Unlimited => ("sr_unlimited", "Resources: Unlimited"),
    };
    mounted_label(strings, key, fallback)
}

/// `None` where the mounted rules hold no such choice.
pub(crate) fn officer_caption(data: &ScreenData, options: &GameOptions, strings: Option<&Strings>) -> Option<String> {
    let choice = data.content.rules().officer_limits.get(options.officer_limit as usize)?;
    let fallback = match choice.key.as_str() {
        "ol_normal" => "Officer Limit: Normal",
        "ol_restricted" => "Officer Limit: Restricted",
        "ol_more" => "Officer Limit: More",
        "ol_max" => "Officer Limit: Max",
        "" => "Officer limit",
        custom => custom,
    };
    Some(format!("{} ({})", mounted_label(strings, &choice.key, fallback), choice.value))
}

/// The original skirmish offers a default-on choice. The hook can hide it.
pub(crate) fn warp_caption(data: &ScreenData, options: &GameOptions, strings: Option<&Strings>) -> Option<String> {
    data.warp_offered().then(|| match options.allow_warp {
        true => mounted_label(strings, "warp_enabled", "Warp: On"),
        false => mounted_label(strings, "warp_disabled", "Warp: Off"),
    })
}

pub(crate) fn ferengi_caption(data: &ScreenData, options: &GameOptions, strings: Option<&Strings>) -> Option<String> {
    data.match_switches_offered().then(|| match options.ferengi {
        true => mounted_label(strings, "ferengi_on", "Ferengi: On"),
        false => mounted_label(strings, "ferengi_off", "Ferengi: Off"),
    })
}

pub(crate) fn auto_specials_caption(data: &ScreenData, options: &GameOptions, strings: Option<&Strings>) -> Option<String> {
    data.match_switches_offered().then(|| match options.auto_special_weapons {
        true => mounted_label(strings, "auto_special_weaps_yes", "Special weapons: Automatic"),
        false => mounted_label(strings, "auto_special_weaps_no", "Special weapons: Manual"),
    })
}

/// STA64's own wording, for the setups that offer the depth as a button: only stock Armada II has
/// a slider with captions of its own.
pub(crate) fn map_depth_caption(data: &ScreenData, options: &GameOptions) -> Option<String> {
    data.map_depth_offered().then(|| match options.map_depth {
        MapDepth::Skinny => tr("Map depth: Skinny"),
        MapDepth::Normal => tr("Map depth: Normal"),
        MapDepth::Deep => tr("Map depth: Deep"),
    })
}

/// Armada I label.map reverses the state key names: directors_on reads Off.
pub(crate) fn directors_caption(data: &ScreenData, options: &GameOptions, strings: Option<&Strings>) -> Option<String> {
    (data.content.profile() == Profile::Sta1Classic).then(|| match options.directors_cut {
        true => mounted_label(strings, "directors_off", "Director's Cut: On"),
        false => mounted_label(strings, "directors_on", "Director's Cut: Off"),
    })
}

/// The options a setup of `data` starts with.
pub(crate) fn defaults(data: &ScreenData) -> GameOptions {
    let mut options = GameOptions::default();
    options.armada_one_start = super::a1_start::initial(&data.content);
    options
}

/// Carries out `act` on `options` if it is one of the match options, and nothing where the mounted
/// game does not offer the option. `false`: the act is about something else.
pub(crate) fn change(act: Act, data: &ScreenData, options: &mut GameOptions) -> bool {
    let profile = data.content.profile();
    let armada_one = profile == Profile::Sta1Classic;
    match act {
        Act::CycleResources => {
            if !armada_one {
                options.starting_resources = options.starting_resources.next(profile);
            }
        }
        Act::ArmadaOneStart(field) => field.change(&data.content, options),
        Act::CycleTechLevel => options.tech_level = (options.tech_level + 1) % super::tech_level::count(profile),
        Act::CycleOfficerLimit => {
            let count = data.content.rules().officer_limits.len();
            if data.show_officer_limit && !armada_one && count > 0 {
                options.officer_limit = ((options.officer_limit as usize + 1) % count) as u32;
            }
        }
        Act::ToggleDirectorsCut => options.directors_cut ^= armada_one,
        Act::ToggleWarp => options.allow_warp ^= data.warp_offered(),
        Act::ToggleFerengi => options.ferengi ^= data.match_switches_offered(),
        Act::ToggleAutoSpecials => options.auto_special_weapons ^= data.match_switches_offered(),
        Act::CycleMapDepth => {
            let next = match options.map_depth {
                MapDepth::Skinny => MapDepth::Normal,
                MapDepth::Normal => MapDepth::Deep,
                MapDepth::Deep => MapDepth::Skinny,
            };
            set_map_depth(data, options, next);
        }
        Act::SetBuildTime(percent) => options.build_time_percent = sta_content::build_time::normalize(profile, percent),
        Act::SetSlider(slider, percent) => options.set_slider(&data.content, slider, percent),
        _ => return false,
    }
    true
}

/// Does nothing where the setup does not offer the depth.
pub(crate) fn set_map_depth(data: &ScreenData, options: &mut GameOptions, depth: MapDepth) {
    if data.map_depth_offered() {
        options.map_depth = depth;
    }
}

/// Whether the setup of `profile` has the Ferengi and automatic special weapons options.
pub(crate) fn switches_offered(profile: Profile) -> bool {
    MatchSwitches::offered(profile)
}

#[cfg(test)]
mod tests;
