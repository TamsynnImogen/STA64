# PR #2924: Display panel metadata

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Monitor picker resolution | Windows and macOS | The picker used the current desktop resolution even when a separate native timing was available. | On Windows a uniquely identified active target supplies its friendly name and preferred dimensions. On macOS a native-flagged Core Graphics mode supplies physical pixel dimensions. | Identify the panel when the desktop is running at a different scale or resolution. |

The operating system still grants window modes. A read-only summary may be unavailable on a remote session or when several panels mirror a single desktop source. The picker then uses its existing monitor description. Physical confirmation is tracked in #2231.
