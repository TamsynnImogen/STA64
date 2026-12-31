//! UI sounds (AUD-05): click, hover, error and chat sounds on the UI bus.
//!
//! Names follow the engine's config. `RTS_CFG.h` gives `cfgSOUND_SHELL_BUTTON_HOVER` /
//! `_CLICK` (the menus) and the chat pair; [`UiSounds::from_cfg`] reads them.
//!
//! The in-game (HUD) buttons take their click and rollover from the local player's race ODF
//! (`clickSound`, `rolloverSound`, defaults built from the race's `name`; #2230): at match start
//! the Armada II family engines (stock, Fleet Operations 3.x and 4, Roots) set the sounds of every
//! standard button from that race, and the header's `cfgSOUND_BUTTON_SAMPLE` is played only by
//! the sound settings dialog (read from the executable, static). [`apply_race_button_sounds`] does
//! that; a race file the mount lacks is logged once and replaced by the engine's own button sound,
//! and by silence when that is missing too ([`UiSounds::with_race_buttons`]). Until a race is set
//! (the viewer, a bench scene) and in Armada I, whose engine has no such keys, the HUD click stays
//! the header's sample and the rollover the Federation file, as before.
//!
//! Which keys exist depends on the install (read from data, AUD-06): the Fleet
//! Operations family (FO 3.2.7, Roots, FO 4.0, STA2 Classic, Dominion War) sets the
//! shell and chat keys and ships `Beep1/2.ogg` and `Chatsend/Chatreceive.ogg`. Armada II
//! stock and Armada I name only `cfgSOUND_BUTTON_SAMPLE` (and their executables only
//! `cornron.wav` / `cornrclk.wav`), ship no Beep or Chat file, and have no chat sound. So a
//! missing shell key means the engine's own `cornron.wav` / `cornrclk.wav` (the
//! `SHELL_*_FALLBACK` names), and a missing chat key means no chat sound (an empty name,
//! which plays nothing).
//!
//! The LCARS theme (UI-03) names no sounds itself: [`UiSoundPlugin`] listens to its
//! messages (`ButtonClicked`, `ButtonKeyed`, `ToggleChanged`, `ListSelected`) and to pointer
//! entry on its widgets, and turns them into [`UiSound`] requests. Anything else
//! (a dialog refusing input, chat) writes a [`UiSound`] message directly.
//! Each request becomes a [`PlaySound`] on [`Bus::Ui`]; the mixer does the rest.
//! Sliders make no sound: Refit plays one click per change, not per pixel.

use bevy::picking::events::PointerOver;
use bevy::prelude::*;
use sta_assets::cfg_h::CfgH;

use crate::sim_link::{Bus, PlaySound};
use crate::ui::theme::{ButtonClicked, ButtonKeyed, ListItem, ListSelected, Toggle, ToggleChanged};
use crate::shared::widgets::{UiButton, WidgetState};

/// A UI event that makes a sound.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UiSound {
    Click,
    Hover,
    /// A refused action (a disabled order, a full queue, a bad input).
    Error,
    ChatSend,
    ChatReceive,
}

impl UiSound {
    pub const ALL: [UiSound; 5] = [UiSound::Click, UiSound::Hover, UiSound::Error, UiSound::ChatSend, UiSound::ChatReceive];
}

/// Which family of controls is on screen: in-game HUD or the front-end menus.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum UiContext {
    #[default]
    Hud,
    Shell,
}

/// Fleet Operations' defaults, as `RTS_CFG.h` ships them.
pub const HUD_CLICK: &str = "federation_click.wav";
pub const HUD_HOVER: &str = "federation_rollover.wav";
pub const SHELL_HOVER: &str = "Beep1.ogg";
pub const SHELL_CLICK: &str = "Beep2.ogg";
pub const ERROR: &str = "klaxon.wav";
pub const CHAT_SEND: &str = "Chatsend.ogg";
pub const CHAT_RECEIVE: &str = "Chatreceive.ogg";
/// The engine's shell button sounds when a button has none of its own.
pub const SHELL_HOVER_FALLBACK: &str = "cornron.wav";
pub const SHELL_CLICK_FALLBACK: &str = "cornrclk.wav";
/// The Armada II family engines' own in-game button sounds, played when the race's file is
/// missing (fixed file names the engine opens from the install; read from the executable, static).
pub const HUD_HOVER_FALLBACK: &str = "trekover.wav";
pub const HUD_CLICK_FALLBACK: &str = "trekbeep.wav";

/// Sound file names for each UI event.
#[derive(Resource, Debug, Clone, PartialEq, Eq)]
pub struct UiSounds {
    pub hud_click: String,
    pub hud_hover: String,
    pub shell_click: String,
    pub shell_hover: String,
    pub error: String,
    pub chat_send: String,
    pub chat_receive: String,
}

impl Default for UiSounds {
    fn default() -> Self {
        Self {
            hud_click: HUD_CLICK.into(),
            hud_hover: HUD_HOVER.into(),
            shell_click: SHELL_CLICK.into(),
            shell_hover: SHELL_HOVER.into(),
            error: ERROR.into(),
            chat_send: CHAT_SEND.into(),
            chat_receive: CHAT_RECEIVE.into(),
        }
    }
}

impl UiSounds {
    /// The names `RTS_CFG.h` gives. A missing shell key is the engine's shell
    /// button sound, a missing chat key is silence; the rest keep the default.
    pub fn from_cfg(cfg: &CfgH) -> Self {
        let d = Self::default();
        let get = |key: &str, default: &str| cfg.raw(key).map(str::trim).filter(|s| !s.is_empty()).map_or_else(|| default.to_owned(), str::to_owned);
        Self {
            hud_click: get("cfgSOUND_BUTTON_SAMPLE", HUD_CLICK),
            shell_hover: get("cfgSOUND_SHELL_BUTTON_HOVER", SHELL_HOVER_FALLBACK),
            shell_click: get("cfgSOUND_SHELL_BUTTON_CLICK", SHELL_CLICK_FALLBACK),
            chat_send: get("cfgSOUND_INGAME_CHAT_SEND", ""),
            chat_receive: get("cfgSOUND_INGAME_CHAT_RECEIVE", ""),
            ..d
        }
    }

    /// What this install can actually play: each name that is not a file of the install
    /// (`exists`) is replaced by the engine's own `cornron.wav` / `cornrclk.wav` where there is
    /// a button sound to fall back on (HUD and shell hover and click), and dropped (empty,
    /// silent) otherwise (error, chat). Armada I ships neither `federation_*` nor
    /// `klaxon.wav`, and STA2 Classic's header names Beep and Chat files it does not ship.
    pub fn existing(&self, exists: impl Fn(&str) -> bool) -> Self {
        let pick = |names: &[&str]| names.iter().find(|n| !n.is_empty() && exists(n)).map_or_else(String::new, |n| (*n).to_owned());
        Self {
            hud_click: pick(&[self.hud_click.as_str(), SHELL_CLICK_FALLBACK]),
            hud_hover: pick(&[self.hud_hover.as_str(), SHELL_HOVER_FALLBACK]),
            shell_click: pick(&[self.shell_click.as_str(), SHELL_CLICK_FALLBACK]),
            shell_hover: pick(&[self.shell_hover.as_str(), SHELL_HOVER_FALLBACK]),
            error: pick(&[self.error.as_str()]),
            chat_send: pick(&[self.chat_send.as_str()]),
            chat_receive: pick(&[self.chat_receive.as_str()]),
        }
    }

    /// The in-game button sounds of `race` (#2230), as the engine sets them at match start: each
    /// configured name the mount has (`exists`) is kept; a missing one is replaced by the engine's
    /// own button sound ([`HUD_CLICK_FALLBACK`], [`HUD_HOVER_FALLBACK`]), and by silence (an empty
    /// name) when that is missing too. `missing` hears each name that was not found, once per call,
    /// as the engine logs it once when the sounds are set rather than on every click.
    pub fn with_race_buttons(&self, race: &sta_content::RaceButtonSounds, exists: impl Fn(&str) -> bool, mut missing: impl FnMut(&str)) -> Self {
        let mut pick = |name: &str, fallback: &str| {
            for n in [name, fallback] {
                if !n.is_empty() && exists(n) {
                    return n.to_owned();
                }
                missing(n);
            }
            String::new()
        };
        let hud_hover = pick(&race.rollover, HUD_HOVER_FALLBACK);
        let hud_click = pick(&race.click, HUD_CLICK_FALLBACK);
        Self { hud_click, hud_hover, ..self.clone() }
    }

    /// The file for an event in a context.
    pub fn name(&self, sound: UiSound, ctx: UiContext) -> &str {
        match (sound, ctx) {
            (UiSound::Click, UiContext::Hud) => &self.hud_click,
            (UiSound::Click, UiContext::Shell) => &self.shell_click,
            (UiSound::Hover, UiContext::Hud) => &self.hud_hover,
            (UiSound::Hover, UiContext::Shell) => &self.shell_hover,
            (UiSound::Error, _) => &self.error,
            (UiSound::ChatSend, _) => &self.chat_send,
            (UiSound::ChatReceive, _) => &self.chat_receive,
        }
    }

    /// Every name this table can ask for, including the shell fallbacks, without duplicates.
    pub fn all_names(&self) -> Vec<&str> {
        let mut out: Vec<&str> = Vec::new();
        for ctx in [UiContext::Hud, UiContext::Shell] {
            for s in UiSound::ALL {
                out.push(self.name(s, ctx));
            }
        }
        out.extend([SHELL_HOVER_FALLBACK, SHELL_CLICK_FALLBACK]);
        out.retain(|n| !n.is_empty());
        let mut seen = std::collections::HashSet::new();
        out.retain(|n| seen.insert(n.to_ascii_lowercase()));
        out
    }

    /// The names `exists` does not accept.
    pub fn unresolved(&self, exists: impl Fn(&str) -> bool) -> Vec<String> {
        self.all_names().into_iter().filter(|n| !exists(n)).map(str::to_owned).collect()
    }
}

/// Adds the UI sound table, the theme listeners and the [`UiSound`] to [`PlaySound`] mapping.
pub struct UiSoundPlugin;

impl Plugin for UiSoundPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<UiSound>()
            .add_message::<PlaySound>()
            .add_message::<ButtonClicked>()
            .add_message::<ButtonKeyed>()
            .add_message::<ToggleChanged>()
            .add_message::<ListSelected>()
            .init_resource::<UiSounds>()
            .init_resource::<UiContext>()
            .add_observer(hover_sound)
            .add_systems(Update, sync_context.before(theme_clicks).in_set(crate::app::GameSet::Audio))
            .add_systems(Update, apply_race_button_sounds.in_set(crate::app::AudioStep::ButtonSounds).before(play_ui_sounds).in_set(crate::app::GameSet::Audio))
            .add_systems(Update, (theme_clicks, play_ui_sounds).chain().in_set(crate::app::AudioStep::ButtonSounds).before(super::play_sounds).in_set(crate::app::GameSet::Audio));
    }
}

type Clickable = Or<(With<UiButton>, With<Toggle>, With<ListItem>)>;

/// The front end's buttons use the shell sounds, the match's HUD the HUD ones.
/// Without an app state (bare test apps) the context stays as set.
fn sync_context(state: Option<Res<State<crate::app::AppState>>>, mut ctx: ResMut<UiContext>) {
    use crate::app::AppState;
    let Some(state) = state else { return };
    let want = match state.get() {
        AppState::InGame | AppState::Viewer => UiContext::Hud,
        AppState::Boot | AppState::FrontEnd | AppState::Loading => UiContext::Shell,
    };
    if *ctx != want {
        *ctx = want;
    }
}

/// Sets the HUD's click and rollover from the local player's race ([`UiSounds::with_race_buttons`]):
/// when the race's sounds change, and again when the sound table is replaced (a remount). The
/// race keeps them until another race sets its own, as the engine's button sounds stay set.
fn apply_race_button_sounds(
    race: Option<Res<crate::shared::local_player::LocalRace>>,
    resolver: Option<Res<super::Resolver>>,
    sounds: Option<ResMut<UiSounds>>,
    mut applied: Local<Option<sta_content::RaceButtonSounds>>,
) {
    let (Some(race), Some(resolver), Some(mut sounds)) = (race, resolver, sounds) else { return };
    let Some(wanted) = race.button_sounds.as_ref() else { return };
    // `is_changed` does not see this system's own write: only a new table (a remount) or a new race.
    if !sounds.is_changed() && applied.as_ref() == Some(wanted) {
        return;
    }
    let next = sounds.with_race_buttons(wanted, |n| resolver.0.has_sound(n), |n| warn!("audio: could not find button sound {n:?}"));
    if *sounds != next {
        *sounds = next;
    }
    *applied = Some(wanted.clone());
}

/// The pointer comes onto an enabled button, toggle or list row.
fn hover_sound(
    ev: On<PointerOver>,
    widgets: Query<&WidgetState, Clickable>,
    mut out: MessageWriter<UiSound>,
) {
    if widgets.get(ev.entity).is_ok_and(|s| *s != WidgetState::Disabled) {
        out.write(UiSound::Hover);
    }
}

fn theme_clicks(
    mut buttons: MessageReader<ButtonClicked>,
    mut keys: MessageReader<ButtonKeyed>,
    mut toggles: MessageReader<ToggleChanged>,
    mut lists: MessageReader<ListSelected>,
    mut out: MessageWriter<UiSound>,
) {
    let n = buttons.read().count() + keys.read().count() + toggles.read().count() + lists.read().count();
    // One click sound per frame however many widgets answered.
    if n > 0 {
        out.write(UiSound::Click);
    }
}

fn play_ui_sounds(
    mut requests: MessageReader<UiSound>,
    sounds: Res<UiSounds>,
    ctx: Res<UiContext>,
    mut out: MessageWriter<PlaySound>,
) {
    // The same event twice in a frame (two rows under a fast pointer) sounds once.
    let mut seen: Vec<UiSound> = Vec::new();
    for &s in requests.read() {
        if !seen.contains(&s) {
            seen.push(s);
            let name = sounds.name(s, *ctx);
            // An empty name is a sound the install does not have (no chat sound in stock).
            if !name.is_empty() {
                out.write(PlaySound { name: name.to_owned(), at: None, bus: Bus::Ui, source: None, impact: None, race: None });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::Arc;

    use super::*;
    use sta_vfs::Vfs;
    use crate::audio::{AudioPlugin, Call, CallLog, Mixer, NullAudio, Resolver, Sound, SoundResolver};
    use crate::ui::theme::{ThemePlugin, click};

    /// What a Fleet Operations 4.0 install's `sounds/effects` holds of the UI names.
    const FIXTURE_FILES: &[&str] = &[
        "federation_click.wav",
        "federation_rollover.wav",
        "Beep1.ogg",
        "Beep2.ogg",
        "klaxon.wav",
        "Chatsend.ogg",
        "Chatreceive.ogg",
        "cornron.wav",
        "cornrclk.wav",
    ];

    const RTS_CFG_FIXTURE: &str = "#define cfgSOUND_BUTTON_SAMPLE \"federation_click.wav\"\n\
        #define cfgSOUND_SHELL_BUTTON_HOVER \"Beep1.ogg\"\n\
        #define cfgSOUND_SHELL_BUTTON_CLICK \"Beep2.ogg\"\n\
        #define cfgSOUND_INGAME_CHAT_SEND \"Chatsend.ogg\"\n\
        #define cfgSOUND_INGAME_CHAT_RECEIVE \"Chatreceive.ogg\"\n";

    fn fixture_vfs(dir: &Path) -> Vfs {
        let fx = dir.join("sounds/effects");
        std::fs::create_dir_all(&fx).unwrap();
        for f in FIXTURE_FILES {
            std::fs::write(fx.join(f), b"").unwrap();
        }
        let mut vfs = Vfs::default();
        vfs.push_dir("Data".into(), dir.to_path_buf()).unwrap();
        vfs
    }

    #[test]
    fn stock_headers_fall_back_to_the_engine_shell_sounds_and_no_chat() {
        let stock = UiSounds::from_cfg(&CfgH::parse("#define cfgSOUND_BUTTON_SAMPLE \"federation_click.wav\"\n"));
        assert_eq!((stock.shell_hover.as_str(), stock.shell_click.as_str()), (SHELL_HOVER_FALLBACK, SHELL_CLICK_FALLBACK));
        assert!(stock.chat_send.is_empty() && stock.chat_receive.is_empty());
        assert!(stock.all_names().iter().all(|n| !n.is_empty() && !n.starts_with("Beep") && !n.starts_with("Chat")));
        // A header naming nothing (an install without RTS_CFG.h keys) behaves the same.
        assert_eq!(UiSounds::from_cfg(&CfgH::parse("")).hud_click, HUD_CLICK);
    }

    #[test]
    fn theme_sound_names_resolve_against_the_fixture_list() {
        let dir = std::env::temp_dir().join(format!("sta64-aud05-{}", std::process::id()));
        let vfs = fixture_vfs(&dir);
        let sounds = UiSounds::from_cfg(&CfgH::parse(RTS_CFG_FIXTURE));
        assert_eq!(sounds, UiSounds::default(), "the fixture header is the defaults");
        let resolver = crate::audio::BankResolver::new(vfs);
        assert_eq!(sounds.unresolved(|n| resolver.has_sound(n)), Vec::<String>::new());
        // Lookup is case-insensitive, as the engine's is.
        assert!(resolver.has_sound("beep1.OGG"));
        assert!(resolver.has_sound("beep1.wav"), "any extension: the lookup goes by stem");
        assert_eq!(sounds.unresolved(|n| n != "klaxon.wav"), ["klaxon.wav"], "a missing name is reported");
        std::fs::remove_dir_all(dir).ok();
    }

    /// With an install variable (docs/GATED_TESTS.md): follow the install's own data.
    /// Which names the header gives and which files exist differ per install (Armada I and
    /// Armada II stock have no Beep or Chat files, the STA2 Classic mod names some it lacks), so
    /// the check is on what [`UiSounds::existing`] makes of it: every name it keeps is a file,
    /// and all four button sounds are present everywhere (`cornron` / `cornrclk` are in every install).
    #[test]
    fn real_install_if_available() {
        let Some(found) = sta_testkit::install_with_mod(sta_testkit::Kind::Any) else { return };
        let root = found.root_string();
        let m = found.active_mod.clone();
        let vfs = Vfs::mount_install(Path::new(&root), m.as_deref()).unwrap();
        let asked = match sta_content::layered::cfg_h(&vfs, "RTS_CFG.h") {
            Some(c) => UiSounds::from_cfg(&c),
            _ => UiSounds::from_cfg(&CfgH::parse("")),
        };
        let bank = sta_content::Profile::detect(&vfs).sound_lookup().bank(&vfs);
        let exists = |n: &str| bank.find_file(&vfs, n).is_some();
        let sounds = asked.existing(exists);
        eprintln!("ui sounds asked: {:?}, absent {:?}; kept: {:?}", asked.all_names(), asked.unresolved(exists), sounds);
        // Every kept name plays through the same bank the game's resolver uses.
        for n in sounds.all_names() {
            assert!(bank.resolve(&vfs, n, None, 0).is_some(), "{n} does not resolve");
        }
        for (what, n) in [("hud click", &sounds.hud_click), ("hud hover", &sounds.hud_hover), ("shell click", &sounds.shell_click), ("shell hover", &sounds.shell_hover)] {
            assert!(!n.is_empty(), "{what} has no sound in this install");
        }
    }

    #[test]
    fn empty_names_play_nothing() {
        let (mut app, log) = app();
        app.insert_resource(UiSounds { chat_send: String::new(), ..UiSounds::default() });
        app.world_mut().write_message(UiSound::ChatSend);
        app.world_mut().write_message(UiSound::Click);
        app.update();
        assert_eq!(plays(&log), [(HUD_CLICK.to_owned(), Bus::Ui)]);
    }

    #[test]
    fn missing_files_fall_back_to_the_engine_button_sounds_or_silence() {
        // Armada I: only the engine's own button sounds exist.
        let a1 = UiSounds::default().existing(|n| n == SHELL_HOVER_FALLBACK || n == SHELL_CLICK_FALLBACK);
        assert_eq!((a1.hud_click.as_str(), a1.hud_hover.as_str()), (SHELL_CLICK_FALLBACK, SHELL_HOVER_FALLBACK));
        assert_eq!((a1.shell_click.as_str(), a1.shell_hover.as_str()), (SHELL_CLICK_FALLBACK, SHELL_HOVER_FALLBACK));
        assert!(a1.error.is_empty() && a1.chat_send.is_empty() && a1.chat_receive.is_empty());
        // Everything present: unchanged.
        assert_eq!(UiSounds::default().existing(|_| true), UiSounds::default());
        // Nothing present: all silent (an empty name makes no PlaySound: see `empty_names_play_nothing`).
        let none = UiSounds::default().existing(|_| false);
        assert!([&none.hud_click, &none.hud_hover, &none.shell_click, &none.shell_hover, &none.error, &none.chat_send, &none.chat_receive].iter().all(|n| n.is_empty()));
    }

    fn race_buttons(click: &str, rollover: &str) -> sta_content::RaceButtonSounds {
        sta_content::RaceButtonSounds { click: click.into(), rollover: rollover.into() }
    }

    /// #2230: the race's files when the mount has them, else the engine's own button sounds, else
    /// silence; each missing name is reported once per setting, not per click.
    #[test]
    fn race_button_sounds_fall_back_to_the_engine_sounds_then_silence() {
        let base = UiSounds::default();
        let race = race_buttons("fx_click.wav", "fx_rollover.wav");
        let mut missing = Vec::new();
        let all = base.with_race_buttons(&race, |_| true, |n| missing.push(n.to_owned()));
        assert_eq!((all.hud_click.as_str(), all.hud_hover.as_str()), ("fx_click.wav", "fx_rollover.wav"));
        assert!(missing.is_empty());
        assert_eq!((all.shell_click.as_str(), all.shell_hover.as_str(), all.error.as_str()), (SHELL_CLICK, SHELL_HOVER, ERROR), "only the HUD pair changes");

        let engine = base.with_race_buttons(&race, |n| n == HUD_CLICK_FALLBACK || n == HUD_HOVER_FALLBACK, |n| missing.push(n.to_owned()));
        assert_eq!((engine.hud_click.as_str(), engine.hud_hover.as_str()), (HUD_CLICK_FALLBACK, HUD_HOVER_FALLBACK));
        assert_eq!(missing, ["fx_rollover.wav", "fx_click.wav"]);

        missing.clear();
        let none = base.with_race_buttons(&race, |_| false, |n| missing.push(n.to_owned()));
        assert!(none.hud_click.is_empty() && none.hud_hover.is_empty(), "nothing to play: silent");
        assert_eq!(missing.len(), 4);
    }

    /// #2230: in a match the HUD buttons click and roll over with the local race's sounds (not the
    /// header's sample); the menus keep the shell sounds; a new table (a remount) gets them again.
    #[test]
    fn the_local_race_sets_the_hud_button_sounds() {
        let (mut app, log) = app();
        app.insert_resource(crate::shared::local_player::LocalRace {
            name: "fx".into(),
            interface: None,
            interface_sprites: None,
            music: Vec::new(),
            sprites_override_global: false,
            button_sounds: Some(race_buttons("fx_click.wav", "fx_rollover.wav")),
        });
        app.update();
        log.drain();
        for (s, name) in [(UiSound::Click, "fx_click.wav"), (UiSound::Hover, "fx_rollover.wav")] {
            app.world_mut().write_message(s);
            app.update();
            assert_eq!(plays(&log), [(name.to_owned(), Bus::Ui)], "{s:?}");
        }
        *app.world_mut().resource_mut::<UiContext>() = UiContext::Shell;
        app.world_mut().write_message(UiSound::Click);
        app.update();
        assert_eq!(plays(&log), [(SHELL_CLICK.to_owned(), Bus::Ui)], "menus keep the shell sound");
        *app.world_mut().resource_mut::<UiContext>() = UiContext::Hud;
        app.insert_resource(UiSounds::default());
        app.update();
        app.world_mut().write_message(UiSound::Click);
        app.update();
        assert_eq!(plays(&log), [("fx_click.wav".to_owned(), Bus::Ui)], "kept over a new table");
        // Armada I (no race button sounds): the HUD keeps the table's click.
        app.world_mut().resource_mut::<crate::shared::local_player::LocalRace>().button_sounds = None;
        app.insert_resource(UiSounds::default());
        app.update();
        app.world_mut().write_message(UiSound::Click);
        app.update();
        assert_eq!(plays(&log), [(HUD_CLICK.to_owned(), Bus::Ui)]);
    }

    /// #2230: sound resolves a Roots mod's own files from its settings-folder copy, as the content
    /// mount does, and from the mod's own folder.
    #[test]
    fn an_armada_one_addon_cue_uses_the_mounted_profile_and_standalone_boundary() {
        let dir = std::env::temp_dir().join(format!("sta64-2463-ui-{}", std::process::id()));
        let write = |rel: &str, bytes: &[u8]| {
            let p = dir.join("Data").join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, bytes).unwrap();
        };
        // Two frames of 8-bit mono PCM.
        let cue = b"RIFF\x26\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x40\x1f\0\0\x01\0\x08\0data\x02\0\0\0\x40\xc0";
        write("addon/base.wav", cue);
        write("sounds/effects/hidden.wav", cue);
        for (name, version) in [("Classic", 10000), ("Later", 20000)] {
            write(&format!("Mods/{name}/info.ini"), format!("[mod]\nName={name}\nAssetVersion={version}\nstandalone=1\n").as_bytes());
            write(&format!("Mods/{name}/RTS_CFG.h"), b"#define cfgSOUND_SHELL_BUTTON_CLICK \"tick.wav\"\n");
            write(&format!("Mods/{name}/AdDoN/Tick.WAV"), cue);
            write(&format!("Mods/{name}/events.odf"), b"Signal{\n Sound \"tick.wav\"\n}\n");
        }
        let mount = |name| crate::audio::BankResolver::mount(&dir, Some(name)).unwrap();
        let mut classic = mount("Classic");
        assert!(classic.has_sound("tick.wav"));
        assert_eq!(classic.ui_sounds().shell_click, "tick.wav");
        assert_eq!(classic.resolve("Signal").unwrap().frames.len(), 2);
        assert_eq!(classic.resolve("TICK.WAV").unwrap().sample_rate, 8000);
        assert!(!classic.has_sound("base.wav"));
        assert!(classic.resolve("hidden.wav").is_none());

        let mut later = mount("Later");
        assert!(!later.has_sound("tick.wav"));
        assert!(later.resolve("Signal").is_none());
        assert!(mount("Classic").has_sound("tick.wav"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_mods_own_button_sounds_resolve_from_every_layer_the_content_mounts() {
        let dir = std::env::temp_dir().join(format!("sta64-2230-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let write = |rel: &str, text: &str| {
            let p = dir.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        };
        let m = "Fleet Ops Fx";
        write("Data/odf/fx_base.odf", "classLabel = \"craft\"\n");
        write(&format!("Data/Mods/{m}/info.ini"), &format!("[mod]\nName = {m}\n"));
        write(&format!("Data/Mods/{m}/sounds/effects/fx_click.wav"), "");
        write(&format!("Data/settings_saves_logs/mods/{m}/sounds/effects/fx_rollover.wav"), "");
        let r = crate::audio::BankResolver::mount(&dir, Some(m)).expect("mounts");
        assert!(r.has_sound("fx_click.wav"), "the mod's own folder");
        assert!(r.has_sound("FX_ROLLOVER.wav"), "the Roots settings-folder copy of the mod");
        assert!(!r.has_sound("fx_absent.wav"));
        std::fs::remove_dir_all(dir).ok();
    }

    /// Accepts any name and decodes it to silence.
    struct Any;
    impl SoundResolver for Any {
        fn resolve(&mut self, name: &str) -> Option<Sound> {
            Some(Sound { name: name.to_owned(), sample_rate: 44_100, frames: Arc::from(vec![[0.0; 2]; 4]) })
        }
    }

    fn app() -> (App, CallLog) {
        let (null, log) = NullAudio::new();
        let mut app = App::new();
        app.insert_non_send(Mixer::new(Box::new(null)));
        app.add_plugins((ThemePlugin, AudioPlugin::default()));
        app.insert_resource(Resolver(Box::new(Any)));
        app.update();
        log.drain();
        (app, log)
    }

    fn plays(log: &CallLog) -> Vec<(String, Bus)> {
        log.drain()
            .into_iter()
            .filter_map(|c| match c {
                Call::Play { name, bus, at: None } => Some((name, bus)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn events_play_on_the_ui_bus() {
        let (mut app, log) = app();
        for (s, name) in [
            (UiSound::Click, HUD_CLICK),
            (UiSound::Hover, HUD_HOVER),
            (UiSound::Error, ERROR),
            (UiSound::ChatSend, CHAT_SEND),
            (UiSound::ChatReceive, CHAT_RECEIVE),
        ] {
            app.world_mut().write_message(s);
            app.update();
            assert_eq!(plays(&log), [(name.to_owned(), Bus::Ui)], "{s:?}");
        }
        *app.world_mut().resource_mut::<UiContext>() = UiContext::Shell;
        app.world_mut().write_message(UiSound::Click);
        app.world_mut().write_message(UiSound::Click);
        app.update();
        assert_eq!(plays(&log), [(SHELL_CLICK.to_owned(), Bus::Ui)], "shell click, once per frame");
    }

    #[test]
    fn theme_clicks_make_the_click_sound() {
        let (mut app, log) = app();
        let button = app.world_mut().spawn((UiButton, crate::shared::widgets::WidgetState::Normal)).id();
        let off = app.world_mut().spawn((UiButton, crate::shared::widgets::WidgetState::Disabled)).id();
        let toggle = app.world_mut().spawn((Toggle { on: false }, crate::shared::widgets::WidgetState::Normal)).id();
        for e in [button, toggle] {
            click(app.world_mut(), e);
            app.update();
            assert_eq!(plays(&log), [(HUD_CLICK.to_owned(), Bus::Ui)]);
        }
        click(app.world_mut(), off);
        app.update();
        assert!(plays(&log).is_empty(), "a disabled button is silent");
        // A key that stands for a button clicks once, also with the button clicked in the same frame.
        app.world_mut().write_message(ButtonKeyed);
        click(app.world_mut(), button);
        app.update();
        assert_eq!(plays(&log), [(HUD_CLICK.to_owned(), Bus::Ui)]);
    }
}
