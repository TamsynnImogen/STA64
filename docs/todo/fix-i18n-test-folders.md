# The i18n tests of `sta64_shared` get a folder each

## Follow-ups

- [ ] `native_keys_load_from_layers_with_literal_fallback` and `tooltip_native_entries_win_and_only_missing_entries_fall_back` failed 3 times in 3000 runs on a busy machine; the message was not kept, and more than 24,000 later runs passed. Both write files into the system's temporary folder. A clash of folder names is ruled out now, but was too rare to explain it; a moment without space there is possible, not shown. If one fails again, keep its message.
