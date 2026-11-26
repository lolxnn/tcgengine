<script lang="ts">
  // Where toasts appear (kit/toast.svelte.ts): bottom center, in the top layer so they show over
  // an open dialog. Mounted once, by the root layout.
  import { fly } from 'svelte/transition';
  import { m } from '#lib/paraglide/messages.js';
  import { duration } from './motion';
  import { toast } from './toast.svelte';
  import { topLayer } from './topLayer';
</script>

{#if toast.list.length}
  <div class="toaster" use:topLayer={toast.list.length} aria-live="polite">
    {#each toast.list as t (t.id)}
      <div class="toast {t.kind}" role={t.kind === 'error' ? 'alert' : 'status'} transition:fly={{ y: 16, duration: duration('--dur-fast') }}>
        <span class="text">{t.text}</span>
        <button class="x" onclick={() => toast.dismiss(t.id)} aria-label={m.kit_dismiss()} title={m.kit_dismiss()}>
          <svg viewBox="0 0 24 24" width="16" height="16" aria-hidden="true">
            <path d="M6 6l12 12M18 6L6 18" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" />
          </svg>
        </button>
      </div>
    {/each}
  </div>
{/if}

<style>
  .toaster {
    position: fixed;
    left: 50%;
    bottom: calc(var(--sp-5) + env(safe-area-inset-bottom));
    transform: translateX(-50%);
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: var(--sp-2);
    width: min(560px, calc(100vw - 2 * var(--sp-4)));
    pointer-events: none;
  }
  .toast {
    pointer-events: auto;
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    max-width: 100%;
    padding: var(--sp-2) var(--sp-2) var(--sp-2) var(--sp-4);
    border: 1px solid var(--line-strong);
    border-radius: var(--radius-m);
    background: var(--surface-2);
    color: var(--text);
    box-shadow: var(--shadow-float);
    font-size: var(--fs-m);
  }
  .error {
    border-color: var(--danger);
    background: var(--danger-surface);
  }
  .text {
    flex: 1;
    white-space: pre-wrap;
  }
  .x {
    display: grid;
    place-items: center;
    flex: none;
    width: 28px;
    height: 28px;
    padding: 0;
    border: 0;
    border-radius: var(--radius-s);
    background: transparent;
    color: var(--text-muted);
    cursor: pointer;
  }
  .x:hover {
    color: var(--text);
  }
</style>
