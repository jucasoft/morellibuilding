import { defineCollection } from 'astro:content';
import { glob } from 'astro/loaders';
import { z } from 'astro/zod';

/**
 * Schema ufficiale per i file Markdown della sezione News.
 * Pensato per essere generato in modo deterministico dall'applicazione Rust
 * e committato su GitHub in `src/content/news/*.md`.
 */
const news = defineCollection({
  loader: glob({ pattern: '**/*.md', base: './src/content/news' }),
  schema: z.object({
    title: z.string().min(1),
    date: z.coerce.date(),
    summary: z.string().min(1),
    category: z.enum(['News', 'Immobili', 'Progetti', 'Eventi']).default('News'),
    featured: z.boolean().default(false),
    draft: z.boolean().default(false),
    location: z.string().optional(),
    coverImage: z.string().optional(),
    coverAlt: z.string().optional(),
    gallery: z.array(z.string()).default([]),
    attachment: z
      .object({
        label: z.string().min(1),
        url: z.string().min(1),
      })
      .optional(),
  }),
});

export const collections = { news };
