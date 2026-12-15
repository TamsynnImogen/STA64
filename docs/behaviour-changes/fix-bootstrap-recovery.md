# PR #2071: Keep the bundled engine available when update startup or status storage fails

Evidence grade: reproduced with the real Linux maintenance executable, synthetic engines and disposable Ed25519 signatures.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Update status cache | Desktop, all | A blocked cache could terminate a confirmed trial or prevent rollback. A non-object cache could panic. | Treat the cache as optional during activation and fallback. History writes still gate activation. | The status display must not decide whether a game starts |
| Selected helper unavailable | Desktop, all | An OS launch error after successful signature verification prevented play | Use the bundled engine if the helper cannot spawn. Preserve the exit status of a helper that did start. | Avoid a launch loop or a duplicate game |
