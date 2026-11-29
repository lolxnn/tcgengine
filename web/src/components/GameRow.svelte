<script lang="ts">
  // A saved game in a list: what it is, where it stands, when it was played; opening it goes to
  // its page. With `actions`: export and delete (delete asks first).
  import { resolve } from '$app/paths';
  import Button from '#lib/kit/Button.svelte';
  import Dialog from '#lib/kit/Dialog.svelte';
  import ListRow from '#lib/kit/ListRow.svelte';
  import { m } from '#lib/paraglide/messages.js';
  import { ago, livesLine, modeLabel, statusLine } from '../lib/store/describe';
  import { games } from '../lib/store/games.svelte';
  import type { GameHeader } from '../lib/store/types';

  let { h, build = '', actions = false }: { h: GameHeader; build?: string; actions?: boolean } = $props();

  let confirming = $state(false);
  const stale = $derived(!!build && h.build !== build);

  async function exportIt() {
    const text = await games.replayText(h.id);
    if (!text) return;
    const a = document.createElement('a');
    a.href = URL.createObjectURL(new Blob([text], { type: 'text/plain' }));
    a.download = `game-${h.id}-turn${h.turn}.tcgreplay`;
    a.click();
    // (Revoked once the download has started: at once, some browsers cancel it.)
    setTimeout(() => URL.revokeObjectURL(a.href), 1000);
  }
</script>

{#snippet tools()}
  <Button size="s" variant="quiet" onclick={exportIt}>{m.game_export()}</Button>
  <Button size="s" variant="quiet" onclick={() => (confirming = true)}>{m.game_delete()}</Button>
{/snippet}

<ListRow
  href={resolve('/play/g/[id]', { id: h.id })}
  title={m.game_turn({ turn: h.turn })}
  badge={stale ? m.game_stale() : modeLabel(h)}
  meta={[statusLine(h), livesLine(h), ago(h.updated)].filter(Boolean)}
  mark={h.pending !== undefined ? `var(--seat-${h.pending})` : 'var(--line-strong)'}
  actions={actions ? tools : undefined}
/>

{#snippet confirmFooter()}
  <Button variant="danger" onclick={() => { confirming = false; void games.remove(h.id); }}>{m.game_delete_confirm()}</Button>
  <Button variant="quiet" onclick={() => (confirming = false)}>{m.common_cancel()}</Button>
{/snippet}

{#if confirming}
  <Dialog title={m.game_delete_title()} size="s" align="center" onclose={() => (confirming = false)} footer={confirmFooter}>
    <p>{m.game_delete_body({ turn: h.turn, mode: modeLabel(h) })}</p>
  </Dialog>
{/if}
