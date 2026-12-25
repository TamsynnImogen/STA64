# TODO: settings-detail-five

- [x] Settings file: a file whose `version` is newer than `VERSION` does not set `file_version` in `Stored::parse` (`crates/sta64_ui/src/ui/settings.rs`, the `Ok(v) if v > VERSION` arm), so it is migrated as version 1 and its `graphics_detail` 2 becomes 4, 3 and 4 become the default. Fix: set `file_version = v` in that arm too (or `v.max(...)`), and extend the test with a `version = 9` file keeping `graphics_detail = 3`. (fix: the newer-version arm sets `file_version`; a version 9 file keeps its value, tested)
