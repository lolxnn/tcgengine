// The engine starts once per tab, the first time a page under /play is shown (never from a `load`
// function, which a link's preload would run: docs/architectures/web.md §1.3), and lives as long as
// the tab: leaving /play and coming back finds the same session. The game on the board is kept in
// the game store as it is played (store/saved.svelte.ts).
import { game } from './game.svelte';
import { settings } from './settings.svelte';
import { games } from './store/games.svelte';
import { saved } from './store/saved.svelte';
import { ui } from './ui.svelte';
import { online } from '../net/online.svelte';

let started = false;

export function startPlay(): void {
  if (started) return;
  started = true;
  void game.init().then(importOldGame);
  // For the console and the browser tests (scripts/online-e2e.mjs): the stores driving the page.
  Object.assign(window, { tcg: { game, ui, settings, online, games, saved } });
}

// The one game a reload used to keep (sessionStorage, before the game store): saved once as a game
// of its own, without opening it.
function importOldGame(): void {
  let text: string | null = null;
  try {
    text = sessionStorage.getItem('tcg-replay');
    sessionStorage.removeItem('tcg-replay');
  } catch {
    return;
  }
  if (!text || game.loading || game.state) return;
  saved.quiet = true;
  if (!game.loadReplay(text, 'new')) saved.quiet = false;
}
