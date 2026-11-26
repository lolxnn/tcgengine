<script lang="ts">
  // A person: their picture, or their initial in a disc until they have one.
  //
  // `initial` replaces the name's first letter (a seat number for "Player 2").
  //
  //   <Avatar name="Ana" />            <Avatar name="Bo" src={url} size={44} />
  let { name, src = '', size = 36, initial = '' }: { name: string; src?: string; size?: number; initial?: string } = $props();
  const shown = $derived(initial || name.trim().charAt(0).toUpperCase() || '?');
</script>

<span class="avatar" style:--size="{size}px" title={name}>
  {#if src}<img {src} alt={name} />{:else}<span aria-hidden="true">{shown}</span>{/if}
</span>

<style>
  .avatar {
    display: inline-grid;
    place-items: center;
    flex: none;
    width: var(--size);
    height: var(--size);
    border-radius: 50%;
    overflow: hidden;
    background: var(--surface-2);
    border: 1px solid var(--line-strong);
    color: var(--text-muted);
    font-weight: 600;
    font-size: calc(var(--size) * 0.4);
  }
  img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
</style>
