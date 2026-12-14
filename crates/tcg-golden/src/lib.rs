//! The golden game: a fixed setup played by a fixed random agent. Its final hashes must be
//! identical on x86-64, aarch64 and wasm32 (arch: verification.golden). Cards are invented test cards defined
//! here, so the game doesn't depend on files (wasm has no filesystem).

use std::sync::Arc;

use tcg_base::Pcg64;
use tcg_ir::{CardDef, CardType, ManaCost, Supertype};
use tcg_kernel::{CardDb, CardId, Game, Limits, Options, PlayerSetup, Setup};

fn card(name: &str, types: Vec<CardType>, supertypes: Vec<Supertype>, sub: &str, pt: Option<(i32, i32)>) -> CardDef {
    CardDef {
        name: name.into(),
        oracle_id: None,
        mana_cost: pt.map(|_| ManaCost::parse("{2}{G}").expect("cost")),
        supertypes,
        types,
        subtypes: vec![sub.into()],
        power: pt.map(|p| p.0),
        toughness: pt.map(|p| p.1),
        colors: Vec::new(),
        loyalty: None,
        abilities: vec![],
        back: None,
        adventure: None,
        prototype: None,
        bestow: None,
        prepare: None,
        modal: false,
        halves: Vec::new(),
    }
}

/// Play the golden game and return it at its end.
pub fn golden_game() -> Game {
    let db = Arc::new(
        CardDb::new(vec![
            card("Golden Forest", vec![CardType::Land], vec![Supertype::Basic], "forest", None),
            card("Golden Bear", vec![CardType::Creature], vec![], "bear", Some((2, 2))),
            card("Golden Giant", vec![CardType::Creature], vec![], "giant", Some((4, 4))),
            card("Golden Wall", vec![CardType::Artifact, CardType::Creature], vec![], "wall", Some((0, 5))),
        ])
        .expect("golden db"),
    );
    let deck: Vec<CardId> = (0..40u32).map(|i| CardId(if i % 5 < 2 { 0 } else { 1 + i % 3 })).collect();
    let setup = Setup {
        players: vec![
            PlayerSetup {
                deck: deck.clone(),
                battlefield: vec![CardId(1), CardId(2), CardId(3)],
                hand: vec![],
                graveyard: vec![],
                exile: Vec::new(),
                commanders: Vec::new(),
            },
            PlayerSetup {
                deck,
                battlefield: vec![CardId(1), CardId(1), CardId(2)],
                hand: vec![],
                graveyard: vec![],
                exile: Vec::new(),
                commanders: Vec::new(),
            },
        ],
        seed: 2026,
        limits: Limits::default(),
        options: Options::default(),
    };
    let mut g = Game::new(db, setup).expect("golden setup");
    let mut rng = Pcg64::new(2026, 11);
    let mut legal = Vec::new();
    while let Some(p) = g.pending().cloned() {
        g.legal(&mut legal);
        let r = legal[rng.below(legal.len() as u64) as usize].clone();
        g.respond(p.id, r).expect("legal response");
    }
    g
}

/// The golden game's full hash (rules state and knowledge), as 16 bytes.
pub fn golden_hash() -> [u8; 16] {
    golden_game().full_hash().0
}

/// wasm32 export: the `i`-th little-endian 32-bit word of [`golden_hash`].
#[unsafe(no_mangle)]
pub extern "C" fn golden_word(i: u32) -> u32 {
    let h = golden_hash();
    let at = (i as usize % 4) * 4;
    u32::from_le_bytes([h[at], h[at + 1], h[at + 2], h[at + 3]])
}
