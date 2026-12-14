// Runs the golden game compiled to wasm32 and prints its hash in hex (arch: verification.golden).
// usage: node scripts/golden-wasm.mjs target/wasm32-unknown-unknown/release/tcg_golden.wasm
import { readFileSync } from "node:fs";

const path = process.argv[2] ?? "target/wasm32-unknown-unknown/release/tcg_golden.wasm";
const { instance } = await WebAssembly.instantiate(readFileSync(path), {});
const bytes = [];
for (let i = 0; i < 4; i++) {
  const w = instance.exports.golden_word(i) >>> 0;
  for (let k = 0; k < 4; k++) bytes.push((w >>> (8 * k)) & 0xff);
}
console.log(bytes.map((b) => b.toString(16).padStart(2, "0")).join(""));
