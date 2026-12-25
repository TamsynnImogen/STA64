# INT-10: `sta64_ui` becomes a crate

- [ ] On Windows and macOS, `-p sta64` turns on more features of system crates (`windows`, two `objc2` crates) than the other client crates do, probably through the audio library, so part of Bevy can still be built twice there when switching `-p` (ADR 0016 K7; read from the dependency tree, not built).
