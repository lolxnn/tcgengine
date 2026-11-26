<script lang="ts">
  // Report something that doesn't work: what you write, with the game (its replay: seed, decks,
  // every answer), the decision on screen, the last log lines and the card you're looking at.
  // /api/report keeps it (src/routes/api/report/+server.ts: in reports/ under `vite dev`, on a
  // deployed server only when it's configured to); otherwise it's downloaded as a file instead.
  import { resolve } from '$app/paths';
  import { game } from '../lib/game.svelte';
  import { settings } from '../lib/settings.svelte';
  import { ui } from '../lib/ui.svelte';

  let text = $state('');
  let status = $state<'' | 'sending' | 'saved' | 'downloaded' | 'error'>('');
  let where = $state('');
  // The card under the pointer when the report was opened (it's often what the report is about).
  const card = ui.zoom ? { id: ui.zoom.id, name: ui.zoom.name } : ui.sheetCard ? { id: ui.sheetCard, name: '' } : null;
  let area: HTMLTextAreaElement | undefined = $state();
  $effect(() => area?.focus());

  function build() {
    const s = game.state;
    const p = s?.pending;
    return {
      text: text.trim(),
      replay: s ? game.replayText() : null,
      at: s
        ? {
            turn: s.turn,
            step: s.step,
            active: s.active + 1,
            answers: s.answers,
            outcome: s.outcome,
            life: s.players.map((pl) => pl.life),
            decision: p
              ? {
                  decider: p.decider + 1,
                  kind: p.kind,
                  type: p.type,
                  frame: p.frame?.kind ?? null,
                  options: p.options.map((o) => o.label),
                }
              : null,
            stack: s.stack.map((o) => o.name),
            log: s.log.slice(-40).map((l) => l.t),
          }
        : null,
      card,
      settings: { autoPay: settings.autoPay, opponent: settings.opponent, view: settings.view },
      page: { url: location.href, width: innerWidth, height: innerHeight, touch: ui.touch, compact: ui.compact, agent: navigator.userAgent },
      sent: new Date().toISOString(),
    };
  }

  async function send() {
    if (!text.trim()) return;
    status = 'sending';
    const report = build();
    try {
      const r = await fetch(resolve('/api/report'), { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(report) });
      if (!r.ok) throw new Error(String(r.status));
      where = (await r.json()).file ?? '';
      status = 'saved';
    } catch {
      // Not kept by this server: keep it as a file.
      const blob = new Blob([JSON.stringify(report, null, 2)], { type: 'application/json' });
      const a = document.createElement('a');
      a.href = URL.createObjectURL(blob);
      a.download = `tcg-report-${report.sent.replace(/[:.]/g, '-')}.json`;
      a.click();
      URL.revokeObjectURL(a.href);
      status = 'downloaded';
    }
  }
  function close() {
    ui.report = false;
  }
  function onKey(e: KeyboardEvent) {
    if (e.key === 'Escape') close();
    else if (e.key === 'Enter' && (e.metaKey || e.ctrlKey)) send();
  }
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="modal report" onclick={close} onkeydown={onKey}>
  <div class="box" role="dialog" tabindex="-1" aria-label="Report a problem" onclick={(e) => e.stopPropagation()}>
    <h2>🐞 Report a problem</h2>
    {#if status === 'saved' || status === 'downloaded'}
      <p>
        Thanks: {status === 'saved' ? 'saved as' : 'downloaded as a file (this server doesn\'t keep reports)'}
        {#if where}<code>{where}</code>{/if}. It has the game, so it can be replayed to this exact moment.
      </p>
      <div class="foot"><button class="go" onclick={close}>Close</button></div>
    {:else}
      <p class="hint">What doesn't work? The game so far (to replay it), the decision on screen{card ? `, and ${card.name || 'the card you were looking at'}` : ''} are attached.</p>
      <textarea bind:this={area} bind:value={text} placeholder="e.g. Ghost Quarter: after paying, only Cancel is left" rows="6"></textarea>
      <div class="foot">
        <button class="go" disabled={!text.trim() || status === 'sending'} onclick={send}>{status === 'sending' ? 'Sending…' : 'Send'}</button>
        <button onclick={close}>Cancel</button>
        <span class="hint">Ctrl/⌘ + Enter sends</span>
      </div>
    {/if}
  </div>
</div>

<style>
  .report .box {
    width: min(620px, 94vw);
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  textarea {
    width: 100%;
    font: inherit;
    min-height: 120px;
  }
  .foot {
    display: flex;
    gap: 8px;
    align-items: center;
    flex-wrap: wrap;
  }
  .go {
    font-weight: 800;
    background: #4d3c17;
    border-color: var(--pick);
  }
  code {
    font-size: 12px;
  }
</style>
