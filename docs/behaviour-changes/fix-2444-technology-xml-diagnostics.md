# PR #2447: Identify the broken technology XML attribute and report whether rules remain active

Measured the original hook with synthetic root and nested documents. A closed attribute containing a literal opening bracket did not stop the next include. A missing closing quote did. This change preserves the accepted input and changes diagnostics only.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Missing XML attribute quote | Technology XML readers | The reported key could be the next tag's value, one line later | When the failed attribute follows a swallowed tag, identify the earlier attribute, element and source line. Also name the attribute at end of file | The original source of the error must be identifiable without printing document contents |
| Unusable replacement tree | All | The warning implied a previous tree was available even when the initial load failed | Report whether a tree is still active and keep the original error from any included file | An empty ruleset and an unchanged valid tree have different effects on production |
