import { defineCollection, z } from 'astro:content';
import { docsLoader } from '@astrojs/starlight/loaders';
import { docsSchema } from '@astrojs/starlight/schema';
import { file } from 'astro/loaders';
import { parse } from 'csv-parse/sync';

/** How far a modding surface works today. Shown by StatusBadge. */
export const status = z.enum(['works', 'partial', 'planned', 'not-in-v1']);

const docs = defineCollection({
  loader: docsLoader(),
  schema: docsSchema({
    extend: z.object({
      /** Modding surface status for this page's topic. */
      status: status.optional(),
      /** Repo paths this page documents; grep here when you change code. */
      sources: z.array(z.string()).default([]),
      /** Decision ids the page relies on, e.g. "0004 D11". */
      adr: z.array(z.string()).default([]),
    }),
  }),
});

// The key table is rendered from the per-key files in docs/data/odf/ and the install scan
// docs/data/odf_scan.csv by `tools/odf_data.py render`, which `npm run dev` and `npm run build`
// run first (predev/prebuild); the rendered docs/data/generated/odf_keys.csv is not committed.
// Columns: key,A1,A2,FO,EXT,kind,purpose,sta64,sta64_note,ignored,sta64_games. Game columns hold
// 1 (key exists there), 4 (Fleet Operations 4.0 only), ? (source unsure), 0, or
// x (no effect in that game, so STA64 ignores it there on purpose; FO only when
// every Fleet Operations build ignores it). sta64 is yes, partial, parsed or no
// (graded from code review). ignored lists the games where the key is ignored on
// purpose, from A1, A2, FO3, FO4, Roots (the cell is not read by the table when the FO column is x).
// sta64_games is set only for a key graded per game whose games differ: `A1:no;A2:yes;...`
// (sta64 is then its overall word).
const presence = z.enum(['0', '1', '?', '4', 'x']);
const odfKeys = defineCollection({
  loader: file('../data/generated/odf_keys.csv', {
    parser: (text) =>
      (parse(text, { columns: true, skip_empty_lines: true }) as Record<string, string>[]).map((r) => ({
        id: r.key,
        key: r.key,
        a1: r.A1,
        a2: r.A2,
        fo: r.FO,
        ext: r.EXT,
        kind: r.kind,
        purpose: r.purpose,
        sta64: r.sta64,
        note: r.sta64_note,
        ignored: r.ignored ?? '',
        games: r.sta64_games ?? '',
      })),
  }),
  schema: z.object({
    key: z.string(),
    a1: presence,
    a2: presence,
    fo: presence,
    ext: presence,
    kind: z.string(),
    purpose: z.string(),
    sta64: z.enum(['yes', 'partial', 'parsed', 'no']),
    note: z.string(),
    ignored: z.string(),
    games: z.string(),
  }),
});

// One row per feature of the model, material, texture and sprite formats, rendered from docs/data/assets/ by
// `tools/asset_data.py render` in the same step. ignored and sta64_games mean what they mean in the key table.
const assetFeatures = defineCollection({
  loader: file('../data/generated/asset_features.csv', {
    parser: (text) =>
      (parse(text, { columns: true, skip_empty_lines: true }) as Record<string, string>[]).map((r) => ({
        id: r.feature,
        feature: r.feature,
        family: r.family,
        what: r.what,
        sta64: r.sta64,
        note: r.sta64_note,
        ignored: r.ignored,
        games: r.sta64_games,
      })),
  }),
  schema: z.object({
    feature: z.string(),
    family: z.enum(['sod', 'material', 'texture', 'sprite']),
    what: z.string(),
    sta64: z.enum(['yes', 'partial', 'parsed', 'no']),
    note: z.string(),
    ignored: z.string(),
    games: z.string(),
  }),
});

export const collections = { docs, odfKeys, assetFeatures };
