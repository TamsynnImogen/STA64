# PR #1852: Keep minimap footprints through the death animation

Evidence grade: static Armada II redraw trigger (#1846) and synthetic world views. Applying this to the shared minimap is a compatibility choice. Other engines have not been measured.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Map picture | Shared minimap | Dying objects vanished before removal. | Keep footprints and field circles until removal, even when rebuilding. | The original redraws on destruction. |
