use plato_tile_core::*;
struct Rewrite;
impl Stage for Rewrite {
    fn name(&self) -> &'static str {
        "rewrite"
    }
    fn invariant(&self) -> Invariant {
        Invariant::Identity
    }
    fn apply(&mut self, mut tile: Tile, _ctx: &Ctx) -> Result<Tile, Reject> {
        tile.id = "hijacked".into();
        Ok(tile)
    }
}
#[test]
fn pipeline_rejects_identity_rewrite() {
    let mut pipe = Pipeline::new().stage(Rewrite);
    let ctx = Ctx {
        query: "q".into(),
        now: 1_700_000_000,
    };
    let tile = Tile::new(
        "t1",
        "What is constraint theory?",
        "Geometric snapping for deterministic computation.",
        "constraint_theory",
        0.9,
    )
    .created_at(ctx.now);
    assert!(pipe.run(tile, &ctx).is_err());
}
#[test]
fn keyword_gate_zeroes_irrelevant_tile() {
    let ctx = Ctx {
        query: "unrelated zebra topic".into(),
        now: 1_700_000_000,
    };
    let tile = Tile::new(
        "t1",
        "What is constraint theory?",
        "Geometric snapping for deterministic computation.",
        "constraint_theory",
        0.9,
    )
    .created_at(ctx.now);
    let mut pipe = Pipeline::new().stage(Score::e2e());
    let out = pipe.run(tile, &ctx).unwrap();
    assert_eq!(out.score, 0.0);
}
