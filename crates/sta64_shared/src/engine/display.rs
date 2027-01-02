//! Desktop output identity and placement, expressed in physical pixels.
//! These describe an output for one window, independently of cameras and HUD data.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MonitorId {
    pub device: Option<String>,
    pub name: String,
    pub origin: [i32; 2],
    pub size: [u32; 2],
    pub ordinal: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Mode {
    pub width: u32,
    pub height: u32,
    pub millihertz: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowMode {
    Windowed,
    Borderless,
    Exclusive(Mode),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Confirmation {
    Pending,
    Applied,
    Disconnected,
    Rejected,
}

/// Some backends immediately echo a fullscreen request. The actual surface and,
/// on X11, the window manager state distinguish a grant from an ignored request.
pub fn observed_mode(
    reported: WindowMode,
    surface: [u32; 2],
    desktop: [u32; 2],
    wm_fullscreen: Option<bool>,
) -> WindowMode {
    let bounds = match reported {
        WindowMode::Exclusive(mode) => [mode.width, mode.height],
        _ => desktop,
    };
    let covers_output = surface
        .into_iter()
        .zip(bounds)
        .all(|(a, b)| a.abs_diff(b) <= 1);
    match (wm_fullscreen, reported, covers_output) {
        (Some(false), _, _) => WindowMode::Windowed,
        (Some(true), WindowMode::Windowed, _) => WindowMode::Borderless,
        (_, WindowMode::Exclusive(_) | WindowMode::Borderless, false) => WindowMode::Windowed,
        _ => reported,
    }
}

/// Native backends may acknowledge asynchronously or place a window elsewhere.
pub fn confirm(
    connected: bool,
    on_target: bool,
    request: WindowMode,
    observed: WindowMode,
    expired: bool,
) -> Confirmation {
    if !connected {
        Confirmation::Disconnected
    } else if on_target && request == observed {
        Confirmation::Applied
    } else if expired {
        Confirmation::Rejected
    } else {
        Confirmation::Pending
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DisplayPreference {
    pub monitor: MonitorId,
    /// None selects the desktop mode. Used only in fullscreen.
    pub exclusive: Option<Mode>,
}

/// One request for the window managed by the current options page.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct DisplayRequest {
    pub preference: DisplayPreference,
    pub fullscreen: bool,
}

/// The options surface and the window adapter exchange only plain values.
/// Only the adapter publishes available modes and the outcome of a request.
#[derive(Default)]
pub struct DisplayOptions {
    pub outputs: Vec<Output>,
    pub refresh: bool,
    pub request: Option<DisplayRequest>,
    pub notice: Option<&'static str>,
}

impl DisplayPreference {
    pub fn decode(value: &str) -> Option<Self> {
        let p: Self = serde_json::from_str(value).ok()?;
        (p.monitor.size.iter().all(|&n| n > 0)
            && p.exclusive
                .is_none_or(|m| m.width > 0 && m.height > 0 && m.millihertz > 0))
        .then_some(p)
    }

    pub fn encode(&self) -> String {
        serde_json::to_string(self).expect("display preference contains only strings and integers")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output {
    pub id: MonitorId,
    pub primary: bool,
    pub native_size: Option<[u32; 2]>,
    pub modes: Vec<Mode>,
}

/// Device identity takes precedence over properties that change when docking.
/// For indistinguishable outputs use geometry, then the last known ordinal.
pub fn locate(outputs: &[Output], saved: &MonitorId) -> Option<usize> {
    outputs
        .iter()
        .enumerate()
        .filter_map(|(i, out)| {
            let id = &out.id;
            if saved.device.is_some() && id.device.is_some() && saved.device != id.device {
                return None;
            }
            let device = saved.device.is_some() && id.device == saved.device;
            if !device && (id.name != saved.name || id.name.is_empty() && id.size != saved.size) {
                return None;
            }
            Some((
                (
                    device,
                    id.origin == saved.origin,
                    id.size == saved.size,
                    id.ordinal == saved.ordinal,
                ),
                i,
            ))
        })
        .max_by_key(|(score, i)| (*score, std::cmp::Reverse(*i)))
        .map(|(_, i)| i)
}

pub fn preferred(outputs: &[Output], saved: Option<&MonitorId>) -> Option<usize> {
    saved
        .and_then(|id| locate(outputs, id))
        .or_else(|| outputs.iter().position(|o| o.primary))
        .or_else(|| (!outputs.is_empty()).then_some(0))
}

/// Infer an output only when one screen has the largest visible area of a window.
pub fn output_at_window(outputs: &[Output], origin: [i32; 2], size: [u32; 2]) -> Option<usize> {
    let mut best = None;
    let mut largest = 0;
    for (i, output) in outputs.iter().enumerate() {
        let overlap = |axis: usize| {
            let a = i64::from(origin[axis]);
            let b = i64::from(output.id.origin[axis]);
            ((a + i64::from(size[axis])).min(b + i64::from(output.id.size[axis])) - a.max(b)).max(0)
                as u64
        };
        let area = overlap(0) * overlap(1);
        if area > largest {
            largest = area;
            best = Some(i);
        } else if area == largest {
            best = None;
        }
    }
    best
}

/// Available bounds can include desktop panels if the backend has no work-area API.
/// Reserve the measured decoration margins before centring the client area.
pub fn placement(
    origin: [i32; 2],
    bounds: [u32; 2],
    client: [u32; 2],
    trim: [u32; 2],
) -> ([i32; 2], [u32; 2]) {
    let size = std::array::from_fn(|i| client[i].min(bounds[i].saturating_sub(trim[i])).max(1));
    let pos = std::array::from_fn(|i| {
        let margin = bounds[i].saturating_sub(size[i].saturating_add(trim[i])) / 2;
        (i64::from(origin[i]) + i64::from(margin)).clamp(i32::MIN.into(), i32::MAX.into()) as i32
    });
    (pos, size)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn output(x: i32, primary: bool) -> Output {
        Output {
            id: MonitorId {
                device: None,
                name: "Panel".into(),
                origin: [x, -200],
                size: [1920, 1080],
                ordinal: 0,
            },
            primary,
            native_size: None,
            modes: vec![],
        }
    }
    #[test]
    fn an_echoed_fullscreen_request_requires_a_granted_surface() {
        use WindowMode::{Borderless, Windowed};
        let bounds = [1440, 900];
        assert_eq!(
            observed_mode(Borderless, [1024, 768], bounds, None),
            Windowed
        );
        assert_eq!(
            observed_mode(Borderless, bounds, bounds, Some(false)),
            Windowed
        );
        assert_eq!(
            observed_mode(Windowed, bounds, bounds, Some(true)),
            Borderless
        );
        assert_eq!(
            observed_mode(Borderless, bounds, bounds, Some(true)),
            Borderless
        );
    }

    #[test]
    fn a_visible_window_identifies_only_an_unambiguous_live_output() {
        let screens = [output(-1920, false), output(0, true)];
        assert_eq!(output_at_window(&screens, [-100, 0], [640, 480]), Some(1));
        assert_eq!(output_at_window(&screens, [-320, 0], [640, 480]), None);
        assert_eq!(
            output_at_window(&screens, [i32::MAX, 0], [u32::MAX, 1]),
            None
        );
        assert_eq!(
            output_at_window(&screens[..1], [-1900, -150], [640, 480]),
            Some(0)
        );
        assert_eq!(
            output_at_window(
                &[screens[0].clone(), screens[0].clone()],
                [-1800, 0],
                [100, 100]
            ),
            None
        );
    }

    #[test]
    fn reorder_duplicate_names_and_disconnection() {
        let a = output(-1920, false);
        let b = output(0, true);
        let mut saved = a.id.clone();
        assert_eq!(locate(&[b.clone(), a.clone()], &saved), Some(1));
        saved.name = "Disconnected".into();
        assert_eq!(preferred(&[a.clone(), b], Some(&saved)), Some(1));
        assert_eq!(preferred(&[a], None), Some(0));
        assert_eq!(preferred(&[], Some(&saved)), None);
    }
    #[test]
    fn stable_device_survives_name_position_resolution_and_dpi_changes() {
        let mut a = output(0, false);
        a.id.device = Some("stable".into());
        let mut saved = a.id.clone();
        saved.name = "Old".into();
        saved.origin = [1280, 0];
        saved.size = [1280, 720];
        assert_eq!(locate(&[a], &saved), Some(0));
    }
    #[test]
    fn only_the_observed_output_resolution_and_refresh_confirm_exclusive_mode() {
        use WindowMode::*;
        let mode = Mode {
            width: 1920,
            height: 1080,
            millihertz: 59940,
        };
        let asked = Exclusive(mode);
        assert_eq!(
            confirm(true, true, asked, asked, false),
            Confirmation::Applied
        );
        assert_eq!(
            confirm(true, false, asked, asked, false),
            Confirmation::Pending
        );
        for observed in [
            Windowed,
            Borderless,
            Exclusive(Mode {
                millihertz: 60000,
                ..mode
            }),
        ] {
            assert_eq!(
                confirm(true, true, asked, observed, true),
                Confirmation::Rejected
            );
        }
        assert_eq!(
            confirm(false, false, asked, Windowed, false),
            Confirmation::Disconnected
        );
    }

    #[test]
    fn placement_clamps_decorated_window_on_negative_output() {
        assert_eq!(
            placement([-1920, -1080], [1920, 1080], [3840, 2160], [16, 40]),
            ([-1920, -1080], [1904, 1040])
        );
        assert_eq!(
            placement([-1920, 0], [1920, 1080], [1000, 600], [0, 0]),
            ([-1460, 240], [1000, 600])
        );
    }
}
