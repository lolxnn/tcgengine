// A room: the shared document (Yjs), saved in this browser, carried between peers by Trystero. The
// only module that knows either library.
import type { Entry } from './history';
import { trysteroSigner, verifier } from './sign';
import { oldRoom, openStore } from './store';
import { Sync, type Kind, type Refusal, type Send } from './sync';

/** The room is saved in this browser in the format before signed streams (2026-11-30), which
 * doesn't open any more: the page offers to delete it (store.ts, `deleteOldRoom`). */
export class OldRoom extends Error {
  room: string;
  constructor(room: string) {
    super('This room was saved by an older version of the simulator and can’t be opened any more.');
    this.room = room;
  }
}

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
  /** Caught up with the peers since joining (sync.ts): until then, this page writes no entry. */
  ready(): boolean;
  /** How each peer is connected, and what failed (arch: web.online.rooms). */
  net(): Promise<Net>;
  /** Writes an entry of this player's (signed, saved, then sent); its id at once. */
  write(e: Omit<Entry, 'id' | 'author'>): string;
  /** Everything this page wrote is signed and saved. */
  settled(): Promise<void>;
  setMember(m: Member): void;
  onChange(f: () => void): void;
  /** A record refused: forged, or not its writer's (arch: web.online.history). */
  onRefused(f: (r: Refusal) => void): void;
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
  /** The server keeps the connection log (arch: web.online.server): the page reports to /api/net. */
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
  if (await oldRoom(id)) throw new OldRoom(id);

  const store = await openStore(id);
  void navigator.storage?.persist?.();
  // Loaded before the room is joined, so no message comes in while it loads.
  let wire: Send = () => {};
  const sync = await Sync.open(store, (kind, data, to) => wire(kind, data, to), { verifier });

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
  // This player's key: Trystero's identity, which joinRoom has just loaded or made (sign.ts).
  const signer = await trysteroSigner(APP, me);
  if (!signer) {
    await room.leave();
    store.close();
    throw new Error("This browser's player key can't be read, so it can't sign what it plays. Reload the page.");
  }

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
  // The room's messages, one Trystero action each (sync.ts says what they are).
  const actions = {
    update: room.makeAction<Uint8Array>('update'),
    have: room.makeAction<Uint8Array>('have'),
    diff: room.makeAction<Uint8Array>('diff'),
    sum: room.makeAction<Uint8Array>('sum'),
    proof: room.makeAction<Uint8Array>('proof'),
  } satisfies Record<Kind, unknown>;
  // sync.ts knows peers by user id (what pages name in their links); Trystero sends to connections.
  wire = (kind, data, to) => {
    const target = to ? room.getUsers()[to]?.peerIds : undefined;
    if (to && !target?.length) return;
    void actions[kind].send(data, target ? { target } : undefined).catch(() => {});
  };
  for (const kind of Object.keys(actions) as Kind[]) actions[kind].onMessage((data, { userId }) => sync.receive(kind, data, userId));
  await sync.joinedAs(me, signer);
  sync.onChange(changed);
  room.onPeerJoin(
    ({ peerId, userId }) => {
      failures = failures.filter((f) => f.peer !== peerId);
      sync.joined(userId);
      changed();
    },
    { replay: true },
  );
  room.onPeerLeave(({ peerId, userId }) => {
    // Gone when none of the user's connections is left.
    if (!room.getUsers()[userId]?.peerIds.some((p) => p !== peerId)) sync.left(userId);
    changed();
  });
  const timer = setInterval(() => sync.tick(), 5000);

  return {
    me,
    ip: served.ip,
    entries: () => sync.entries,
    members: () => new Map(sync.members.entries()),
    connected: () => new Set(Object.keys(room.getUsers())),
    async net() {
      const peers = await Promise.all(
        Object.entries(room.getPeers()).map(async ([peer, p]) => ({ peer, user: p.userId, ...(await route(p.connection)) })),
      );
      return { ice, turn: turn.length > 0, log: served.log, signalling: relay ? 'own' : 'public', ip: served.ip, peers, failures };
    },
    ready: () => sync.ready,
    write: (e) => sync.write(e),
    settled: () => sync.settled(),
    setMember: (m) => sync.setMember(m),
    onChange: (f) => void listeners.push(f),
    onRefused: (f) => sync.onRefused(f),
    async leave() {
      clearInterval(timer);
      await room.leave();
      sync.destroy();
      store.close();
    },
  };
}
