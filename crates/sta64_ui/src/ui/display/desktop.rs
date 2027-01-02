//! The winit adapter owns window requests and observes their results before saving.
use bevy::ecs::system::NonSendMarker;
use bevy::prelude::*;
use bevy::window::{
    Monitor, MonitorSelection, PrimaryWindow, VideoModeSelection, WindowMode, WindowPosition,
};
use bevy::winit::{WINIT_WINDOWS, WinitMonitors};
use sta64_shared::engine::display::{self, DisplayPreference, Mode, MonitorId, Output};
use std::time::{Duration, Instant};
use winit::raw_window_handle::{HasDisplayHandle, RawDisplayHandle};
use winit::window::Fullscreen;

use crate::shared::settings::Settings;

use super::DisplayOptions;
use display::DisplayRequest;

#[derive(Clone, Copy)]
struct WindowedPlacement {
    origin: [i32; 2],
    bounds: [u32; 2],
    client: [u32; 2],
}

impl WindowedPlacement {
    fn fit(self, native: &winit::window::Window) -> ([i32; 2], [u32; 2]) {
        let inner = native.inner_size();
        let outer = native.outer_size();
        let trim = [
            outer.width.saturating_sub(inner.width),
            outer.height.saturating_sub(inner.height),
        ];
        display::placement(self.origin, self.bounds, self.client, trim)
    }
}

struct Pending {
    choice: DisplayRequest,
    target: Entity,
    since: Instant,
    x11_placement: Option<WindowedPlacement>,
}

impl Pending {
    fn retry_placement(
        &mut self,
        now: Instant,
        connected: bool,
        on_target: bool,
    ) -> Option<WindowedPlacement> {
        if !connected || on_target || now.duration_since(self.since) < Duration::from_millis(500) {
            return None;
        }
        let placement = self.x11_placement.take()?;
        self.since = now;
        Some(placement)
    }
}

#[derive(Resource, Default)]
pub(super) struct Desktop {
    entities: Vec<Entity>,
    legacy_adapter: Option<String>,
    wayland: bool,
    window: Option<Entity>,
    active: Option<Entity>,
    pending: Option<Pending>,
    last_poll: Option<Instant>,
    last_probe: Option<Instant>,
    last_settings: Option<(bool, crate::shared::settings::WindowSize)>,
    restore: Option<[u32; 2]>,
    backend_monitor_count: usize,
}

/// First-run input supplied by A2FOExtensions. Only STA64 owns its settings file.
#[cfg(windows)]
pub fn read_extension_monitor(app: &mut App, root: &std::path::Path) {
    if let Some(name) = super::legacy::adapter(root) {
        app.world_mut().init_resource::<Desktop>();
        app.world_mut().resource_mut::<Desktop>().legacy_adapter = Some(name);
    }
}

fn mode(w: u32, h: u32, hz: u32) -> Mode {
    Mode {
        width: w,
        height: h,
        millihertz: hz,
    }
}

impl Desktop {
    fn lost_output(
        &self,
        outputs: &[Output],
        saved: Option<&DisplayPreference>,
        refreshed: bool,
    ) -> bool {
        // A compositor may relocate the window before the connector list changes.
        // Check the saved preference even when the newly active entity is still present.
        self.active.is_some_and(|e| !self.entities.contains(&e))
            || refreshed && saved.is_some_and(|p| display::locate(outputs, &p.monitor).is_none())
    }

    fn enumerate(
        &mut self,
        handles: &WinitMonitors,
        monitors: &Query<(Entity, &Monitor)>,
        native: &winit::window::Window,
    ) -> Vec<Output> {
        self.wayland = native
            .display_handle()
            .is_ok_and(|h| matches!(h.as_raw(), RawDisplayHandle::Wayland(_)));
        let primary = native.primary_monitor();
        #[cfg(windows)]
        let mut target_details = super::platform::windows_targets::active();
        let mut rows = Vec::new();
        for (ordinal, handle) in native.available_monitors().enumerate() {
            let Some((entity, _)) = monitors
                .iter()
                .find(|(e, _)| handles.find_entity(*e).as_ref() == Some(&handle))
            else {
                continue;
            };
            let size = handle.size();
            let pos = handle.position();
            if size.width == 0 || size.height == 0 {
                continue;
            }
            let mut modes: Vec<_> = if self.wayland {
                vec![]
            } else {
                handle
                    .video_modes()
                    .map(|v| mode(v.size().width, v.size().height, v.refresh_rate_millihertz()))
                    .filter(|m| m.millihertz > 0)
                    .collect()
            };
            modes.sort_unstable();
            modes.dedup();
            let identity = super::platform::identity(&handle);
            #[cfg(windows)]
            let identity = match target_details
                .remove(&handle.name().unwrap_or_default())
                .flatten()
            {
                Some(details) => details.enrich(identity),
                None => identity,
            };
            let id = MonitorId {
                device: identity.device,
                name: identity.label,
                origin: [pos.x, pos.y],
                size: [size.width, size.height],
                ordinal,
            };
            rows.push((
                entity,
                Output {
                    id,
                    native_size: identity.native_size,
                    primary: primary.as_ref() == Some(&handle),
                    modes,
                },
            ));
        }
        let (entities, outputs) = rows.into_iter().unzip();
        self.entities = entities;
        outputs
    }
}

/// Runs on the event-loop thread. Headless apps have no native window or monitor handles.
pub(super) fn update(
    _thread: NonSendMarker,
    handles: Option<Res<WinitMonitors>>,
    monitors: Query<(Entity, &Monitor)>,
    mut windows: Query<(Entity, &mut Window), With<PrimaryWindow>>,
    settings: Option<ResMut<Settings>>,
    mut desktop: ResMut<Desktop>,
    mut options: ResMut<DisplayOptions>,
) {
    let (Some(handles), Some(mut settings), Ok((entity, mut win))) =
        (handles, settings, windows.single_mut())
    else {
        return;
    };
    WINIT_WINDOWS.with_borrow(|windows| {
        let Some(native) = windows.get_window(entity) else {
            return;
        };
        apply_native(
            native,
            entity,
            &mut win,
            &mut settings,
            &mut desktop,
            &mut options,
            (&handles, &monitors),
        );
    });
}

fn apply_native(
    native: &winit::window::Window,
    entity: Entity,
    win: &mut Mut<Window>,
    settings: &mut ResMut<Settings>,
    desktop: &mut Desktop,
    options: &mut DisplayOptions,
    (handles, monitors): (&WinitMonitors, &Query<(Entity, &Monitor)>),
) {
    let now = Instant::now();
    let fresh = desktop.window != Some(entity);
    #[cfg(target_os = "linux")]
    if fresh {
        super::platform::enable_monitor_events(native);
    }
    let backend_monitor_count = monitors.iter().count();
    let refresh = fresh
        || options.refresh
        || options.request.is_some()
        || backend_monitor_count != desktop.backend_monitor_count
        || desktop
            .last_poll
            .is_none_or(|t| now.duration_since(t) >= Duration::from_secs(5));
    if refresh {
        options.outputs = desktop.enumerate(handles, monitors, native);
        options.refresh = false;
        desktop.last_poll = Some(now);
        desktop.backend_monitor_count = backend_monitor_count;
    }
    if options.outputs.is_empty() {
        return;
    }
    if fresh {
        desktop.window = Some(entity);
        desktop.active = None;
        desktop.pending = None;
        desktop.last_settings = None;
    }
    if !refresh
        && desktop.pending.is_none()
        && options.request.is_none()
        && desktop
            .active
            .is_some_and(|e| desktop.entities.contains(&e))
        && desktop.last_settings == Some((settings.fullscreen, settings.window_size))
    {
        return;
    }
    let current = native.current_monitor();
    let actual = desktop.entities.iter().copied().find(|e| {
        handles
            .find_entity(*e)
            .as_ref()
            .is_some_and(|h| Some(h) == current.as_ref())
    });
    #[cfg(target_os = "linux")]
    let actual = actual.or_else(|| {
        if desktop.wayland {
            return None;
        }
        let pos = native.outer_position().ok()?;
        let size = native.outer_size();
        let index =
            display::output_at_window(&options.outputs, [pos.x, pos.y], [size.width, size.height])?;
        desktop.entities.get(index).copied()
    });
    if let Some(pending) = desktop.pending.as_mut() {
        let target = pending.target;
        let connected = desktop.entities.contains(&target);
        if let Some(placement) = pending.retry_placement(now, connected, actual == Some(target)) {
            // An X11 manager can replace the pre-map position while decorating the window.
            // Once it has settled, send one native request even if Bevy cached that position.
            let (pos, size) = placement.fit(native);
            native.set_outer_position(winit::dpi::PhysicalPosition::new(pos[0], pos[1]));
            let _ = native.request_inner_size(winit::dpi::PhysicalSize::new(size[0], size[1]));
            return;
        }
        let since = pending.since;
        let choice = pending.choice.clone();
        let requested = if choice.fullscreen {
            choice.preference.exclusive.map_or(
                display::WindowMode::Borderless,
                display::WindowMode::Exclusive,
            )
        } else {
            display::WindowMode::Windowed
        };
        if !refresh
            && desktop
                .last_probe
                .is_some_and(|at| now.duration_since(at) < Duration::from_millis(120))
        {
            return;
        }
        desktop.last_probe = Some(now);
        let reported = match native.fullscreen() {
            Some(Fullscreen::Exclusive(v)) => display::WindowMode::Exclusive(mode(
                v.size().width,
                v.size().height,
                v.refresh_rate_millihertz(),
            )),
            Some(Fullscreen::Borderless(_)) => display::WindowMode::Borderless,
            None => display::WindowMode::Windowed,
        };
        let surface = native.inner_size();
        let bounds = current.as_ref().map_or(surface, |output| output.size());
        let observed = display::observed_mode(
            reported,
            [surface.width, surface.height],
            [bounds.width, bounds.height],
            super::platform::wm_fullscreen(native),
        );
        let confirmation = display::confirm(
            desktop.entities.contains(&target),
            actual == Some(target),
            requested,
            observed,
            now.duration_since(since) >= Duration::from_secs(4),
        );
        if confirmation == display::Confirmation::Applied {
            if settings.display.as_ref() != Some(&choice.preference)
                || settings.fullscreen != choice.fullscreen
            {
                settings.display = Some(choice.preference);
                settings.fullscreen = choice.fullscreen;
            }
            desktop.active = actual;
            desktop.last_settings = Some((settings.fullscreen, settings.window_size));
            desktop.pending = None;
        } else if confirmation == display::Confirmation::Disconnected {
            desktop.pending = None;
            desktop.active = None;
            desktop.last_settings = None;
        } else if confirmation == display::Confirmation::Rejected {
            options.notice = Some("The window system did not confirm the requested display mode.");
            warn!(
                "Display change to {:?} was not confirmed",
                choice.preference.monitor
            );
            desktop.active = actual;
            if let Some(index) =
                actual.and_then(|e| desktop.entities.iter().position(|&id| id == e))
            {
                // A compositor may place a window on another output or reject an exclusive mode.
                // Save the state it actually granted, including after a disconnected-output fallback.
                let exclusive = match observed {
                    display::WindowMode::Exclusive(m) => Some(m),
                    _ => None,
                };
                settings.display = Some(DisplayPreference {
                    monitor: options.outputs[index].id.clone(),
                    exclusive,
                });
                settings.fullscreen = observed != display::WindowMode::Windowed;
            }
            desktop.pending = None;
            desktop.last_settings = Some((settings.fullscreen, settings.window_size));
            // Resynchronise Bevy's request with the window's actual mode.
            win.mode = match observed {
                display::WindowMode::Borderless => {
                    WindowMode::BorderlessFullscreen(MonitorSelection::Current)
                }
                display::WindowMode::Exclusive(_) => {
                    WindowMode::Fullscreen(MonitorSelection::Current, VideoModeSelection::Current)
                }
                display::WindowMode::Windowed => WindowMode::Windowed,
            };
        } else {
            return;
        }
    }
    let explicit = options.request.take();
    let lost = desktop.lost_output(&options.outputs, settings.display.as_ref(), refresh);
    let config = (settings.fullscreen, settings.window_size);
    if !fresh && !lost && desktop.last_settings == Some(config) && explicit.is_none() {
        // Track a compositor or manual window move for the next hot-unplug.
        if actual.is_some() {
            desktop.active = actual;
        }
        return;
    }
    let saved = explicit
        .as_ref()
        .map(|c| &c.preference)
        .or(settings.display.as_ref());
    let matched = saved.and_then(|p| display::locate(&options.outputs, &p.monitor));
    if explicit.is_some() && matched.is_none() {
        options.notice = Some("The selected monitor is no longer available.");
        return;
    }
    let legacy = if fresh && saved.is_none() {
        desktop.legacy_adapter.as_deref().and_then(|adapter| {
            let found = desktop.entities.iter().position(|entity| {
                handles.find_entity(*entity).and_then(|h| h.name())
                    .is_some_and(|name| name.eq_ignore_ascii_case(adapter))
            });
            if found.is_none() {
                warn!("A2FOExtensions display {adapter:?} is unavailable; selecting the default output");
            }
            found
        })
    } else {
        None
    };
    let index = matched
        .or(legacy)
        .or_else(|| display::preferred(&options.outputs, None))
        .expect("nonempty outputs");
    if lost || saved.is_some() && matched.is_none() {
        warn!(
            "Saved or active monitor disconnected; selecting {:?}",
            options.outputs[index].id
        );
    }
    let target = desktop.entities[index];
    let output = options.outputs[index].clone();
    let fullscreen = explicit
        .as_ref()
        .map_or(settings.fullscreen, |c| c.fullscreen);
    let mut exclusive = saved.and_then(|p| p.exclusive);
    if exclusive.is_some_and(|m| !output.modes.contains(&m) || desktop.wayland) {
        if explicit.is_some() {
            options.notice = Some("The selected display mode is unavailable.");
            return;
        }
        warn!("Saved exclusive mode unavailable; using the desktop mode");
        exclusive = None;
    }
    let choice = DisplayRequest {
        preference: DisplayPreference {
            monitor: output.id.clone(),
            exclusive,
        },
        fullscreen,
    };
    let select = MonitorSelection::Entity(target);
    desktop.last_settings = Some(config);
    let mut x11_placement = None;
    if fullscreen {
        if native.fullscreen().is_none() {
            let size = native.inner_size();
            desktop.restore = Some([size.width, size.height]);
        }
        if let Some(m) = exclusive {
            let Some(video) = monitors
                .get(target)
                .ok()
                .and_then(|(_, o)| {
                    o.video_modes
                        .iter()
                        .filter(|v| {
                            mode(
                                v.physical_size.x,
                                v.physical_size.y,
                                v.refresh_rate_millihertz,
                            ) == m
                        })
                        .max_by_key(|v| v.bit_depth)
                })
                .copied()
            else {
                options.notice = Some("The selected display mode is unavailable.");
                return;
            };
            win.mode = WindowMode::Fullscreen(select, VideoModeSelection::Specific(video));
        } else {
            win.mode = WindowMode::BorderlessFullscreen(select);
        }
    } else {
        if desktop.wayland && explicit.is_some() && actual != Some(target) {
            options.notice = Some(
                "Move the window to the selected monitor using your compositor, then apply again.",
            );
            return;
        }
        win.mode = WindowMode::Windowed;
        let inner = native.inner_size();
        let size = settings
            .window_size
            .dimensions()
            .map(|(w, h)| [w, h])
            .or_else(|| native.fullscreen().and(desktop.restore))
            .unwrap_or([inner.width, inner.height]);
        let (origin, bounds) = handles
            .find_entity(target)
            .and_then(|h| super::platform::work_area(&h, desktop.wayland))
            .unwrap_or((output.id.origin, output.id.size));
        let placement = WindowedPlacement {
            origin,
            bounds,
            client: size,
        };
        let (pos, size) = placement.fit(native);
        // A legacy Automatic configuration leaves the initial window manager placement intact.
        if explicit.is_some()
            || lost
            || actual != Some(target)
            || settings.display.is_some() && fresh
            || config.1.dimensions().is_some()
            || native.fullscreen().is_some()
        {
            win.set_maximized(false);
            if !desktop.wayland {
                win.position = WindowPosition::At(IVec2::from_array(pos));
                if matches!(
                    native.display_handle().map(|h| h.as_raw()),
                    Ok(RawDisplayHandle::Xlib(_) | RawDisplayHandle::Xcb(_))
                ) {
                    x11_placement = Some(placement);
                }
            }
            win.resolution.set_physical_resolution(size[0], size[1]);
        }
    }
    desktop.active = Some(target);
    options.notice = Some(
        "Some display and graphics settings may not update correctly until the game is restarted.",
    );
    desktop.pending = Some(Pending {
        choice,
        target,
        since: now,
        x11_placement,
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unplug_recovers_saved_settings_after_the_manager_moved_the_window() {
        let id = |name: &str, x| MonitorId {
            device: None,
            name: name.into(),
            origin: [x, 0],
            size: [1280, 900],
            ordinal: 0,
        };
        let choice = DisplayPreference {
            monitor: id("Detached", 1280),
            exclusive: None,
        };
        let output = Output {
            id: id("Remaining", 0),
            primary: true,
            native_size: None,
            modes: vec![],
        };
        let desktop = Desktop {
            entities: vec![Entity::PLACEHOLDER],
            active: Some(Entity::PLACEHOLDER),
            ..Default::default()
        };
        let outputs = [output];
        assert!(desktop.lost_output(&outputs, Some(&choice), true));
        assert!(!desktop.lost_output(&outputs, Some(&choice), false));
        let fallback = DisplayPreference {
            monitor: outputs[0].id.clone(),
            exclusive: None,
        };
        assert!(!desktop.lost_output(&outputs, Some(&fallback), true));
    }

    #[test]
    fn pending_x11_window_placement_retries_only_while_off_the_connected_target() {
        let now = Instant::now();
        let settled = now + Duration::from_secs(1);
        let mut pending = Pending {
            choice: DisplayRequest {
                preference: DisplayPreference {
                    monitor: MonitorId {
                        device: None,
                        name: "Virtual-1".into(),
                        origin: [1280, 0],
                        size: [1280, 900],
                        ordinal: 1,
                    },
                    exclusive: None,
                },
                fullscreen: false,
            },
            target: Entity::PLACEHOLDER,
            since: now,
            x11_placement: Some(WindowedPlacement {
                origin: [1280, 0],
                bounds: [1280, 900],
                client: [1024, 768],
            }),
        };
        assert!(pending.retry_placement(now, true, false).is_none());
        assert!(pending.retry_placement(settled, false, false).is_none());
        assert!(pending.retry_placement(settled, true, true).is_none());
        assert_eq!(
            pending
                .retry_placement(settled, true, false)
                .unwrap()
                .origin,
            [1280, 0]
        );
        assert!(
            pending
                .retry_placement(settled + Duration::from_secs(1), true, false)
                .is_none()
        );
        assert_eq!(pending.since, settled);
    }
}
