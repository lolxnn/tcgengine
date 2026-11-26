<script lang="ts">
  // A setting that is on or off, with its label. `bind:checked`; `toggle` draws it as a switch
  // (a setting that applies at once), a plain box otherwise (one of several choices in a form).
  //
  //   <Checkbox bind:checked={settings.autoPay} toggle label={m.settings_autopay()} />
  import type { HTMLInputAttributes } from 'svelte/elements';

  let {
    checked = $bindable(false),
    label,
    hint = '',
    toggle = false,
    ...rest
  }: Omit<HTMLInputAttributes, 'type' | 'checked'> & { checked?: boolean; label: string; hint?: string; toggle?: boolean } = $props();
</script>

<label class="check" class:toggle title={hint || undefined}>
  <input {...rest} type="checkbox" role={toggle ? 'switch' : undefined} bind:checked />
  <span class="label">{label}</span>
</label>

<style>
  .check {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-2);
    min-height: 28px;
    cursor: pointer;
    font-size: var(--fs-m);
  }
  input {
    width: 16px;
    height: 16px;
    margin: 0;
    accent-color: var(--accent);
    cursor: pointer;
  }
  input:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
  .toggle input {
    appearance: none;
    position: relative;
    width: 30px;
    height: 18px;
    border: 1px solid var(--line-strong);
    border-radius: 9px;
    background: var(--surface-sunken);
    transition: background var(--dur-fast) var(--ease);
  }
  .toggle input::after {
    content: '';
    position: absolute;
    top: 2px;
    left: 2px;
    width: 12px;
    height: 12px;
    border-radius: 50%;
    background: var(--text-muted);
    transition:
      transform var(--dur-fast) var(--ease),
      background var(--dur-fast) var(--ease);
  }
  .toggle input:checked {
    background: var(--accent-surface);
    border-color: var(--accent);
  }
  .toggle input:checked::after {
    transform: translateX(12px);
    background: var(--accent-text);
  }
  @media (max-width: 760px), (max-height: 520px) {
    .check {
      min-height: 44px;
    }
  }
</style>
