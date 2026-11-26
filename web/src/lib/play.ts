// The engine starts once per tab, the first time a page under /play is shown (never from a `load`
// function, which a link's preload would run: docs/architectures/web.md §1.3), and lives as long as
// the tab: leaving /play and coming back finds the same session.
import { game } from './game.svelte';
import { settings } from './settings.svelte';
import { ui } from './ui.svelte';
import { online } from '../net/online.svelte';

let started = false;

export function startPlay(): void {
  if (started) return;
  started = true;
  void game.init();
  // For the console and the browser tests (scripts/online-e2e.mjs): the stores driving the page.
  Object.assign(window, { tcg: { game, ui, settings, online } });
}
