// A room: the shared document (Yjs), saved in this browser, carried between peers by Trystero. The
// only module that knows either library.
import { IndexeddbPersistence } from 'y-indexeddb';
import * as Y from 'yjs';
import type { Entry } from './history';

export interface Member {
  name: string;
  deck: string;
  version: string;
  joined: number;
  /** Watches instead of playing (a seat is never theirs). */
  watch?: boolean;
  /** The public address the server saw for this player (/api/ice), shown in the lobby's connection
   * panel. A development aid (components/NetDebug.svelte); peers see each other's addresses anyway. */
  ip?: string;
}

/** One end of a connection, as WebRTC's statistics give it. Chrome shows a host candidate's address as
 * an mDNS name (`….local`); a STUN (`srflx`) or TURN (`relay`) candidate's in full. */
export interface Candidate {
  type: string;
  address: string;
  port?: number;
  protocol: string;
  /** For this side's STUN or TURN candidate: the server it came from. */
  server?: string;
}

/** How the data reaches a peer: straight between the two browsers (`direct`: one network, or through
 * their NATs), or through the TURN server (`turn`); '' while it isn't connected. (Which kind of direct
 * isn't told: Chrome hides the addresses, and a candidate learned during the checks, `prflx`, is a
 * symmetric NAT's mapping or a loopback address alike. `pair` has the types.) */
export type Route = 'direct' | 'turn' | '';

export interface PeerNet {
  /** Trystero's id of the connection, and the player's (`Member`'s) id. */
  peer: string;
  user: string;
  state: RTCPeerConnectionState | 'none';
  route: Route;
  /** udp, tcp; for `turn`, how this browser reaches the TURN server. */
  protocol: string;
  /** The chosen candidates' types, this side's then the peer's (`host>prflx`), for reports. */
  pair: string;
  /** Round trip, ms. */
  rtt?: number;
  /** The chosen pair's two ends. */
  local?: Candidate;
  remote?: Candidate;
}

/** A connection that failed, as Trystero reports it. */
export interface NetFailure {
  code: string;
  peer: string;
  message: string;
  at: number;
}

/** Which candidates this page may use (`?ice=`): all of them; only TURN (what two symmetric NATs
 * leave, to test that path); only this machine's own addresses (no STUN, no TURN). */
export type IceMode = 'all' | 'relay' | 'host';

export interface Net {
  ice: IceMode;
  /** The server gave TURN servers. */
  turn: boolean;
  /** The server keeps the connection log: report to it (online.svelte.ts). */
  log: boolean;
  /** The signalling relay: ours (`/relay` or `?relay=`), or the public Nostr relays. */
  signalling: 'own' | 'public';
  /** This page's public address, as the server saw it ('' without a server). */
  ip: string;
  peers: PeerNet[];
  failures: NetFailure[];
}

export interface Room {
  me: string;
  /** This page's public address, as the server saw it ('' without a server). */
  ip: string;
  entries(): ReadonlyMap<string, Entry>;
  members(): ReadonlyMap<string, Member>;
  connected(): ReadonlySet<string>;
  /** How each peer is connected, and what failed (multiplayer.md §1). */
  net(): Promise<Net>;
  write(e: Entry): void;
  setMember(m: Member): void;
  onChange(f: () => void): void;
  leave(): Promise<void>;
}

/** Not a project's name: public signalling relays see a hash of it. */
const APP = '7c1f0b52-3c0e-4a1d-9b57-2f6d8f0c9a41';

export const newId = (): string => {
  const b = crypto.getRandomValues(new Uint8Array(16));
  return [...b].map((x) => x.toString(16).padStart(2, '0')).join('');
};

interface Ice {
  iceServers: { urls: string | string[]; username?: string; credential?: string }[];
  /** The server keeps the connection log (multiplayer.md): the page reports to /api/net. */
  log: boolean;
  ip: string;
}

const CLIENT = 'tcg-client';
/** This browser's id in the connection log and in its TURN username: random, kept here. */
export function clientId(): string {
  try {
    let id = localStorage.getItem(CLIENT);
    if (!id) localStorage.setItem(CLIENT, (id = newId()));
    return id;
  } catch {
    return '';
  }
}

/** The TURN servers this server offers (`/api/ice`); none if it offers none or can't be asked. */
async function iceOf(): Promise<Ice> {
  try {
    const u = new URL('/api/ice', location.origin);
    u.searchParams.set('client', clientId());
    const r = await fetch(u);
    if (r.ok) {
      const j = (await r.json()) as Partial<Ice>;
      return { iceServers: j.iceServers ?? [], log: j.log === true, ip: typeof j.ip === 'string' ? j.ip : '' };
    }
  } catch {
    // (No server: STUN only.)
  }
  return { iceServers: [], log: false, ip: '' };
}

type Stat = Record<string, unknown> & { id: string; type: string };

function candidate(s: Stat | undefined): Candidate | undefined {
  if (!s) return undefined;
  return {
    type: String(s.candidateType ?? ''),
    address: String(s.address ?? s.ip ?? ''),
    port: typeof s.port === 'number' ? s.port : undefined,
    protocol: String((s.candidateType === 'relay' && s.relayProtocol) || s.protocol || ''),
    server: typeof s.url === 'string' && s.url ? s.url : undefined,
  };
}

/** How a connection carries its data: the candidate pair it chose (WebRTC statistics). */
async function route(c: RTCPeerConnection | null): Promise<Omit<PeerNet, 'peer' | 'user'>> {
  if (!c) return { state: 'none', route: '', protocol: '', pair: '' };
  const none = { state: c.connectionState, route: '' as Route, protocol: '', pair: '' };
  let stats: RTCStatsReport;
  try {
    stats = await c.getStats();
  } catch {
    return none;
  }
  const all = new Map<string, Stat>();
  stats.forEach((s: Stat) => all.set(s.id, s));
  const transport = [...all.values()].find((s) => s.type === 'transport' && s.selectedCandidatePairId);
  const pair =
    (transport && all.get(transport.selectedCandidatePairId as string)) ??
    [...all.values()].find((s) => s.type === 'candidate-pair' && s.state === 'succeeded' && s.nominated);
  if (!pair) return none;
  const local = all.get(pair.localCandidateId as string);
  const remote = all.get(pair.remoteCandidateId as string);
  const [l, r] = [local?.candidateType, remote?.candidateType];
  return {
    state: c.connectionState,
    route: l === 'relay' || r === 'relay' ? 'turn' : 'direct',
    protocol: String((l === 'relay' && local?.relayProtocol) || local?.protocol || ''),
    pair: `${l}>${r}`,
    rtt: typeof pair.currentRoundTripTime === 'number' ? Math.round(pair.currentRoundTripTime * 1000) : undefined,
    local: candidate(local),
    remote: candidate(remote),
  };
}

export async function openRoom(id: string): Promise<Room> {
  // One tab per room: two would answer for the same player.
  const free = await new Promise<boolean>((done) => {
    void navigator.locks.request(`tcg-room-${id}`, { ifAvailable: true }, (lock) => {
      done(!!lock);
      return lock ? new Promise<void>(() => {}) : undefined;
    });
  });
  if (!free) throw new Error('This room is already open in another tab.');

  const doc = new Y.Doc();
  const saved = new IndexeddbPersistence(`tcg-room-${id}`, doc);
  await saved.whenSynced;
  void navigator.storage?.persist?.();
  const entries = doc.getMap<Entry>('entries');
  const members = doc.getMap<Member>('members');

  // A relay of our own instead of the public ones: `?relay=ws://…` (tests), or the path on this
  // server that the build was made for (the Dockerfile). `?relay=public`: the public ones anyway.
  const query = new URLSearchParams(location.search);
  const asked = query.get('relay');
  const own = import.meta.env.VITE_RELAY as string | undefined;
  const here = own ? `${location.protocol === 'https:' ? 'wss' : 'ws'}://${location.host}${own}` : null;
  const relay = asked === 'public' ? null : (asked ?? here);
  const ice = (['relay', 'host'] as const).find((x) => x === query.get('ice')) ?? 'all';
  const served = await iceOf();
  const turn = ice === 'host' ? [] : served.iceServers;
  const config = {
    appId: APP,
    turnConfig: turn,
    // `host`: no STUN either (Trystero adds its own STUN servers unless the list is given).
    rtcConfig: ice === 'relay' ? { iceTransportPolicy: 'relay' as const } : ice === 'host' ? { iceServers: [] } : undefined,
  };
  const room = relay
    ? (await import('@trystero-p2p/ws-relay')).joinRoom({ ...config, relayConfig: { urls: [relay] } }, id)
    : (await import('trystero')).joinRoom(config, id);
  const me = (await room.getSelf()).userId;

  const listeners: (() => void)[] = [];
  const changed = () => listeners.forEach((f) => f());

  // What failed, latest first, a few: a peer that never connects is in nobody's lobby, so this is the
  // only trace of them.
  let failures: NetFailure[] = [];
  room.onError((e) => {
    const peer = 'peerId' in e ? (e.peerId ?? '') : '';
    failures = [{ code: e.code, peer, message: e.message, at: Date.now() }, ...failures.filter((f) => f.peer !== peer || f.code !== e.code)].slice(0, 8);
    console.warn('room:', e.code, e.message);
    changed();
  });
  const update = room.makeAction<Uint8Array>('update');
  // "I have this much": answered with what's missing.
  const have = room.makeAction<Uint8Array>('have');
  const quiet = (p: Promise<unknown>) => void p.catch(() => {});
  const ask = (target?: string) => quiet(have.send(Y.encodeStateVector(doc), target ? { target } : undefined));

  update.onMessage((u) => Y.applyUpdate(doc, u, 'peer'));
  have.onMessage((v, { peerId }) => {
    quiet(update.send(Y.encodeStateAsUpdate(doc, v), { target: peerId }));
  });
  doc.on('update', (u: Uint8Array, origin: unknown) => {
    // What a peer brought is passed on too: two who can't connect directly play through a third.
    // (Nothing new makes no update, so this ends.)
    if (origin !== saved) quiet(update.send(u));
    changed();
  });
  room.onPeerJoin(
    ({ peerId }) => {
      failures = failures.filter((f) => f.peer !== peerId);
      ask(peerId);
      changed();
    },
    { replay: true },
  );
  room.onPeerLeave(changed);
  // Whatever was lost on the way is asked for again.
  const timer = setInterval(() => ask(), 5000);

  return {
    me,
    ip: served.ip,
    entries: () => new Map(entries.entries()),
    members: () => new Map(members.entries()),
    connected: () => new Set(Object.keys(room.getUsers())),
    async net() {
      const peers = await Promise.all(
        Object.entries(room.getPeers()).map(async ([peer, p]) => ({ peer, user: p.userId, ...(await route(p.connection)) })),
      );
      return { ice, turn: turn.length > 0, log: served.log, signalling: relay ? 'own' : 'public', ip: served.ip, peers, failures };
    },
    write(e) {
      // A client id of its own for each entry: Yjs applies one client's updates in order, so a lost
      // entry would hold back the later ones (multiplayer.md, "What we don't write").
      doc.clientID = Math.floor(Math.random() * Number.MAX_SAFE_INTEGER);
      entries.set(e.id, e);
    },
    setMember(m) {
      doc.clientID = Math.floor(Math.random() * Number.MAX_SAFE_INTEGER);
      members.set(me, m);
    },
    onChange: (f) => void listeners.push(f),
    async leave() {
      clearInterval(timer);
      await room.leave();
      await saved.destroy();
    },
  };
}
