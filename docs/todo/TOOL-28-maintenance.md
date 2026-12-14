# [TOOL-28] Desktop maintenance and reporting (#1992)

## Needs your check

- [?] On clean Windows and Linux accounts, launch the packaged game directly. Check all menu layouts, the default browser, report preview, folder opening and clipboard. Quit normally, then interrupt the helper and game and check next-launch recovery.
- [?] Test signed full updates on each target with disposable keys, including a failed graphics startup, offline retry, a power interruption and rollback. Confirm saves, mods and older installations are intact.
- [?] Both maintainers review proposed ADR 0014, the optional update table and managed-library restrictions.

## Follow-ups

- [ ] Provision the private HTTPS feed, verify the signing and revocation procedure and test actual release binaries. Keep installation opt-in.
- [ ] Review relay abuse handling, privacy and retention before provisioning the GitHub App and enabling submissions. Exercise retries in a test repository.
- [ ] Repeat the synthetic save and peer refusal checks with a reviewed publisher archive and two live peers. Exercise simultaneous upgrades on Windows. Keep the managed library and dependency restrictions until reviewed.
