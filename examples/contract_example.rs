// Compile-verified copy of the CONTRACT.md example.
fn main() {
    use plato_tile_core::*;
    let ctx = Ctx {
        query: "constraints".into(),
        now: 1_700_000_000,
    };
    let mut pipe = Pipeline::new()
        .stage(Validate::default())
        .stage(Score::e2e());
    let tile = Tile::new("t1", "What holds?", "The budget holds.", "core", 0.9).created_at(ctx.now);
    let (ok, rejected) = pipe.run_batch(vec![tile], &ctx);
    println!("accepted {} rejected {}", ok.len(), rejected.len());
}
