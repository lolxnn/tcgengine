<script lang="ts">
  // A rule reference ("§601.2i"): click for the rule's text, in a popover the button invokes (the
  // top layer: nothing scrolling clips it; light dismiss by the browser), anchored to the button
  // (its implicit anchor) and flipped to stay on screen (arch: web.table.floats).
  import { ruleText } from '../lib/rules';

  let { rule }: { rule: string } = $props();
  const uid = $props.id();
  let text = $state('');

  async function toggled(e: ToggleEvent) {
    if (e.newState === 'open' && !text) text = await ruleText(rule);
  }
</script>

{#if rule}
  <span class="wrap">
    <button class="rule" popovertarget="rule-{uid}" onclick={(e) => e.stopPropagation()} title="Comprehensive Rules {rule}">§{rule}</button>
    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
    <div id="rule-{uid}" class="pop" popover="auto" ontoggle={toggled} onclick={(e) => e.stopPropagation()}>
      <b>{rule}</b>
      <p>{text || 'Loading…'}</p>
    </div>
  </span>
{/if}

<style>
  .rule {
    font: 10px/1 ui-monospace, monospace;
    color: #9d8ad8;
    background: none;
    border: 1px solid #3a3150;
    border-radius: 4px;
    padding: 1px 4px;
    margin-left: 4px;
    vertical-align: 1px;
  }
  .rule:hover {
    background: #2a2440;
  }
  .pop p {
    margin: 4px 0 0;
    color: #d8d2ea;
  }
  .pop {
    inline-size: min(19rem, calc(100vw - 2 * var(--sp-2)));
    max-block-size: min(24rem, calc(100dvh - 2 * var(--sp-2)));
    overflow: auto;
    background: #14121c;
    color: var(--text);
    border: 1px solid #6b4ea0;
    border-radius: var(--radius-s);
    padding: var(--sp-2) var(--sp-3);
    box-shadow: var(--shadow);
    font-size: var(--fs-s);
    white-space: pre-wrap;
  }
  @supports (position-anchor: --a) {
    .pop {
      inset: auto;
      margin: var(--sp-1) 0;
      position-area: block-end span-inline-start;
      position-try-fallbacks: flip-block, flip-inline, flip-block flip-inline;
    }
  }</style>
