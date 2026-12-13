# PR #1914: Warn when repulsion wave data uses a different explosion class

| key / rule | profiles | before (STA64) | after | why |
| --- | --- | --- | --- | --- |
| Repulsion wave explosion class | Armada I and Armada II family | Silently read wave keys on a different or missing class | Warn and keep the resolved values | The expected class is established statically. Malformed-input behaviour in the original is unverified. |
