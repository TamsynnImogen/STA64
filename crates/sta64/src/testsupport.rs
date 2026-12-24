//! Which install an install-gated test of the client runs on: `sta_testkit`, plus the transition rule for the old
//! general variables (`STA64_TEST_INSTALL`, `STA64_TEST_MOD`), accepted for a kind that has a content profile when
//! and only when the install they name is of that kind (read-only profile detection through the mount the game uses).
//! That rule is removed when every crate's tests have moved (issue #1352). Also [`ui_layout_app`], for tests of laid out UI.

pub(crate) use sta_testkit::{Found, Kind, skip};

fn profile_of(kind: Kind) -> Option<sta_content::Profile> {
    use sta_content::Profile;
    match kind {
        Kind::FirstGame => Some(Profile::Sta1Classic),
        Kind::StockSecond => Some(Profile::Sta2Classic),
        Kind::ModFamily => Some(Profile::Fo4),
        Kind::Fo327 | Kind::DominionWar => Some(Profile::Fo3),
        Kind::Evolution | Kind::Any => None,
    }
}

/// The install of `kind`: its variable, else the general one when its install is of this kind.
pub(crate) fn find(kind: Kind) -> Option<Found> {
    if let Some(found) = sta_testkit::find(kind) {
        return Some(found);
    }
    let root = std::path::PathBuf::from(sta_testkit::var("STA64_TEST_INSTALL")?);
    let active_mod = sta_testkit::var("STA64_TEST_MOD");
    let found = Found { root, active_mod };
    match profile_of(kind) {
        _ if kind == Kind::Any => Some(found),
        Some(wanted) => found.mount().is_some_and(|vfs| sta_content::Profile::detect(&vfs) == wanted).then_some(found),
        None => None,
    }
}

/// The install of `kind` with its mod, or `None` after the one-line skip message.
pub(crate) fn install_with_mod(kind: Kind) -> Option<Found> {
    let found = find(kind);
    if found.is_none() {
        skip(&format!("set {} (needs {})", kind.variable(), kind.needs()));
    }
    found
}

/// The root of the install of `kind`, or `None` after the skip message.
pub(crate) fn install(kind: Kind) -> Option<std::path::PathBuf> {
    install_with_mod(kind).map(|f| f.root)
}

/// Two sides; the second may not play Capture the Flag.
pub(crate) fn races_barring_one() -> sta_content::Races {
    sta_content::Races::load_with_profile(sta_content::Profile::Sta2Classic, &mut |name, version| {
        let text = match name.trim_end_matches(".odf") {
            "races" => "numberOfRaces=2\nrace0=free\nrace1=barred",
            "free" => "name=free\ninstantActionSlot=0",
            "barred" => "name=barred\ninstantActionSlot=1\ncanPlayCaptureTheFlag=0",
            _ => return None,
        };
        (version == 0).then(|| text.into())
    }).0
}

/// An app that lays UI out as Bevy does, without a window or a renderer: the public systems, hierarchy
/// propagation and resources Bevy's own layout tests use. The caller gives its cameras a target size
/// (`Camera::computed`).
pub(crate) fn ui_layout_app() -> bevy::app::App {
    use bevy::app::{HierarchyPropagatePlugin, PropagateSet};
    use bevy::prelude::*;
    use bevy::text::{FontCx, RemSize, ScaleCx, TextPipeline};
    use bevy::transform::StaticTransformOptimizations;
    use bevy::ui::{
        ComputedUiRenderTargetInfo, ComputedUiTargetCamera, UiSystems, ui_layout_system,
        ui_surface::UiSurface, update::propagate_ui_target_cameras, update::update_clipping_system,
    };
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    app.add_plugins(HierarchyPropagatePlugin::<ComputedUiTargetCamera>::new(
        PostUpdate,
    ));
    app.add_plugins(HierarchyPropagatePlugin::<ComputedUiRenderTargetInfo>::new(
        PostUpdate,
    ));
    app.init_resource::<UiScale>();
    app.init_resource::<UiSurface>();
    app.init_resource::<TextPipeline>();
    app.init_resource::<FontCx>();
    app.init_resource::<RemSize>();
    app.init_resource::<ScaleCx>();
    app.init_resource::<StaticTransformOptimizations>();
    app.configure_sets(
        PostUpdate,
        (
            UiSystems::Prepare,
            UiSystems::Propagate,
            UiSystems::Content,
            UiSystems::Layout,
            UiSystems::PostLayout,
        )
            .chain(),
    );
    app.configure_sets(
        PostUpdate,
        PropagateSet::<ComputedUiTargetCamera>::default().in_set(UiSystems::Propagate),
    );
    app.configure_sets(
        PostUpdate,
        PropagateSet::<ComputedUiRenderTargetInfo>::default().in_set(UiSystems::Propagate),
    );
    app.add_systems(
        PostUpdate,
        propagate_ui_target_cameras.in_set(UiSystems::Prepare),
    );
    app.add_systems(PostUpdate, ui_layout_system.in_set(UiSystems::Layout));
    app.add_systems(
        PostUpdate,
        update_clipping_system.in_set(UiSystems::PostLayout),
    );
    app
}
