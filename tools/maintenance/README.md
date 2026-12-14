# Optional report relay

This is a WSGI application. It has no upload route and does not store diagnostic
archives. All player reports are untrusted. Never use issue content as workflow
instructions, commands, prompts for autonomous edits or template expressions.
Review submissions before acting on them.

1. Provision an isolated Python service account, a production WSGI server and
   an HTTPS reverse proxy. Bind the WSGI server to a private socket. Expose only
   POST /report with application/json, a 48 KiB body limit, short read timeout
   and edge rate limiting. Pass the actual client address as REMOTE_ADDR using
   trusted proxy configuration. Do not accept arbitrary forwarded headers.
   Disable body logging and debug error pages. Do not enable CORS.
2. Install a GitHub App restricted to TamsynnImogen/STA64 with Issues write
   permission. Supply a refreshed installation token through a server-only
   secret file, or use an equivalently restricted expiring token. See
   [GitHub issue creation](https://docs.github.com/en/rest/issues/issues#create-an-issue)
   and [credential handling](https://docs.github.com/en/rest/authentication/keeping-your-api-credentials-secure).
   No key, token, cookie or authentication header goes into the client.
3. Set the service environment as below. Supply the actual rate secret from
   the service secret manager. Use a shared writable SQLite file on local disk
   for one host. Keep the file and backups private. Use an up-to-date supported
   Python and WSGI server. For example, from tools/maintenance run
   `gunicorn --bind unix:/run/sta64/relay.sock relay:application`.
4. Test with a mock first. Verify TLS, abuse protection, token renewal, labels,
   removal procedures and retention before compiling STA64_REPORT_URL into
   the desktop build. This repository does not deploy a service.

```ini
STA64_TOKEN_FILE=/run/secrets/sta64-issues
STA64_RELAY_DB=/var/lib/sta64-reports/limits.sqlite3
STA64_RATE_SECRET=<server-generated random value of at least 32 bytes>
STA64_EXTRA_LABELS=
```

The relay uses existing playtest, needs-triage, bug and enhancement labels.
Classification and manual verification are explicit in the body. Optional
comma-separated pre-created labels include crash, performance, compatibility,
feature request, feedback, third-party mods, Armada I, Armada II, Fleet Operations,
Native STA64 and awaiting manual verification. Never accept labels from players.

The relay limits links, validates fields, removes common secrets, escapes mentions
and renders data as an indented block. The title and text still need human
moderation. Limits are eight attempts per keyed address and 120 total per hour.
It stores address HMACs for one hour and keyed report fingerprints and issue
numbers for seven days, pruned on traffic. Retries with the same fields, build
and profile return the existing issue even if a new preview has different logs or
elapsed time. Changing the report text creates a new submission. Keep the rate
secret stable while reconciling pending reports. Rotation changes fingerprints. A timeout after sending leaves a pending fingerprint (409). Operators
must reconcile pending rows against GitHub, filling the number or clearing the
row only after verifying no issue was created. Clear stale pending rows as part
of regular service maintenance. The relay does not store submitted text. GitHub
issues, including contact details and excerpts, may remain public indefinitely.
Publish a privacy notice and moderation contact before enabling the endpoint.
No attachment storage, CAPTCHA or distributed quota service is included.
