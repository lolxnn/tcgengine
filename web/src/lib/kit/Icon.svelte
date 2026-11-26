<script lang="ts" module>
  // One style for every icon: a 24×24 grid, filled transport shapes, 2px round strokes for the rest.
  const FILLED = {
    play: 'M7 4.5v15l12-7.5z',
    pause: 'M6 5h4v14H6zM14 5h4v14h-4z',
    back: 'M18 5v14L9 12zM5.5 5h2.5v14H5.5z',
    forward: 'M6 5v14l9-7zM16 5h2.5v14H16z',
    start: 'M20 5v14l-8-7zM12 5v14l-8-7zM2.5 5h2v14h-2z',
    end: 'M4 5v14l8-7zM12 5v14l8-7zM19.5 5h2v14h-2z',
    up: 'M12 3l8 9h-5v9H9v-9H4z',
    down: 'M12 21l8-9h-5V3H9v9H4z',
    bolt: 'M13.5 2 4 13.5h7L10 22l10-12h-7z',
  };
  const LINES = {
    history: 'M12 7v5l3.5 2M3.5 12a8.5 8.5 0 1 0 2.8-6.3M3 4v4h4',
    report: 'M5 21V4M5 5h13l-3 4.5 3 4.5H5',
    undo: 'M9 6 4.5 10.5 9 15M5 10.5h9a5 5 0 0 1 0 10h-3',
    redo: 'm15 6 4.5 4.5L15 15M19 10.5h-9a5 5 0 0 0 0 10h3',
    skip: 'm5 6 6 6-6 6M13 6l6 6-6 6',
    log: 'M4 6h16M4 12h16M4 18h10',
    eye: 'M2.5 12S6 5.5 12 5.5 21.5 12 21.5 12 18 18.5 12 18.5 2.5 12 2.5 12zM12 9.2a2.8 2.8 0 1 1 0 5.6 2.8 2.8 0 0 1 0-5.6z',
    library: 'M7 3.5h11v15H7zM4 7v14h11',
    hand: 'M4 8.5 9 7l3 11-5 1.5zM10 5h5v12h-2M17 7l4 1-3 11-3-1',
    grave: 'M6 20V10a6 6 0 0 1 12 0v10M3.5 20.5h17M12 8.5v6M9.8 10.7h4.4',
    robot: 'M5 9h14v10H5zM12 9V5M12 4.5v.1M9 13.5v1M15 13.5v1',
    exile: 'M12 3.5a8.5 8.5 0 1 1 0 17 8.5 8.5 0 0 1 0-17zM6 18 18 6',
    command: 'M3.5 18.5h17M4.5 18.5 3 8l5 4 4-7 4 7 5-4-1.5 10.5',
    menu: 'M4 6.5h16M4 12h16M4 17.5h16',
    stack: 'M12 3 21 8l-9 5-9-5zM3 12.5l9 5 9-5M3 16.5l9 5 9-5',
    close: 'M6 6l12 12M18 6 6 18',
    person: 'M12 4.5a3.5 3.5 0 1 1 0 7 3.5 3.5 0 0 1 0-7zM5 20c.6-3.6 3.4-5.5 7-5.5s6.400 1.900 7 5.500',
  };
  export type IconName = keyof typeof FILLED | keyof typeof LINES;
</script>

<script lang="ts">
  let { name, size = 16 }: { name: IconName; size?: number } = $props();
  const filled = $derived(name in FILLED);
  const d = $derived({ ...FILLED, ...LINES }[name]);
</script>

<svg
  class="icon"
  viewBox="0 0 24 24"
  width={size}
  height={size}
  aria-hidden="true"
  fill={filled ? 'currentColor' : 'none'}
  stroke={filled ? 'none' : 'currentColor'}
  stroke-width="2"
  stroke-linecap="round"
  stroke-linejoin="round"><path {d} /></svg>

<style>
  .icon {
    display: inline-block;
    flex: none;
    vertical-align: -3px;
  }
</style>
