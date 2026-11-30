// Keys (sign.ts): a key's user id is the one Trystero gives it (a Trystero upgrade that derives it
// otherwise fails here, not in a room), and a record signed by a key verifies with it and no other.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { createUserIdentity } from 'trystero';
import { newSigner, verifier } from '../sign.ts';
import { payloadOf } from '../sync.ts';

test("a key's user id is Trystero's", async () => {
  for (let i = 0; i < 5; i++) {
    const id = await createUserIdentity();
    assert.equal(await verifier.userOf(`${id.signPubJwk.x}.${id.signPubJwk.y}`), id.userId);
  }
  assert.equal(await verifier.userOf('not a key'), null);
});

test('a signature verifies with its key only, and only over what was signed', async () => {
  const [a, b] = [await newSigner(), await newSigner()];
  const rec = { s: 'AAAAAAAAAAAA', n: 3, b: { k: 'rewind' as const, parent: 'x.1', epoch: 2 } };
  const sig = await a.sign(payloadOf(rec));
  assert.equal(sig.length, 64);
  assert.ok(await verifier.verify(a.key, sig, payloadOf(rec)));
  assert.ok(!(await verifier.verify(b.key, sig, payloadOf(rec))));
  assert.ok(!(await verifier.verify(a.key, sig, payloadOf({ ...rec, b: { ...rec.b, epoch: 3 } }))));
  assert.ok(!(await verifier.verify('nonsense', sig, payloadOf(rec))));
});

test("Trystero's own signature verifies", async () => {
  const id = await createUserIdentity();
  const p = payloadOf({ s: 'BBBBBBBBBBBB', n: 0, b: { k: 'rewind', parent: 'y.0', epoch: 0 } });
  const sig = new Uint8Array(await id.sign(p));
  assert.ok(await verifier.verify(`${id.signPubJwk.x}.${id.signPubJwk.y}`, sig, p));
});
