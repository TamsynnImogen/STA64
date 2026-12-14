# PR #1998: Harden offline reporting, session recovery and signed desktop trials

Evidence grade: measured with synthetic child processes, Linux desktop packages in a virtual display, loopback HTTPS and local mocks. Windows runtime and original-engine behaviour are unmeasured.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Report drafts | Desktop, all six | Closing the tab loses the form | Save text locally for seven days by default, configurable to 0–30. Recover on refresh or reopen. Never retain attachments, contact field or consent | Keep reproduction details through an interruption |
| Diagnostic exports | Desktop, all six | Browser only, 64 KiB log | Offline CLI preview and explicit ZIP save, labelled truncation and optional 256 KiB tail | Include lead-up to noisy failures without silently expanding reports |
| Engine updates | Desktop, all six | One shared version history, three updates signal success | Bootstrap-specific pointers, exclusive staging and expiring requests. Require a GPU, menu readiness for front-end launches and matching build identities | Isolate separate installs and avoid committing a failed startup |
| Relay retries | Optional server | Changing diagnostic data creates a new request | Keyed fingerprint of the form, profile and build, with fresh log excerpts ignored | Avoid duplicate issues on retry |
