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
// Columns: key,A1,A2,FO,sta64,kind,classes,samples. Only the key name, its classes,
// value kind and whether STA64 reads it are published; the per-game counts
// and sample values come from game files and stay out of the site.
const odfKeys = defineCollection({
  loader: file('../data/odf_keys.csv', {
    parser: (text) =>
      (parse(text, { columns: true, skip_empty_lines: true }) as Record<string, string>[]).map((r) => ({
        id: r.key,
        key: r.key,
        kind: r.kind,
        classes: (r.classes ?? '').split(';').filter(Boolean),
        sta64: r.sta64 === '1',
      })),
  }),
  schema: z.object({
    key: z.string(),
    kind: z.string(),
    classes: z.array(z.string()),
    sta64: z.boolean(),
  }),
});

export const collections = { docs, odfKeys };
