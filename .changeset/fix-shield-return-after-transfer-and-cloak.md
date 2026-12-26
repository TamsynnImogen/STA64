---
"sta64": patch
---

After a crew transfer in Armada II, Fleet Operations and Roots, both ships get back the shield points they had before it instead of full shields, one second plus `shieldDelay` after the last pulse (a little sooner after a long transfer). A nebula entered again during that wait no longer starts it over. A ship replaced by another one with `transferStats` while its shields were down hands over the points it had.
