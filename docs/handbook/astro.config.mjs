// @ts-check
import { defineConfig } from 'astro/config';
import starlight from '@astrojs/starlight';

// GitHub Pages project hosting: https://<owner>.github.io/STA64/
// Override for forks or a custom domain: HANDBOOK_SITE, HANDBOOK_BASE.
const site = process.env.HANDBOOK_SITE ?? 'https://tamsynnimogen.github.io';
const base = process.env.HANDBOOK_BASE ?? '/STA64/';

const section = (label, directory) => ({ label, items: [{ autogenerate: { directory } }] });

export default defineConfig({
  site,
  base,
  integrations: [
    starlight({
      title: "STA64 Modder's Handbook",
      description: 'How to change STA64: rules, graphics, maps, menus, HUD, audio and missions.',
      customCss: [
        '@fontsource-variable/inter',
        '@fontsource-variable/space-grotesk',
        '@fontsource-variable/jetbrains-mono',
        './src/styles/theme.css',
      ],
      components: {
        Footer: './src/components/Footer.astro',
      },
      sidebar: [
        section('Getting started', 'start'),
        section('Game rules and units', 'rules'),
        section('Graphics', 'graphics'),
        section('Maps', 'maps'),
        section('Menus', 'menus'),
        section('HUD', 'hud'),
        section('Audio', 'audio'),
        section('Missions (Lua)', 'missions'),
        section('Reference', 'reference'),
        section('Contributing', 'contributing'),
      ],
    }),
  ],
});
