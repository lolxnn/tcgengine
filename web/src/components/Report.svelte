<script lang="ts">
  // Report something that doesn't work: what you write, with the game (its replay: seed, decks,
  // every answer), the decision on screen, the last log lines and the card you're looking at.
  // /api/report keeps it (src/routes/api/report/+server.ts: in reports/ under `vite dev`, on a
  // deployed server only when it's configured to); otherwise it's downloaded as a file instead.
  import { resolve } from '$app/paths';
  import Button from '#lib/kit/Button.svelte';
  import Dialog from '#lib/kit/Dialog.svelte';
  import TextArea from '#lib/kit/TextArea.svelte';
  import { m } from '#lib/paraglide/messages.js';
  import { game } from '../lib/game.svelte';
  import { settings } from '../lib/settings.svelte';
  import { ui } from '../lib/ui.svelte';

  let text = $state('');
  let status = $state<'' | 'sending' | 'saved' | 'downloaded' | 'error'>('');
  let where = $state('');
  // The card under the pointer when the report was opened (it's often what the report is about).
  const card = ui.zoom ? { id: ui.zoom.id, name: ui.zoom.name } : ui.sheetCard ? { id: ui.sheetCard, name: '' } : null;
  let area: HTMLTextAreaElement | undefined = $state();
  // After the dialog has opened (and placed its own focus).
  $effect(() => {
    if (area) requestAnimationFrame(() => area?.focus());
  });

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
  // Ctrl/⌘ + Enter sends, from the text area too.
  function onkey(e: KeyboardEvent) {
    if (e.key !== 'Enter' || !(e.metaKey || e.ctrlKey) || status) return false;
    void send();
    return true;
  }
  const done = $derived(status === 'saved' || status === 'downloaded');
</script>

{#snippet footer()}
  {#if done}
    <Button variant="primary" onclick={close}>{m.common_close()}</Button>
  {:else}
    <Button variant="primary" busy={status === 'sending'} disabled={!text.trim()} onclick={send}>
      {status === 'sending' ? m.report_sending() : m.report_send()}
    </Button>
    <Button variant="quiet" onclick={close}>{m.common_cancel()}</Button>
    <span class="hint">{m.report_shortcut()}</span>
  {/if}
{/snippet}

<Dialog title={m.report_title()} size="m" onclose={close} {onkey} {footer}>
  {#if done}
    <p>{status === 'saved' ? m.report_saved({ file: where }) : m.report_downloaded()}</p>
  {:else}
    <p class="hint">{card ? m.report_intro_card({ card: card.name || m.report_the_card() }) : m.report_intro()}</p>
    <TextArea bind:element={area} bind:value={text} placeholder={m.report_placeholder()} rows={6} />
  {/if}
</Dialog>

<style>
  p {
    margin: 0 0 var(--sp-3);
  }
  .hint {
    color: var(--text-muted);
    font-size: var(--fs-s);
  }
</style>
