//! Small additions to the monitor description where winit has no portable API.
use winit::monitor::MonitorHandle;

#[cfg(windows)]
pub(super) mod windows_targets;

pub(super) struct Identity {
    pub device: Option<String>,
    pub label: String,
    pub native_size: Option<[u32; 2]>,
}

type Area = ([i32; 2], [u32; 2]);

/// Winit subscribes to RandR with XCB but receives events through Xlib.
/// Opening the extension on that same Display installs its Xlib event decoder.
#[cfg(target_os = "linux")]
pub(super) fn enable_monitor_events(window: &winit::window::Window) {
    use winit::raw_window_handle::{HasDisplayHandle, RawDisplayHandle};
    let Ok(RawDisplayHandle::Xlib(handle)) = window.display_handle().map(|h| h.as_raw()) else {
        return;
    };
    let (Some(display), Ok(randr)) = (handle.display, x11_dl::xrandr::Xrandr::open()) else {
        return;
    };
    let (mut event, mut error) = (0, 0);
    // The raw Display belongs to this live winit window on its event-loop thread.
    unsafe { (randr.XRRQueryExtension)(display.as_ptr().cast(), &mut event, &mut error) };
}

#[cfg(target_os = "linux")]
pub(super) fn identity(handle: &MonitorHandle) -> Identity {
    let name = handle.name().unwrap_or_default();
    let connector = std::fs::read_dir("/sys/class/drm")
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .find(|e| {
            e.file_name()
                .to_str()
                .and_then(|s| s.split_once('-'))
                .is_some_and(|(_, port)| port == name)
        });
    let edid = connector.and_then(|c| std::fs::read(c.path().join("edid")).ok());
    if let Some(data) = edid.as_deref().filter(|b| {
        b.len() >= 128
            && b[..8] == [0, 255, 255, 255, 255, 255, 255, 0]
            && b[..128].iter().fold(0u8, |a, b| a.wrapping_add(*b)) == 0
    }) {
        let product = u32::from_be_bytes(data[8..12].try_into().unwrap());
        let serial = u32::from_le_bytes(data[12..16].try_into().unwrap());
        let descriptor = |tag| {
            data[54..126]
                .chunks_exact(18)
                .find(|b| b[..4] == [0, 0, 0, tag])
                .and_then(|b| std::str::from_utf8(&b[5..18]).ok())
                .map(str::trim)
                .filter(|s| !s.is_empty() && s.bytes().all(|c| c.is_ascii_graphic() || c == b' '))
        };
        let device = descriptor(255)
            .map(|s| format!("edid:{product:x}:{s}"))
            .or_else(|| {
                (serial != 0 && serial != u32::MAX).then(|| format!("edid:{product:x}:{serial:x}"))
            });
        let label =
            descriptor(252).map_or_else(|| name.clone(), |model| format!("{model} ({name})"));
        // EDID base block: the preferred detailed timing describes the native
        // format if the preferred-timing flag and a pixel clock are present.
        let t = &data[54..72];
        let preferred = data[24] & 2 != 0 && (t[0] != 0 || t[1] != 0);
        let width = u32::from(t[2]) + (u32::from(t[4] >> 4) << 8);
        let height = u32::from(t[5]) + (u32::from(t[7] >> 4) << 8);
        let native_size = (preferred && width != 0 && height != 0).then_some([width, height]);
        return Identity {
            device,
            label,
            native_size,
        };
    }
    Identity {
        device: None,
        label: name,
        native_size: None,
    }
}

#[cfg(target_os = "linux")]
pub(super) fn work_area(handle: &MonitorHandle, wayland: bool) -> Option<Area> {
    use x11rb::{
        connection::Connection,
        protocol::xproto::{AtomEnum, ConnectionExt},
    };
    if wayland {
        return None;
    }
    let (conn, screen) = x11rb::connect(None).ok()?;
    let root = conn.setup().roots.get(screen)?.root;
    let property = |name: &[u8], offset, len| {
        let atom = conn.intern_atom(true, name).ok()?.reply().ok()?.atom;
        if atom == 0 {
            return None;
        }
        let reply = conn
            .get_property(false, root, atom, AtomEnum::CARDINAL, offset, len)
            .ok()?
            .reply()
            .ok()?;
        Some(reply.value32()?.collect::<Vec<_>>())
    };
    let desktop = *property(b"_NET_CURRENT_DESKTOP", 0, 1)?.first()?;
    let a = property(b"_NET_WORKAREA", desktop.checked_mul(4)?, 4)?;
    let &[x, y, w, h] = a.as_slice() else {
        return None;
    };
    let p = handle.position();
    let s = handle.size();
    let left = i64::from(x as i32).max(i64::from(p.x));
    let top = i64::from(y as i32).max(i64::from(p.y));
    let right = (i64::from(x as i32) + i64::from(w)).min(i64::from(p.x) + i64::from(s.width));
    let bottom = (i64::from(y as i32) + i64::from(h)).min(i64::from(p.y) + i64::from(s.height));
    (right > left && bottom > top).then(|| {
        (
            [left as i32, top as i32],
            [(right - left) as u32, (bottom - top) as u32],
        )
    })
}

/// Query the window-manager property because winit's X11 fullscreen getter returns
/// the last request even on an X server without a window manager.
#[cfg(target_os = "linux")]
pub(super) fn wm_fullscreen(window: &winit::window::Window) -> Option<bool> {
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use x11rb::protocol::xproto::{AtomEnum, ConnectionExt};
    let id = match window.window_handle().ok()?.as_raw() {
        RawWindowHandle::Xlib(h) => u32::try_from(h.window).ok()?,
        RawWindowHandle::Xcb(h) => h.window.get(),
        _ => return None,
    };
    let (conn, _) = x11rb::connect(None).ok()?;
    let atom = |name: &[u8]| Some(conn.intern_atom(true, name).ok()?.reply().ok()?.atom);
    let state = atom(b"_NET_WM_STATE")?;
    let fullscreen = atom(b"_NET_WM_STATE_FULLSCREEN")?;
    if state == 0 || fullscreen == 0 {
        return Some(false);
    }
    let reply = conn
        .get_property(false, id, state, AtomEnum::ATOM, 0, 128)
        .ok()?
        .reply()
        .ok()?;
    Some(
        reply
            .value32()
            .is_some_and(|mut values| values.any(|v| v == fullscreen)),
    )
}

#[cfg(not(target_os = "linux"))]
pub(super) fn wm_fullscreen(_: &winit::window::Window) -> Option<bool> {
    None
}

#[cfg(target_os = "windows")]
pub(super) fn identity(handle: &MonitorHandle) -> Identity {
    use windows_sys::Win32::Graphics::Gdi::{DISPLAY_DEVICEW, EnumDisplayDevicesW};
    use winit::platform::windows::MonitorHandleExtWindows;
    let adapter = handle.native_id();
    let wide: Vec<_> = adapter.encode_utf16().chain(Some(0)).collect();
    let mut device = DISPLAY_DEVICEW {
        cb: std::mem::size_of::<DISPLAY_DEVICEW>() as u32,
        ..Default::default()
    };
    // Both buffers are valid for the call. EDD_GET_DEVICE_INTERFACE_NAME requests a device path.
    if unsafe { EnumDisplayDevicesW(wide.as_ptr(), 0, &mut device, 1) } != 0 {
        let value = |s: &[u16]| {
            String::from_utf16_lossy(&s[..s.iter().position(|&c| c == 0).unwrap_or(s.len())])
        };
        let id = value(&device.DeviceID);
        let label = value(&device.DeviceString);
        return Identity {
            device: (!id.is_empty()).then_some(id),
            label: if label.is_empty() { adapter } else { label },
            native_size: None,
        };
    }
    Identity {
        device: None,
        label: adapter,
        native_size: None,
    }
}

#[cfg(target_os = "windows")]
pub(super) fn work_area(handle: &MonitorHandle, _: bool) -> Option<Area> {
    use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITORINFO};
    use winit::platform::windows::MonitorHandleExtWindows;
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // GetMonitorInfoW writes the sized output structure for this live monitor handle.
    if unsafe { GetMonitorInfoW(handle.hmonitor() as _, &mut info) } == 0 {
        return None;
    }
    let r = info.rcWork;
    Some((
        [r.left, r.top],
        [
            r.right.checked_sub(r.left)?.try_into().ok()?,
            r.bottom.checked_sub(r.top)?.try_into().ok()?,
        ],
    ))
}

#[cfg(target_os = "macos")]
pub(super) fn identity(handle: &MonitorHandle) -> Identity {
    use core_foundation::{
        base::TCFType,
        string::CFString,
        uuid::{CFUUID, CFUUIDCreateString, CFUUIDRef},
    };
    use winit::platform::macos::MonitorHandleExtMacOS;
    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGDisplayCreateUUIDFromDisplayID(display: u32) -> CFUUIDRef;
    }
    // These Create functions return retained objects. TCFType releases both on return.
    let id = unsafe {
        let ptr = CGDisplayCreateUUIDFromDisplayID(handle.native_id());
        if ptr.is_null() {
            None
        } else {
            let uuid = CFUUID::wrap_under_create_rule(ptr);
            let text = CFUUIDCreateString(std::ptr::null(), uuid.as_concrete_TypeRef());
            (!text.is_null()).then(|| CFString::wrap_under_create_rule(text).to_string())
        }
    };
    // Older macOS versions lack localizedName. The event-loop thread owns the screen access.
    use objc2::{runtime::NSObjectProtocol, sel};
    let label = handle
        .ns_screen()
        .and_then(|ptr| unsafe {
            let screen = ptr.cast::<objc2_app_kit::NSScreen>().as_ref()?;
            screen
                .respondsToSelector(sel!(localizedName))
                .then(|| screen.localizedName().to_string())
        })
        .or_else(|| handle.name())
        .unwrap_or_default();
    Identity {
        device: id,
        label,
        native_size: native_panel_size(handle.native_id()),
    }
}

/// The IOGraphics native-mode bit distinguishes the panel timing from scaled desktop modes.
#[cfg(target_os = "macos")]
fn native_panel_size(display: u32) -> Option<[u32; 2]> {
    use core_foundation::{
        array::{CFArray, CFArrayRef},
        base::TCFType,
    };
    use std::ffi::c_void;
    const NATIVE_MODE: u32 = 0x0200_0000;
    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGDisplayCopyAllDisplayModes(display: u32, options: *const c_void) -> CFArrayRef;
        fn CGDisplayModeGetIOFlags(mode: *const c_void) -> u32;
        fn CGDisplayModeGetPixelWidth(mode: *const c_void) -> usize;
        fn CGDisplayModeGetPixelHeight(mode: *const c_void) -> usize;
    }
    // The Copy function returns a retained array. It owns the borrowed mode references
    // for the whole iteration, including on early return.
    let ptr = unsafe { CGDisplayCopyAllDisplayModes(display, std::ptr::null()) };
    if ptr.is_null() {
        return None;
    }
    let modes: CFArray = unsafe { CFArray::wrap_under_create_rule(ptr) };
    modes.iter().find_map(|mode| unsafe {
        let mode = *mode;
        if CGDisplayModeGetIOFlags(mode) & NATIVE_MODE == 0 {
            return None;
        }
        let w = u32::try_from(CGDisplayModeGetPixelWidth(mode)).ok()?;
        let h = u32::try_from(CGDisplayModeGetPixelHeight(mode)).ok()?;
        (w > 0 && h > 0).then_some([w, h])
    })
}

#[cfg(target_os = "macos")]
pub(super) fn work_area(handle: &MonitorHandle, _: bool) -> Option<Area> {
    use winit::platform::macos::MonitorHandleExtMacOS;
    // Winit supplies a live NSScreen for this output. Called on the event-loop thread.
    let screen = unsafe { (handle.ns_screen()? as *const objc2_app_kit::NSScreen).as_ref()? };
    let frame = screen.frame();
    let area = screen.visibleFrame();
    let p = handle.position();
    let scale = handle.scale_factor();
    let x = ((area.origin.x - frame.origin.x) * scale).round() as i32;
    let y = ((frame.origin.y + frame.size.height - area.origin.y - area.size.height) * scale)
        .round() as i32;
    Some((
        [p.x.saturating_add(x), p.y.saturating_add(y)],
        [
            (area.size.width * scale).round() as u32,
            (area.size.height * scale).round() as u32,
        ],
    ))
}
