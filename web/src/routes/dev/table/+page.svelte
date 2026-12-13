<script lang="ts">
  // The real table (components/table/) on a made-up state, for any number of seats and any size of
  // board, without the engine: where a layout is checked for what the page can't start yet (a
  // Commander table of four or six; docs/architectures/web.md §6.4). Open it in /dev/sizes:
  // /dev/sizes?path=/dev/table?seats=4%26perms=6. Development only (a built server answers 404:
  // hooks.server.ts); clicking a card does nothing (no engine). Labels stay English.
  import { page } from '$app/state';
  import Overlays from '../../../components/Overlays.svelte';
  import Table from '../../../components/table/Table.svelte';
  import { game } from '../../../lib/game.svelte';
  import type { Obj, Pending, Player, State } from '../../../lib/types';

  const IMG = (id: string) => `https://cards.scryfall.io/normal/front/${id[0]}/${id[1]}/${id}.jpg`;
  // Their images (cards/images.tsv), as the game shows them. (A card without one is drawn: kit/CardImage.)
  const LANDS: [string, string][] = [
    ['Forest', 'f6302ae7-0947-4a8d-ace4-5e6741aea9ba'],
    ['Mountain', '65d51676-2399-4db9-8c31-c8063be7b94a'],
    ['Island', 'b29cf026-521f-4345-a885-da27f7981759'],
  ];
  const CREATURES: [string, string, number, number][] = [
    ['Colossal Dreadmaw', 'bee08d2f-e875-473c-adc6-8dc286792ab5', 6, 6],
    ['Craw Wurm', '3875f73d-6108-488b-bd34-4cf2c23ce6b3', 6, 4],
    ['Grizzly Bears', '409f9b88-f03e-40b6-9883-68c14c37c0de', 2, 2],
    ['Hill Giant', '14c2be6a-9ca6-4d3a-8dd0-db4ea40799f8', 3, 3],
    ['Llanowar Elves', '01c6f877-6b00-4d57-8a88-36cd3b16edbc', 1, 1],
    ['Serra Angel', '3c31fb9d-ec0d-4555-814d-62642d52c710', 4, 4],
    ['Shivan Dragon', '702c4781-670b-49ae-b511-90ed119841b0', 5, 5],
    ['Giant Spider', '460133e5-00f1-47e2-91fe-c36802ef16a8', 2, 4],
  ];

  const q = page.url.searchParams;
  const seats = Math.max(2, Math.min(6, Number(q.get('seats')) || 4));
  const perms = Math.max(0, Math.min(14, Number(q.get('perms') ?? 4)));
  const lands = Math.max(0, Math.min(14, Number(q.get('lands') ?? 5)));
  const commander = q.get('commander') !== '0';
  // `stack=N`: N spells and abilities on the stack (its place on the board: Table.svelte).
  const stacked = Math.max(0, Math.min(8, Number(q.get('stack') ?? 0)));
  // `pool=1`: mana in every pool (the header's mana line takes room: PlayerHeader.svelte).
  const pool = q.get('pool') === '1' ? [1, 2, 0, 1, 3, 1] : [0, 0, 0, 0, 0, 0];

  let n = 0;
  const obj = (seat: number, name: string, img: string, types: string, pt?: [number, number], tapped = false): Obj => ({
    id: `o${++n}`,
    key: n,
    name,
    img,
    text: '',
    types,
    tapped,
    damage: 0,
    power: pt?.[0] ?? null,
    toughness: pt?.[1] ?? null,
    controller: seat as 0,
    counters: [],
    attached: null,
    token: false,
    ability: false,
    attacking: false,
    attacks: null,
    blocking: [],
    targets: [],
  });

  const battlefield: Obj[] = [];
  const players: Player[] = [];
  for (let s = 0; s < seats; s++) {
    for (let i = 0; i < lands; i++) {
      const [name, id] = LANDS[(s + i) % LANDS.length];
      battlefield.push(obj(s, name, IMG(id), 'Basic Land', undefined, i % 3 === 0));
    }
    for (let i = 0; i < perms; i++) {
      const [name, id, p, t] = CREATURES[(s * 3 + i) % CREATURES.length];
      battlefield.push(obj(s, name, IMG(id), 'Creature', [p, t], i === 1));
    }
    const cmd = CREATURES[(s + 5) % CREATURES.length];
    players.push({
      life: commander ? 40 : 20,
      library: 60,
      lost: false,
      pool: [...pool],
      restricted: [0, 0, 0, 0, 0, 0],
      counters: [],
      hand: s === 0 ? CREATURES.slice(0, 7).map(([name, id, p, t]) => obj(0, name, IMG(id), 'Creature', [p, t])) : [],
      graveyard: [],
      top: [],
      blessed: false,
      command: commander ? [obj(s, cmd[0], IMG(cmd[1]), 'Legendary Creature', [cmd[2], cmd[3]])] : [],
      commanders: commander ? [[n, cmd[0], 0, []]] : [],
    });
  }

  // The stack, bottom first: creature spells of the players in turn, the top one targeting a creature.
  const stack: Obj[] = Array.from({ length: stacked }, (_, i) => {
    const [name, id, p, t] = CREATURES[(i * 5 + 2) % CREATURES.length];
    return obj(i % seats, name, IMG(id), 'Creature', [p, t]);
  });
  const target = battlefield.find((o) => o.power !== null);
  if (stack.length && target) stack[stack.length - 1].targets = [target.id];

  // Typed, unlike the rest of this made-up state: a field the page starts reading fails the type check
  // here instead of breaking this page (as `about` once did).
  const pending: Pending = {
    decider: 0,
    for: 0,
    kind: 'Priority',
    type: 'priority',
    cards: [],
    from: {},
    options: [{ i: 0, label: 'Pass priority', cat: 'pass', obj: null, num: null, to: null }],
    frame: null,
    select: null,
    about: [],
  };

  const state = {
    turn: 5,
    active: 0,
    step: 'PrecombatMain',
    outcome: null,
    daynight: 'night' as const,
    players,
    battlefield,
    stack,
    exile: [],
    pending,
    log: [],
    why: {},
    owed: '',
    recent: [],
    steps: [],
    answers: 3,
    paying: false,
  } as unknown as State;

  game.state = state;
</script>

<svelte:head><title>Table · dev</title></svelte:head>

<Table />
<Overlays />
