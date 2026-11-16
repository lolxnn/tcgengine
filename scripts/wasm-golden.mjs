// Run the golden game compiled to wasm32-unknown-unknown and compare with the pinned hashes.
// usage: cargo build --release -p tcg-wasm-golden --target wasm32-unknown-unknown && node scripts/wasm-golden.mjs
import { readFileSync } from "node:fs";
const path = new URL("../target/wasm32-unknown-unknown/release/tcg_wasm_golden.wasm", import.meta.url);
const { instance } = await WebAssembly.instantiate(readFileSync(path), {});
const hex = (i) => BigInt.asUintN(64, instance.exports.golden_part(i)).toString(16).padStart(16, "0");
const db = hex(0) + hex(1), game = hex(2) + hex(3);
const want = { db: "3aff3b9da727eeb22f156338ffcd3691", game: "2458f29ad950c7ebb7b43e25dbeba6be" };
console.log(`wasm32 card db hash ${db}\nwasm32 game hash    ${game}`);
if (db !== want.db || game !== want.game) { console.error("MISMATCH with native golden values"); process.exit(1); }
console.log("wasm32 matches native");
