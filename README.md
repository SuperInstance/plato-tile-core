# plato-tile-core

One `Tile` type + stage traits. Reinvention #5 from
[synergy-brainstorming COMBINATIONS.md](https://github.com/SuperInstance/synergy-brainstorming):
the 25 `plato-tile-*` crates each asked one stage question — score? store?
search? dedup? version? — and each invented its own tile format
(`TileInput`, `ScoringInput`, `SearchableTile`, `RawTile`, `EncodedTile`)
to answer it. Bridges lived in the negative space between formats.

The unasked question: **what is a tile, such that the stages are views of
one lifecycle rather than 25 formats?**

Equation: a tile lifecycle is a conserved pipeline. Every stage is a
transform `Tile -> Result<Tile, Reject>` with a declared invariant —
identity (`id` + `provenance`) conserved by all stages (enforced by the
pipeline itself), only `Store` advances `version`, only `Score` writes
`score` within its budget.

```rust
use plato_tile_core::*;
let mut pipe = Pipeline::new()
    .stage(Validate::default())   // plato-tile-validate gates
    .stage(Score::e2e())          // plato-e2e-pipeline-v2 weights
    .stage(Dedup::default())      // plato-tile-dedup exact + Jaccard
    .stage(Store::new());         // plato-tile-store immutable versions
let ctx = Ctx { query: "constraint theory".into(), now: 1_700_000_000 };
let tile = Tile::new("t1", "What is constraint theory?",
    "Geometric snapping for deterministic computation.", "constraint_theory", 0.9)
    .created_at(ctx.now);
let out = pipe.run(tile, &ctx).unwrap();
assert!(out.score > 0.0 && out.version == 1);
```

Also here, as functions/stages on the same type: `search` (rank, keyword
gate), `diff` (version), `dependents_of` (cascade), deadband `priority`
(P0/P1/P2), `Score::eight_signal()` (plato-tile-scorer weights),
`Tile::to_binary384` (plato-tile-encoder layout, byte for byte), and
`Tile::to_json`/`from_json` — the shared payload schema (id, question,
answer, domain, confidence, polarity, sentiment, tags, timestamps,
telemetry, provenance, dependencies, version, score) that a plato-torch
room export and this pipeline agree on.

Zero dependencies. Originals stay published and untouched; their
behaviors are parity tests here (`tests/parity.rs`), not replacements on
faith. Numbers: [PROVING-GROUND.md](PROVING-GROUND.md).

MIT.

## Install

```toml
[dependencies]
plato-tile-core = "0.1"
```

## Related

- [tile-refiner](https://github.com/SuperInstance/tile-refiner) — Python feeder: raw submissions in, structured tiles out
- [conservation-core](https://github.com/SuperInstance/conservation-core) — sibling core: budgets, ledger, drift audit
