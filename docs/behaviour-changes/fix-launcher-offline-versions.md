# PR #2932: Select local engine versions offline

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Version picker | Desktop launcher | A cold start required an online release listing to select another cached engine. | The picker also lists installed engines and can return to the bundled executable. | Private or offline releases should allow local play. |
