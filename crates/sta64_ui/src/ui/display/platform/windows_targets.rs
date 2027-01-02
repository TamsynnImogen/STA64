//! Query metadata once per display enumeration. A cloned desktop has one source
//! with several targets and cannot be given a single physical panel size.
use std::{collections::BTreeMap, mem::size_of, ptr};
use windows_sys::Win32::{
    Devices::Display::*,
    Foundation::{ERROR_SUCCESS, LUID},
};

use super::Identity;

pub(in crate::ui::display) struct Target {
    name: String,
    size: Option<[u32; 2]>,
}

impl Target {
    pub(in crate::ui::display) fn enrich(self, mut output: Identity) -> Identity {
        if !self.name.is_empty() {
            output.label = self.name;
        }
        output.native_size = self.size;
        output
    }
}

fn header<T>(
    kind: DISPLAYCONFIG_DEVICE_INFO_TYPE,
    adapter: LUID,
    id: u32,
) -> DISPLAYCONFIG_DEVICE_INFO_HEADER {
    DISPLAYCONFIG_DEVICE_INFO_HEADER {
        r#type: kind,
        size: size_of::<T>() as u32,
        adapterId: adapter,
        id,
    }
}

fn wide(text: &[u16]) -> String {
    String::from_utf16_lossy(
        &text[..text
            .iter()
            .position(|&unit| unit == 0)
            .unwrap_or(text.len())],
    )
}

fn target(path: DISPLAYCONFIG_PATH_INFO) -> Option<(String, Target)> {
    let source = path.sourceInfo;
    let output = path.targetInfo;
    // All three records begin with the sized header used by the Windows API.
    let mut source_name = DISPLAYCONFIG_SOURCE_DEVICE_NAME {
        header: header::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>(
            DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
            source.adapterId,
            source.id,
        ),
        ..Default::default()
    };
    if unsafe { DisplayConfigGetDeviceInfo(&mut source_name.header) } != 0 {
        return None;
    }
    let mut device = DISPLAYCONFIG_TARGET_DEVICE_NAME {
        header: header::<DISPLAYCONFIG_TARGET_DEVICE_NAME>(
            DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
            output.adapterId,
            output.id,
        ),
        ..Default::default()
    };
    let name = if unsafe { DisplayConfigGetDeviceInfo(&mut device.header) } == 0 {
        wide(&device.monitorFriendlyDeviceName)
    } else {
        String::new()
    };
    let mut preferred = DISPLAYCONFIG_TARGET_PREFERRED_MODE {
        header: header::<DISPLAYCONFIG_TARGET_PREFERRED_MODE>(
            DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_PREFERRED_MODE,
            output.adapterId,
            output.id,
        ),
        ..Default::default()
    };
    let ok = unsafe { DisplayConfigGetDeviceInfo(&mut preferred.header) } == 0;
    let size = (ok && preferred.width > 0 && preferred.height > 0)
        .then_some([preferred.width, preferred.height]);
    Some((wide(&source_name.viewGdiDeviceName), Target { name, size }))
}

pub(in crate::ui::display) fn active() -> BTreeMap<String, Option<Target>> {
    let flags = QDC_ONLY_ACTIVE_PATHS;
    let (mut npaths, mut nmodes) = (0, 0);
    // Hotplug can invalidate these counts between calls. If it does, winit's
    // description serves this refresh and the next enumeration retries.
    if unsafe { GetDisplayConfigBufferSizes(flags, &mut npaths, &mut nmodes) } != ERROR_SUCCESS
        || npaths == 0
        || nmodes == 0
    {
        return BTreeMap::new();
    }
    let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); npaths as usize];
    let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); nmodes as usize];
    if unsafe {
        QueryDisplayConfig(
            flags,
            &mut npaths,
            paths.as_mut_ptr(),
            &mut nmodes,
            modes.as_mut_ptr(),
            ptr::null_mut(),
        )
    } != ERROR_SUCCESS
    {
        return BTreeMap::new();
    }
    paths.truncate(npaths as usize);
    unique_sources(paths.into_iter().filter_map(target))
}

fn unique_sources(
    panels: impl IntoIterator<Item = (String, Target)>,
) -> BTreeMap<String, Option<Target>> {
    let mut outputs = BTreeMap::new();
    for (source, panel) in panels {
        outputs
            .entry(source)
            .and_modify(|existing| *existing = None)
            .or_insert(Some(panel));
    }
    outputs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mirrored_targets_keep_backend_metadata_but_independent_panels_keep_their_preferred_size() {
        let panel = |name: &str, size| Target {
            name: name.to_owned(),
            size,
        };
        let mut found = unique_sources([
            ("A".into(), panel("First", Some([2560, 1440]))),
            ("B".into(), panel("Separate", Some([3840, 2160]))),
            ("A".into(), panel("Clone", Some([1920, 1080]))),
        ]);
        assert!(found.remove("A").unwrap().is_none());
        let existing = Identity {
            device: Some("stable-id".into()),
            label: "Output B".into(),
            native_size: None,
        };
        let result = found.remove("B").flatten().unwrap().enrich(existing);
        assert_eq!(result.native_size, Some([3840, 2160]));
        assert_eq!(result.label, "Separate");
        assert_eq!(result.device.as_deref(), Some("stable-id"));
    }
}
