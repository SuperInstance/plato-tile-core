//! Build a small pipeline: mint -> validate -> score -> dedup -> store,
//! then search. The 25 stage crates, as stages.
use plato_tile_core::*;

fn main() {
    let now = 1_700_000_000;
    let ctx = Ctx {
        query: "constraint theory".into(),
        now,
    };
    let mut pipe = Pipeline::new()
        .stage(Validate::default())
        .stage(Score::e2e())
        .stage(Dedup::default())
        .stage(Store::new());
    println!("stages: {:?}", pipe.stage_names());

    let tiles = vec![
        Tile::new(
            "t1",
            "What is constraint theory?",
            "Geometric snapping for deterministic computation.",
            "constraint_theory",
            0.9,
        )
        .created_at(now),
        Tile::new(
            "t2",
            "What is deadband protocol?",
            "P0 rocks, P1 channels, P2 optimize.",
            "deadband",
            0.85,
        )
        .created_at(now),
        Tile::new(
            "t3",
            "What is constraint theory?",
            "Geometric snapping for deterministic computation.",
            "constraint_theory",
            0.9,
        )
        .created_at(now),
        Tile::new("t4", "Short", "Short", "test", 0.1).created_at(now),
    ];
    let (accepted, rejected) = pipe.run_batch(tiles, &ctx);
    for t in &accepted {
        println!(
            "accepted {} v{} score={:.4} priority={:?}",
            t.id,
            t.version,
            t.score,
            priority(t)
        );
        println!("  json: {}", t.to_json());
    }
    for (id, r) in &rejected {
        println!("rejected {id} at {}: {}", r.stage, r.reason);
    }
    for (score, t) in search(&accepted, &ctx) {
        println!("search hit {} score={score:.4}", t.id);
    }
    println!("checksum {:016x}", checksum(&accepted));
}
