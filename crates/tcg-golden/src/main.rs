//! Prints the golden hash (hex), to compare with the wasm32 build (`scripts/golden-wasm.mjs`).

fn main() {
    let h = tcg_golden::golden_hash();
    println!("{}", h.iter().map(|b| format!("{b:02x}")).collect::<String>());
}
