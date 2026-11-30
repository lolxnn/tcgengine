// Keys and signatures for the room's records (netcode review 6; multiplayer.md section 2). A player's
// key is the one Trystero already keeps for them (its user identity: ECDSA P-256, in IndexedDB, the
// private key not extractable), so their user id stays what it was. Their user id is a hash of the
// public key, so a record signed by a key proves which user wrote it without asking anyone.
// The derivation is Trystero's (0.27); sign.test.ts checks it against Trystero's own.
import type { Bytes, Signer, Verifier } from './sync';

const enc = new TextEncoder();
const ALGO = { name: 'ECDSA', namedCurve: 'P-256' } as const;
const SIGN = { name: 'ECDSA', hash: 'SHA-256' } as const;
const B62 = '0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz';

function fromB64Url(s: string): Bytes | null {
  if (!/^[A-Za-z0-9_-]+$/.test(s)) return null;
  const bin = atob(s.replace(/-/g, '+').replace(/_/g, '/') + '='.repeat((4 - (s.length % 4)) % 4));
  return Uint8Array.from(bin, (c) => c.charCodeAt(0));
}

/** A compact public key (`x.y`, base64url) as the 65 bytes WebCrypto imports; null if it isn't one. */
function uncompressed(key: string): Bytes | null {
  if (key.length !== 87 || key[43] !== '.') return null;
  const x = fromB64Url(key.slice(0, 43));
  const y = fromB64Url(key.slice(44));
  if (!x || !y || x.length !== 32 || y.length !== 32) return null;
  const out = new Uint8Array(65);
  out[0] = 4;
  out.set(x, 1);
  out.set(y, 33);
  return out;
}

function base62(bytes: Uint8Array, length: number): string {
  let v = 0n;
  for (const b of bytes) v = (v << 8n) | BigInt(b);
  v %= 62n ** BigInt(length);
  let out = '';
  for (let i = 0; i < length; i++) {
    out = B62[Number(v % 62n)] + out;
    v /= 62n;
  }
  return out;
}

/** The user id a key belongs to, as Trystero derives it (`trystero:uid:v1`); null for no key. */
export async function userOf(key: string): Promise<string | null> {
  if (!uncompressed(key)) return null;
  const d = new Uint8Array(await crypto.subtle.digest('SHA-256', enc.encode(`trystero:uid:v1:${key}`)));
  return base62(d, 22);
}

const imported = new Map<string, Promise<CryptoKey | null>>();
function verifyKey(key: string): Promise<CryptoKey | null> {
  let k = imported.get(key);
  if (!k) {
    const raw = uncompressed(key);
    k = raw ? crypto.subtle.importKey('raw', raw, ALGO, false, ['verify']).catch(() => null) : Promise.resolve(null);
    if (imported.size > 256) imported.clear();
    imported.set(key, k);
  }
  return k;
}

export const verifier: Verifier = {
  userOf,
  async verify(key, sig, payload) {
    const k = await verifyKey(key);
    if (!k) return false;
    try {
      return await crypto.subtle.verify(SIGN, k, sig, payload);
    } catch {
      return false;
    }
  },
};

/** A signer over a private key (the simulator's and the tests'). */
export function signerOf(key: string, privateKey: CryptoKey): Signer {
  return { key, sign: async (p) => new Uint8Array(await crypto.subtle.sign(SIGN, privateKey, p)) };
}

/** A new key pair: its compact public key and a signer (tests). */
export async function newSigner(): Promise<Signer> {
  const pair = await crypto.subtle.generateKey(ALGO, true, ['sign', 'verify']);
  const jwk = await crypto.subtle.exportKey('jwk', pair.publicKey);
  return signerOf(`${jwk.x}.${jwk.y}`, pair.privateKey);
}

/** This browser's Trystero identity for `appId`, as a signer, if it is `userId`'s: Trystero keeps
 * it in IndexedDB (`trystero_identity_v1`, store `identities`, under the app id) and joinRoom has
 * just loaded or made it. Null if it isn't there or isn't that user's (another Trystero's layout). */
export async function trysteroSigner(appId: string, userId: string): Promise<Signer | null> {
  const rec = await new Promise<{ userId?: string; signPubJwk?: JsonWebKey; privateKey?: CryptoKey } | undefined>((done) => {
    const open = indexedDB.open('trystero_identity_v1');
    // Not there yet: not made here (an empty database would keep Trystero from making its own).
    open.onupgradeneeded = () => open.transaction?.abort();
    open.onerror = () => done(undefined);
    open.onsuccess = () => {
      const db = open.result;
      try {
        const get = db.transaction('identities', 'readonly').objectStore('identities').get(appId);
        get.onsuccess = () => done(get.result);
        get.onerror = () => done(undefined);
      } catch {
        done(undefined);
      } finally {
        db.close();
      }
    };
  });
  const jwk = rec?.signPubJwk;
  if (!rec?.privateKey || !jwk?.x || !jwk.y || rec.userId !== userId) return null;
  const key = `${jwk.x}.${jwk.y}`;
  return (await userOf(key)) === userId ? signerOf(key, rec.privateKey) : null;
}
