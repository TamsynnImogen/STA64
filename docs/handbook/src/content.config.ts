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

// Single source of truth: docs/data/odf_keys.csv, read in place, not copied.
// Columns: key,A1,A2,FO,EXT,kind,purpose,sta64,sta64_note. Game columns hold
// 1 (key exists there), 4 (Fleet Operations 4.0 only), ? (source unsure) or 0.
// sta64 is yes, partial, parsed or no (graded from code review).
const presence = z.enum(['0', '1', '?', '4']);
const odfKeys = defineCollection({
  loader: file('../data/odf_keys.csv', {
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
  }),
});

export const collections = { docs, odfKeys };
