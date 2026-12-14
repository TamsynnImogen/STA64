# PR #2006: Keep managed mod approvals tied to reviewed releases and mounted parents

Evidence grade: measured with disposable keys and synthetic archives on Linux. This changes the desktop helper only. It makes no assertion about original game behaviour.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Managed mod approval | All with a managed library | A catalogue refresh or backup swap could change the target after review | Match the displayed installed content, pinned key and release or backup before acting | Preserve the player's choice across dialogs |
| Managed mount compatibility | All with a managed library | A different info.ini parent could pass the manifest check | Also retain the parent, standalone flag, map inheritance, settings directory, asset version and explicit mount kind. Reject ambiguous providers | Preserve mount and settings selection |
| Concurrent access and recovery | Desktop | Two helpers could write the library at once, and an unreadable catalogue hid local rollback | Serialize library operations and preference writes and keep verified rollback available offline | Protect pending changes and recovery |
