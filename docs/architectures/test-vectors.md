# Test vectors carried into the rewrite

Status: K0 deliverable 5 of `docs/architectures/v0.5.md`. Data only: the values below were copied
out of the v0.3 tests (`crates/tcg-engine/src/util.rs`, `crates/tcg-ir/src/hash.rs` at
`v0.3-final`) before the code is deleted at K1.

## Carried over: PCG64 reference output

Source, as recorded in v0.3: reference output of pcg-c's `pcg64-demo` (`check-pcg64.out`),
PCG64 XSL-RR 128/64 seeded with state 42, stream 54 (v0.5 B.7). This is an **external** reference,
so the rewritten PRNG must reproduce it. Re-verify against pcg-c's check file when implementing.

```
seed (42, 54); first six next_u64():
0x86b1da1d72062b68
0x1304aa46c9853d39
0xa3670e9e0dd50358
0xf9090e529a7dae00
0xc85b9fd837996f2c
0x606121f8e3919196
```

## Not carried over: v0.3-specific vectors

These pinned v0.3's own implementation choices, not an external standard. Nothing that depends
on them survives the rewrite: replays, snapshots and golden hashes are new (v0.5 §6), so
reproducing them would only mean copying v0.3's algorithms, which §9.2 forbids.

| Vector | v0.3 value | Why it's dropped |
|---|---|---|
| Fisher–Yates + Lemire shuffle of `0..10`, seed (7, 0) | `[8, 9, 1, 3, 5, 6, 4, 0, 7, 2]` | depends on loop direction and sampling details chosen in v0.3 |
| 128-bit hash of `""` | `8a5b56eb48300ea8c3a862b9d5d1e542` | v0.3's hash function was in-tree and unspecified anywhere else |
| 128-bit hash of `"tcg-engine"` | `f0c7b30040de8b82a6bc3f53a26efe8a` | same |

## Proposal for K1

Pin the rewrite against **external** references wherever one exists, so a vector checks the
algorithm and not just itself:

- PRNG: the pcg-c vectors above.
- Hash: pick a published 128-bit non-cryptographic hash (SPEC v0.3 named XXH3-128; Q18 chose SipHash-2-4-128, v0.5 B.7)
  and test it against the official test vectors of that algorithm.
- Shuffle: specify the algorithm exactly in the K1 design (direction, bounded sampling) and pin
  new vectors computed from that specification by hand or by an independent implementation.
