<script lang="ts">
  // A rule reference ("§601.2i"): click for the rule's text.
  import { ruleText } from '../lib/rules';

  let { rule }: { rule: string } = $props();
  let open = $state(false);
  let text = $state('');

  async function toggle(e: MouseEvent) {
    e.stopPropagation();
    open = !open;
    if (open && !text) text = await ruleText(rule);
  }
</script>

{#if rule}
  <span class="wrap">
    <button class="rule" onclick={toggle} title="Comprehensive Rules {rule}">§{rule}</button>
    {#if open}
      <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
      <div class="pop" onclick={(e) => e.stopPropagation()}>
        <b>{rule}</b>
        <p>{text || 'Loading…'}</p>
      </div>
    {/if}
  </span>
{/if}

<style>
  .wrap {
    position: relative;
  }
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
  .pop {
    position: absolute;
    right: 0;
    top: 18px;
    z-index: 45;
    width: 300px;
    background: #14121c;
    border: 1px solid #6b4ea0;
    border-radius: 8px;
    padding: 8px 10px;
    box-shadow: var(--shadow);
    font-size: 12px;
    white-space: pre-wrap;
  }
  .pop p {
    margin: 4px 0 0;
    color: #d8d2ea;
  }
</style>
