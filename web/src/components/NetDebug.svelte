<script lang="ts">
  // The lobby's connection panel, a development aid to be removed (docs/ROADMAP.md, online play E): how this
  // page reaches each player (direct or TURN, both chosen candidates, round trip), everyone's public address
  // as the server saw it, and what failed. Shown by components/Online.svelte; nothing else depends on it.
  import { m } from '#lib/paraglide/messages.js';
  import type { Candidate } from '../net/room';
  import { online } from '../net/online.svelte';

  const net = $derived(online.net);
  // Every member but this page, connected or not, with how this page reaches them.
  const rows = $derived(
    online.members
      .filter(([id]) => id !== online.me)
      .map(([id, mem]) => ({ id, mem, peer: net?.peers.find((p) => p.user === id) })),
  );
  const me = $derived(online.members.find(([id]) => id === online.me)?.[1]);

  const cand = (c: Candidate | undefined): string =>
    c ? `${c.type} ${c.address}${c.port ? ':' + c.port : ''} ${c.protocol}${c.server ? ' · ' + c.server : ''}` : '–';
  const time = (t: number): string => new Date(t).toLocaleTimeString();
</script>

{#if net}
  <details class="netdebug" open>
    <summary>{m.netdebug_title()}</summary>
    <dl>
      <dt>{m.netdebug_your_ip()}</dt>
      <dd><code>{net.ip || me?.ip || '–'}</code></dd>
      <dt>{m.netdebug_turn()}</dt>
      <dd>{net.turn ? m.netdebug_yes() : m.netdebug_no()}{#if net.ice !== 'all'}{' · '}<code>?ice={net.ice}</code>{/if}</dd>
      <dt>{m.netdebug_signalling()}</dt>
      <dd>{net.signalling === 'own' ? m.netdebug_signalling_own() : m.netdebug_signalling_public()}</dd>
    </dl>
    {#if rows.length}
      <div class="scroll">
        <table>
          <thead>
            <tr>
              <th>{m.netdebug_player()}</th>
              <th>{m.netdebug_ip()}</th>
              <th>{m.netdebug_state()}</th>
              <th>{m.netdebug_route()}</th>
              <th>{m.netdebug_this_side()}</th>
              <th>{m.netdebug_their_side()}</th>
              <th>{m.netdebug_rtt()}</th>
            </tr>
          </thead>
          <tbody>
            {#each rows as r (r.id)}
              <tr>
                <td>{r.mem.name}</td>
                <td><code>{r.mem.ip ?? '–'}</code></td>
                <td>{r.peer?.state ?? '–'}</td>
                <td class:turn={r.peer?.route === 'turn'}>{r.peer?.route || '–'}</td>
                <td><code>{cand(r.peer?.local)}</code></td>
                <td><code>{cand(r.peer?.remote)}</code></td>
                <td>{r.peer?.rtt !== undefined ? m.online_rtt({ ms: r.peer.rtt }) : '–'}</td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    {/if}
    {#if net.failures.length}
      <p class="label">{m.netdebug_failures()}</p>
      <ul>
        {#each net.failures as f (f.at + f.code + f.peer)}
          <li><code>{time(f.at)} {f.code}</code> {f.message}</li>
        {/each}
      </ul>
    {/if}
  </details>
{/if}

<style>
  .netdebug {
    margin: var(--sp-3) 0;
    padding: var(--sp-2) var(--sp-3);
    border: 1px dashed var(--line-strong);
    border-radius: var(--radius-m);
    font-size: var(--fs-s);
  }
  summary {
    cursor: pointer;
    color: var(--text-muted);
    font-weight: 600;
  }
  dl {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: var(--sp-1) var(--sp-3);
    margin: var(--sp-2) 0;
  }
  dt {
    color: var(--text-muted);
  }
  dd {
    margin: 0;
    overflow-wrap: anywhere;
  }
  /* The table scrolls inside the panel on a narrow screen; the page never does. */
  .scroll {
    overflow-x: auto;
  }
  table {
    border-collapse: collapse;
    white-space: nowrap;
  }
  th,
  td {
    text-align: start;
    padding: var(--sp-1) var(--sp-2);
    border-top: 1px solid var(--line);
  }
  th {
    color: var(--text-muted);
    font-weight: 600;
  }
  td.turn {
    color: var(--pick);
    font-weight: 600;
  }
  .label {
    margin: var(--sp-2) 0 0;
    color: var(--text-muted);
  }
  ul {
    margin: var(--sp-1) 0 0;
    padding-inline-start: var(--sp-3);
  }
</style>
