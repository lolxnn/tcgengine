// The connection log of online play (docs/architectures/multiplayer.md §10): what
// /api/ice handed out and what the pages report about their connections (/api/net), one JSON line each,
// in NET_LOG_DIR/net_<day>.jsonl (UTC days). coturn writes its own turn_<day>.log in the same directory
// (compose.yaml). Both are deleted after NET_LOG_DAYS days (30). NET_LOG_DIR unset: nothing is kept.
// It is there to see who uses the TURN server (it relays for anyone holding credentials, which any page
// can ask for) and how many players need it rather than a direct connection (scripts/net-usage.py).
import { appendFileSync, mkdirSync, readdirSync, unlinkSync } from 'node:fs';
import { join, resolve } from 'node:path';

const KEEP_DAYS = Number(process.env.NET_LOG_DAYS ?? 30);
/** A log's name: ours, or coturn's daily file. */
const DAILY = /^(net|turn)_(\d{4}-\d{2}-\d{2})\.(jsonl|log)$/;

let pruned = '';

export const netLogDir = (): string | null => (process.env.NET_LOG_DIR ? resolve(process.env.NET_LOG_DIR) : null);

/** Appends one line to today's log; once a day, deletes the logs past their days. */
export function netLog(ip: string, line: Record<string, unknown>): void {
  const dir = netLogDir();
  if (!dir) return;
  const now = new Date();
  const day = now.toISOString().slice(0, 10);
  try {
    mkdirSync(dir, { recursive: true });
    appendFileSync(join(dir, `net_${day}.jsonl`), JSON.stringify({ t: now.toISOString(), ip, ...line }) + '\n');
    if (pruned !== day) {
      pruned = day;
      const oldest = new Date(now.getTime() - KEEP_DAYS * 86_400_000).toISOString().slice(0, 10);
      for (const f of readdirSync(dir)) {
        const m = DAILY.exec(f);
        if (m && m[2] < oldest) unlinkSync(join(dir, f));
      }
    }
  } catch (e) {
    console.error('net log:', e instanceof Error ? e.message : e);
  }
}

/** A browser's id as the page sends it: what it is made of (room.ts), at most 32 characters. */
export const clientId = (s: unknown): string => (typeof s === 'string' && /^[0-9a-f]{8,32}$/.test(s) ? s : '');

/** At most `per` calls an hour from one address (a page pings every two minutes). */
export function limiter(per: number): (ip: string) => boolean {
  let start = Date.now();
  let counts = new Map<string, number>();
  return (ip) => {
    if (Date.now() - start > 3_600_000) {
      start = Date.now();
      counts = new Map();
    }
    const n = (counts.get(ip) ?? 0) + 1;
    counts.set(ip, n);
    return n <= per;
  };
}
