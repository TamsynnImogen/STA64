//! For tests of laid out UI. A file of its own because its users end in two crates (ADR 0016): each includes it
//! with `#[path]`.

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
