//! Which graphics adapter counts as one.

/// Is this a CPU/software rasteriser (WARP, llvmpipe, SwiftShader, ...)?
/// Those render frames far too slowly to be a useful bench, so they count as
/// "no GPU".
pub fn is_software_adapter(kind: impl std::fmt::Debug, name: &str) -> bool {
    // bevy does not re-export wgpu's `DeviceType`; its Debug name is `Cpu`.
    let n = name.to_ascii_lowercase();
    format!("{kind:?}") == "Cpu"
        || ["warp", "llvmpipe", "swiftshader", "lavapipe", "microsoft basic render"].iter().any(|s| n.contains(s))
}
