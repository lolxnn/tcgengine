<script lang="ts">
  // The game page: the table (components/table/; phones: the mobile shell), with panels and
  // dialogs on top. Every state change animates (FLIP).
  import { untrack } from 'svelte';
  import { goto } from '$app/navigation';
  import { resolve } from '$app/paths';
  import Arrows from './components/Arrows.svelte';
  import Help from './components/Help.svelte';
  import NewGame from './components/NewGame.svelte';
  import Online from './components/Online.svelte';
  import Overlays from './components/Overlays.svelte';
  import { confirmTableChoice, usualAnswer } from './lib/select.svelte';
  import ChoiceDialog from './components/ChoiceDialog.svelte';
  import Report from './components/Report.svelte';
  import Summary from './components/Summary.svelte';
  import CardSheet from './components/CardSheet.svelte';
  import Table from './components/table/Table.svelte';
  import { useKeys } from '#lib/kit/keys.svelte.ts';
  import { m } from '#lib/paraglide/messages.js';
  import { animate, chances, snapshot, type Snapshot } from './lib/animate';
  import { makeFx } from './lib/fx';
  import { game } from './lib/game.svelte';
  import { reducedMotion, settings } from './lib/settings.svelte';
  import { ui } from './lib/ui.svelte';
  import type { State } from './lib/types';

  // The speed of every animation: history's playback speed, times the setting.
  const fx = makeFx(() => (game.history ? ui.speed : 1) * settings.animSpeed);
  let snap: Snapshot | null = null;
  let prev: State | null = null;

  // Before the DOM changes: where everything is. After: animate from there.
  $effect.pre(() => {
    void game.state;
    untrack(() => {
      snap = prev && settings.animations && !reducedMotion ? snapshot(document) : null;
    });
  });
  $effect(() => {
    const s = game.state;
    untrack(() => {
      // The computer waits for the blows to land before it answers again (game.holdFor). Marks merged
      // into the same position (game.samePosition) aren't a change: no animation.
      if (snap && prev && s && prev !== s && !game.samePosition(prev, s))
        game.holdFor(animate(document, snap, prev, s, (game.history ? ui.speed : 1) * settings.animSpeed, fx));
      // A new game's first state: who chance picked to choose who goes first (103.1). The choice
      // dialog waits for it (it would cover the table); the ms are the effects' own, at their speed.
      else if (!prev && s && s.answers === 0 && s.chance.length && settings.animations && !reducedMotion) {
        const ms = chances(s, fx) / Math.max((game.history ? ui.speed : 1) * settings.animSpeed, 0.1);
        game.holdFor(ms);
        ui.opening = true;
        setTimeout(() => (ui.opening = false), ms);
      }
      snap = null;
      prev = s;
    });
  });

  // The game-over summary opens by itself when a game ends while you play (not when a finished
  // game is loaded or restored).
  let wasPlaying: boolean | null = null;
  $effect(() => {
    const s = game.state;
    const playing = !!s?.pending;
    if (s && !playing && wasPlaying && !game.history && !game.watch) setTimeout(() => (ui.summary = true), 1400);
    wasPlaying = s ? playing : null;
  });
  // A room's link opens the lobby.
  $effect(() => {
    if (!game.loading && /^#room=/.test(location.hash)) untrack(() => (ui.online = true));
  });
  // One dialog at a time: opening the new-game dialog closes the others.
  $effect(() => {
    if (ui.newGame)
      untrack(() => {
        ui.summary = false;
        ui.help = false;
      });
  });

  // The game's keys (lib/kit/keys.svelte.ts): they wait while a dialog is open, and aren't offered
  // what is typed into a field. Help lists them.
  let spaceTimer: ReturnType<typeof setTimeout> | undefined;
  function up(e: KeyboardEvent): boolean {
    if (e.key !== ' ' || !spaceTimer) return false;
    clearTimeout(spaceTimer);
    spaceTimer = undefined;
    const p = game.state?.pending;
    if (game.locked || game.history) return true;
    // A choice of cards on the table (lib/select): confirms it; a yes or no about cards on the
    // table: its usual answer (as the decision box shows them).
    if (p?.select) {
      confirmTableChoice();
      return true;
    }
    const o = p?.about.length ? usualAnswer(p.options) : p?.options.find((x) => x.cat === 'pass' || x.cat === 'done');
    if (o) game.respond(o.i);
    return true;
  }

  function down(e: KeyboardEvent): boolean {
    const h = game.history;
    if (h) {
      if (e.key === 'ArrowLeft') game.step(-1);
      else if (e.key === 'ArrowRight') game.step(1);
      else if (e.key === 'Home') game.seek(0);
      else if (e.key === 'End') game.seek(h.steps.length - 1);
      else if (e.key === ' ') game.play(ui.speed);
      else if (e.key === 'Escape' || e.key === 'h') game.exitHistory();
      else return false;
      return true;
    }
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'z') {
      game.undo(e.shiftKey);
      return true;
    }
    if (e.ctrlKey || e.metaKey || e.altKey) return false;
    if (game.watch) {
      const watchKeys: Record<string, () => void> = {
        ' ': () => game.pauseWatch(!game.watch!.paused),
        ArrowRight: () => game.stepWatch(),
        n: () => game.nextWatched(),
        Escape: () => game.stopWatch(),
      };
      if (watchKeys[e.key]) {
        watchKeys[e.key]();
        return true;
      }
    }
    switch (e.key) {
      case 'w':
        if (!game.loading && !game.watch) game.startWatch();
        return true;
      case ' ':
        // A tap passes (or confirms) once; holding passes to the end of the turn (on key up,
        // so the hold can be told apart).
        if (!e.repeat && !spaceTimer) {
          spaceTimer = setTimeout(() => {
            spaceTimer = undefined;
            game.startPassTurn();
          }, 450);
        }
        return true;
      case 'Escape':
        if (ui.menu) ui.closeMenu();
        else ui.engineOpen = false;
        return true;
      case 'd':
        ui.engineOpen = !ui.engineOpen;
        return true;
      case 'h':
        game.enterHistory();
        return true;
      case 'n':
        ui.newGame = true;
        return true;
      case 'r':
        ui.report = true;
        return true;
      case 'b':
        void goto(resolve('/decks'));
        return true;
      case 's':
        if (game.state) ui.summary = true;
        return true;
      case '?':
        ui.help = true;
        return true;
    }
    return false;
  }

  useKeys({
    down,
    up,
    help: () => [
      { keys: m.key_space(), label: m.help_key_pass() },
      { keys: 'Ctrl+Z / Ctrl+Shift+Z', label: m.help_key_undo() },
      { keys: 'H', label: m.help_key_history() },
      { keys: `← →  ${m.key_home_end()}`, label: m.help_key_history_nav() },
      { keys: m.key_space(), label: m.help_key_history_play() },
      { keys: 'W', label: m.help_key_watch() },
      { keys: 'D', label: m.help_key_engine() },
      { keys: 'N', label: m.help_key_newgame() },
      { keys: 'B', label: m.help_key_deckbuilder() },
      { keys: 'S', label: m.help_key_stats() },
      { keys: 'R', label: m.help_key_report() },
      { keys: '?', label: m.help_key_help() },
      { keys: m.key_esc(), label: m.help_key_esc() },
    ],
  });
</script>

<svelte:window onclick={() => ui.closeMenu()} />

<!-- One table at every size (components/table/): it adapts to the window itself. -->
<Table />

<Arrows />
<Overlays />
<ChoiceDialog />
<!-- A tapped card up close (a touch screen, or a phone): its actions as big buttons. -->
{#if ui.sheet === 'card'}<CardSheet />{/if}
{#if ui.report}<Report />{/if}
{#if ui.newGame}<NewGame />{/if}
{#if ui.online}<Online />{/if}
{#if ui.summary}<Summary />{/if}
{#if ui.help}<Help />{/if}
