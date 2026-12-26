# STA64 Modder's Handbook

Astro + Starlight site (Pagefind search built in), hosted on GitHub Pages.
Rough draft: structure and one exemplar page (`rules/odf.mdx` and its topic pages in `rules/odf/`).

```sh
cd docs/handbook
npm ci
npm run dev        # http://localhost:4321/STA64/
npm run build      # static site in dist/, search index included
```

`HANDBOOK_BASE` (default `/STA64/`) and `HANDBOOK_SITE` override the Pages
location, e.g. `HANDBOOK_BASE=/ npm run build` for a root-hosted preview.

## Layout

- `src/content/docs/<section>/` one folder per subsystem. `index.mdx` is the
  quick-start (what you can change, first change, going further); deeper pages
  sit beside it. The sidebar is generated from the folders.
- `src/content.config.ts` the `docs` collection (Starlight schema plus
  `status`, `sources`, `adr`) and data collections. `odfKeys` reads
  `../data/generated/odf_keys.csv`, which `npm run dev` and `npm run build`
  render first from the per-key files in `../data/odf/` (`npm run data`, which
  runs `python3 ../../tools/odf_data.py render`; Python 3.11 or newer).
  `assetFeatures` is made the same way from `../data/assets/` by
  `tools/asset_data.py`. The rendered files are not committed.
- `src/components/` `KeyTable` (filterable table of a data collection),
  `AssetTable` (one family of the asset format features),
  `StatusBadge`, `SubsystemCard`, `Footer` (shows the "Documents:" aside).
- `src/styles/theme.css` the palette and fonts.

## Page template

```mdx
---
title: ODF files
description: One line, shown in search results.
status: works            # works | partial | planned | not-in-v1
sources:                 # repo paths this page documents
  - crates/sta_odf/src/lib.rs
adr:                     # decisions it relies on
  - "0004 D11"
---

Short intro: what this is and why you would change it.

## Examples
Mod-authored examples with invented names. Never stock names or values.

## Reference
Tables rendered from data (<KeyTable />) or short prose rules.
```

## Rules

- Change modding-facing code, update the page whose `sources:` lists that path
  (`grep -rn "path/you/changed" src/content/docs`).
- Reference tables are edited at their data source, not in the page.
- Clean-room (ADR 0003): no stock unit, file or lookup names, no values, counts or
  samples from game files, no franchise symbols or fonts. The ODF table's
  data carries presence flags and STA64 grades only, no counts or samples.
