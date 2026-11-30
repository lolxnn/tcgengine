// The simulator's keys: stand-ins for ECDSA, fast enough for hundreds of thousands of records, with
// what matters kept. A key names its user; a signature is a keyed hash of the payload that only the
// key's own signer can make (the verifier, the simulator itself, knows every secret; a peer knows its
// own). Real keys: sign.ts, tested in sign.test.ts.
import type { Bytes, Signer, Verifier } from '../sync.ts';

/** 64 bytes from a secret and a payload: 16 rounds of FNV-1a, each seeded by the round. */
function mac(secret: string, payload: Uint8Array): Bytes {
  const out = new Uint8Array(64);
  const view = new DataView(out.buffer);
  for (let round = 0; round < 16; round++) {
    let h = 0x811c9dc5 ^ Math.imul(round + 1, 0x9e3779b1);
    for (let i = 0; i < secret.length; i++) h = Math.imul(h ^ secret.charCodeAt(i), 0x01000193);
    for (let i = 0; i < payload.length; i++) h = Math.imul(h ^ payload[i], 0x01000193);
    view.setUint32(round * 4, h >>> 0);
  }
  return out;
}

/** A stand-in for SHA-256 that resolves at once (WebCrypto's resolves on its own thread's time). */
export const sha256 = async (data: Uint8Array): Promise<Bytes> => {
  const out = new Uint8Array(32);
  out.set(mac('sha', data).subarray(0, 32));
  return out;
};

export class Keys {
  #secrets = new Map<string, string>();
  constructor(users: string[], random: () => number) {
    for (const u of users) this.#secrets.set(u, `${u}:${Math.floor(random() * 2 ** 52)}`);
  }
  keyOf(user: string): string {
    return `K:${user}`;
  }
  signer(user: string): Signer {
    const secret = this.#secrets.get(user)!;
    return { key: this.keyOf(user), sign: async (p) => mac(secret, p) };
  }
  readonly verifier: Verifier = {
    userOf: async (key) => (key.startsWith('K:') && this.#secrets.has(key.slice(2)) ? key.slice(2) : null),
    verify: async (key, sig, payload) => {
      const secret = this.#secrets.get(key.slice(2));
      if (!secret || sig.length !== 64) return false;
      const want = mac(secret, payload);
      return want.every((b, i) => b === sig[i]);
    },
  };
}
