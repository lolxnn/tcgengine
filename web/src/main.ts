import { mount } from 'svelte';
import App from './App.svelte';
import { game } from './lib/game.svelte';
import { settings } from './lib/settings.svelte';
import { ui } from './lib/ui.svelte';
import { online } from './net/online.svelte';
import './app.css';

// #coverage: the coverage map (scripts/coverage-map.py's data), without starting a game.
const coverage = location.hash === '#coverage';
const app = coverage
  ? mount((await import('./components/Coverage.svelte')).default, { target: document.getElementById('app')! })
  : mount(App, { target: document.getElementById('app')! });
if (!coverage) void game.init();
// Entering or leaving #coverage swaps the page (replay links, #replay=…, are handled in place).
addEventListener('hashchange', () => {
  if ((location.hash === '#coverage') !== coverage) location.reload();
});
// For the console (and the browser tests): the stores driving the page.
Object.assign(window, { tcg: { game, ui, settings, online } });

export default app;
