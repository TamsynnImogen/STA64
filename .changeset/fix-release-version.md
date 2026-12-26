---
"sta64": patch
---

Logs, saves, captures and multiplayer messages name the release you run (such as 1.0.3-alpha) instead of 0.1.0, and `sta64 --version` prints it. The `engine` requirement in a mod's `manifest.toml` is checked against that version too: `engine = "1.0"` now means STA64 1.0 or newer, and mods that loaded before still load.
