# PR #2419: HUD: fit missing-art captions inside stock palette cells

Evidence grade: reproducible on the installed Armada II client using STA64 with Vulkan. The guide covers the art pipeline. Fitting fallback text is an interim STA64 policy.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Stock palette missing-art fallback | All stock HUD layouts | Text wrapped to cell width at a minimum font size, spilling vertically over neighbours | Centre and uniformly shrink the measured caption to fit both dimensions. Clip only its viewport during layout | #2354. Guide pp. 59–60 describe the button sprite chain. They do not specify a text replacement. |

The original button art for missing entries remains under investigation. This change leaves command selection, art rules and tooltips intact. Very long labels can shrink or wrap mid-word.
