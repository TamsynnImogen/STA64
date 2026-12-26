# Desktop maintenance (TOOL-28, alpha)

## For players

Windows and Linux packages contain two adjacent executables. Start STA64 as usual.
Keep both together. A bare development build without the helper still plays.
The main menu and pause menu offer **Report a Bug**. Options opens
**Maintenance settings**. Open the version indicator for release details or
**Mod updates** in the mod manager. The helper opens the default browser.
The local form needs loopback access and JavaScript but no internet connection.
On Linux install xdg-utils and the system OpenSSL runtime. Refreshing the tab
reconnects to the same helper within a five-second grace period. While editing,
the helper saves an unencrypted local text draft after a short pause, again on
preview and on ordinary tab close. A sudden interruption can lose the last
keystrokes. Contact, attachments, diagnostic choices and consent are excluded.
Avoid typing secrets. The draft is private to the user account in the session's
draft.json. Discard clears it. A successful approved action clears it too.
After a failed submission, retry or explicitly save locally. Reopening a draft
always requires fresh preview and approval. Retention defaults to seven days
since the last edit, checked on subsequent use. Set it to zero to disable and
clear saved drafts, or choose up to 30 days. A recovered normal exit still
respects the exit prompt preference.

### Without a browser

From the package directory run the following commands, replacing SESSION with
the full session name from the first command. Use .\sta64-maintenance.exe on
Windows. The helper uses the same user data location as the game.

~~~sh
./sta64-maintenance sessions
./sta64-maintenance resume SESSION
./sta64-maintenance export SESSION --logs --profile
./sta64-maintenance export SESSION --logs --profile --save
~~~

Resume reopens the local form. Export prints a diagnostic preview unless
--save is present, then prints the new ZIP path. Export excludes draft text,
never submits anything and works offline. The optional --extended selects the
longer log instead of --logs. Add --crash for exit details and crash output.
A live session may change between preview and export.

Alpha, beta and development builds ask for feedback on exit. Stable defaults to
unexpected exits only. Choose Manual only to disable prompts. Build default
follows the installed build. Explicit choices persist across channel changes.
Select a category and enter a title, then review the description, optional
reproduction details and diagnostic selections. Neither destination is required.
**Preview report** takes a snapshot of the selected data. Only the confirmation
button writes a ZIP or sends an issue. The local ZIP is preselected in alpha.
There is no background report upload. A GitHub account is unnecessary. When no
relay is configured, submission is disabled. After an uncertain response the form
offers a local save and retains the description.

A ZIP contains report.md and report.json, build and session timing in session.json,
and only selected, available details. These can include system.json, mods.json,
engine_config.json, logs/sta64.log, crash/crash_info.txt and one selected PNG
(up to 4 MiB). The standard log tail is 64 KiB. Select logs and extend to 256 KiB
when a failure follows a noisy loading sequence. The helper marks truncation. The public issue preview uses
shorter text excerpts. No ZIP or image upload is implemented. **Read the preview**.
Filtering of paths, account names, network addresses and credential-like lines
is best effort. The helper removes invisible controls before filtering,
drops the incomplete first line after log rotation and filters complete lines
before taking a shorter excerpt. A recovered session contributes only its
version, commit, channel, start time and build timestamp by default plus the
calculated duration. Contact is deliberately shared as entered. Screenshots can
expose personal information or copyrighted assets. Never include credentials,
private matches, game assets, dumps or proprietary research. Review the ZIP
before sharing it by email or Discord.

The helper prefers logs/ beside the executable, or logs/ in a loose active mod.
Packed mods use maintenance/mods/<folder hash>/logs under STA64 user data.
Failed writes fall back to logs/ in user data. Use the saved-path and open-folder
controls. Saved ZIPs are never rotated. User data follows STA64_DATA_DIR, then
the platform's existing STA64 data path (normally ~/.local/share/sta64 or
%LOCALAPPDATA%/sta64). Settings and private session directories are in
maintenance/. The private file private.json contains local mount paths for folder
selection and catalogue discovery, never part of the report. Supervisor retention
counts completed sessions and prunes on subsequent launches. Existing engine
diagnostic and panic files in user-data logs/ are independent and may need
manual cleanup.

## Process model and limitations

The desktop entry passes its original arguments and data path to the sibling
helper before renderer startup. The helper launches the engine with a fresh
session marker, captures bounded stderr and observes its exit. The original
panic hook also records a session-specific copy. Unix signals and known Windows
exception codes distinguish likely native faults from detectable external stops.
An arbitrary Windows kill code, system reset or missing log cannot identify a
cause. Early GPU error messages are heuristic. File locks protect concurrent
sessions. A pending, unlocked session is offered at next launch. There is no
unsaved match recovery or memory dump collection. Set STA64_AUTOMATED=1 for
custom automation. Bench, CI, headless and mission-report paths bypass the UI.

Closing the first window while the graphics driver is compiling pipelines
can take a little longer than closing a warm session. The windowed client
waits up to 30 seconds for active compiler tasks on the final frame. It logs
a warning on timeout. This also applies when the helper is unavailable.
Forced process termination bypasses that wait.

The UI is embedded in the helper. Each window uses an ephemeral IPv4 loopback
listener and a random fragment capability, checks Host and Origin and requires
a custom header. No remote scripts, fonts or telemetry. Local software running
as the same user and browser extensions are outside this protection. The browser
is needed for interactive reporting. The helper cannot report its own failure
while offline from the desktop. Keep the engine's existing panic log in that case.

## Engine distribution

The release workflow builds the pair, includes the helper in desktop packages
and produces separate **unsigned** update ZIPs containing only the two stored
executables. A manual build can use the same packaging script after building
both crates. Set public build variables STA64_RELEASE_VERSION (SemVer; without
it the build is the newest release in `CHANGELOG.md` with `+dev`),
STA64_GIT_COMMIT, SOURCE_DATE_EPOCH and optionally STA64_CHANNEL. For the
release workflow the tag supplies the version and the commit supplies the
timestamp. No credentials belong in build variables. Configure the following
repository variables before building an update-enabled bootstrap.

* STA64_UPDATE_URL is the HTTPS URL of a signed catalogue. A private alpha
  can use a reachable private network, without repository tokens.
* STA64_UPDATE_KEY is the base64 of the 32 raw Ed25519 public key bytes.
* STA64_REPORT_URL is optional. See [relay deployment](../tools/maintenance/README.md).

Unset update configuration leaves play available. Checks run off the render
thread at startup, cached for six hours with a 30-minute failure delay. Manual
checks bypass the interval. Stable accepts releases, beta also accepts beta and
rc, alpha adds alpha, nightly adds nightly. Examples include 1.2.0-beta.12.
Metadata requests have a ten-second timeout. Full downloads allow five minutes
and at most 512 MiB. The target must exactly match linux-x86_64, linux-aarch64
or windows-x86_64. Release notes and compatibility are publisher statements.
Keep saves and multiplayer peers on the same versions until tested.

1. Review and test the exact workflow update ZIPs. Store them at immutable
   HTTPS URLs. Recompute SHA-256 and byte lengths. Start from
   tools/maintenance/example.json and substitute actual values. Include all
   channels and targets in one array. Sign only reviewed metadata.
2. Use a dedicated offline Ed25519 key in PEM format with OpenSSL 3.
   Run `python tools/maintenance/publish.py sign releases.json /offline/key.pem catalogue.json`.
   The JSON envelope holds base64 payload bytes and an Ed25519 signature over
   those exact bytes. Publish the signed catalogue last. The synthetic signed
   example is never a distribution key. No automated signing or publishing job.
3. Default checks require an install click. Optional automatic installation
   includes download and waits for successful game exit. A pin blocks install.
   The pair is staged in a fresh directory under user data, verified against the
   signed SHA-256 and exact inventory. No archive-supplied paths are extracted.
   The bootstrap rechecks the signed pair at launch. User content stays in the
   original installation. A trial gets 120 seconds to identify the GPU and run
   three client updates. Front-end launches must also have loaded screen data,
   settings and the main menu. The engine reports its version and commit to
   its helper. They must agree and a staged version must match the signed feed.
   Only then is versions.json replaced. A failed trial relaunches the
   prior pair. This does not prove that a match can finish.
   A broken status cache cannot veto the history change or block a fallback.
   If the OS cannot start a verified active helper, the bootstrap tries the
   bundled game. Once the helper starts, its exit status is final to avoid
   launching a second game after a crash.
   A missing or unlaunchable engine leaves a launch failure with the OS
   error number when available. No unavailable process gets an exit code.
   If the trial exits before confirmation, times out, or fails the build
   check, its local session records the failure and available exit status.
   A supervisor stop for a rejected trial is an update startup failure.
   A detected panic keeps its diagnosis. Any enabled reporting prompt
   waits for a subsequent launch so the reporter cannot delay rollback.
4. Restore previous version queues the previous pointer. If an interrupted
   operation prevents startup, close every instance, move next.json and
   versions.json aside in the affected maintenance/installations/<hash> folder
   and launch the original installed pair. The hash is SHA-256 of the canonical
   bootstrap helper path encoded by Rust. Moving the pair starts a new history.
   Older shared pointers remain unused. Settings and the managed library remain
   shared. Use separate STA64_DATA_DIR values for independent preferences.
   Free space is checked on the most specific volume containing the staging
   directory. On Windows the helper matches canonical local drive paths to
   their drive-letter mounts. An unknown volume still blocks staging.
   One writer stages at a time. A retry reclaims known partial staging files.
   Queued installs expire after seven days or a change to the active version.
   A trial interrupted before confirmation leaves the previous pair selected.
   Never remove saves, mod data or logs.

The bootstrap key is pinned at build time. A downloaded key cannot authorize a
release. Rotate or revoke by distributing a fresh bootstrap through an
independently authenticated channel, removing queued updates and verifying
the new public key out of band. A compromised key requires suspending the feed
and replacing the bootstrap. There is no transparency log, expiry or protection
against a host withholding releases. HTTPS and signature checks do not replace
publisher review. No production key or hosted feed is supplied.

## Mod authors

See [archive update metadata](handbook/src/content/docs/start/archives.mdx).
For the alpha only an isolated library at <user data>/managed/Data/Mods is
writable by the updater. Launch with --install-root pointing to the managed
directory. Original installs, linked folders and mixed loose development data
are excluded. Store locally verified mod IDs and public keys in
maintenance/publishers.json, for example `{"example":"BASE64_RAW_PUBLIC_KEY"}`.
The same pinned identity must sign the feed and the .sta, independently of
normal game trust. Update and rollback keep the same mod ID, dependency rules,
load constraints, profile and mount kind (including whether the kind was
explicit). The helper also checks the effective archive's info.ini parent,
standalone flag, map inheritance, settings directory and asset version. Each
candidate must satisfy installed parents, children and engine constraints.
Missing or ambiguous providers and dependency migrations require manual review.

Manual update, update-all, ignore and rollback actions apply to the exact
offers shown. If another session changes an archive, publisher, release or
backup, review the new listing before trying again. Library operations use
an exclusive lock across helpers. Retry a busy operation when it finishes.
An unavailable catalogue does not prevent a verified local rollback.

Automatic updates are opt-in and use the same checks as
manual updates. Backups and pending hashes live in maintenance/library/.
If recovery is needed, stop the game, verify the archived backup against the
pinned identity and restore the matching version before opening an older save.
A compatible manifest cannot guarantee save or multiplayer compatibility.
