# plato-tile-core

**One `Tile` type, and pipeline stages as views of one conserved lifecycle.**
A tile is a unit of agent knowledge — a question, an answer, a domain, a
confidence, provenance. This crate defines the tile once and expresses
validation, scoring, deduplication, versioned storage, search, and encoding
as transforms on that single type, each declaring what it conserves.

```toml
[dependencies]
plato-tile-core = "0.1.5"
```

## Why this exists

Reinvention #5 from
[synergy-brainstorming COMBINATIONS.md](https://github.com/SuperInstance/synergy-brainstorming/blob/main/COMBINATIONS.md).
The 25 `plato-tile-*` crates each asked one stage question — score? store?
search? dedup? version? — and each invented its own tile format
(`TileInput`, `ScoringInput`, `SearchableTile`, `RawTile`, `EncodedTile`)
to answer it. The bridges between formats lived in the negative space
between crates, maintained by nobody. The unasked question: **what is a
tile, such that the stages are views of one lifecycle rather than 25
formats?**

The answer is an equation. A tile lifecycle is a conserved pipeline: every
stage is a transform `Tile -> Result<Tile, Reject>` with a declared
`Invariant` — identity (`id` + `provenance`) is conserved by all stages and
enforced by the pipeline itself, only `Store` advances `version`, only
`Score` writes `score`. A stage that rewrites identity is rejected by the
pipeline, whoever wrote the stage. Rejection is data (`Reject { stage,
reason }`), never a panic.

The original crates stay published and untouched; their behaviors are parity
tests here (`tests/parity.rs`), not replacements on faith. Measured numbers:
[PROVING-GROUND.md](PROVING-GROUND.md).

## Theory

The lifecycle invariant: for every stage `S` and tile `t`, either
`S(t)` is a `Reject` or the output tile has the same `id` and
`provenance` as `t`; only `Store` changes `version` (monotone per id,
`parent_version` = previous version) and only `Score` writes `score`.
The pipeline checks identity after each stage, so the invariant holds
for user-written stages too, not only the built-ins — pinned in
`tests/textbook_invariants.rs` with a deliberately identity-rewriting
stage. Scores are weighted sums of signals in `[0, 1]`-ish ranges with
inherited weights (below); they are comparable within one weighting,
not probabilities, and the e2e weighting sums to 1.10.

## Worked example

```rust
use plato_tile_core::*;

let mut pipe = Pipeline::new()
    .stage(Validate::default()) // confidence/length/freshness gates
    .stage(Score::e2e())        // weighted signal score, keyword-gated
    .stage(Dedup::default())    // exact + Jaccard > 0.9 rejection
    .stage(Store::new());       // immutable versions, monotone per id
let ctx = Ctx { query: "constraint theory".into(), now: 1_700_000_000 };
let tile = Tile::new(
    "t1",
    "What is constraint theory?",
    "Geometric snapping for deterministic computation.",
    "constraint_theory",
    0.9,
)
.created_at(ctx.now);
let out = pipe.run(tile, &ctx).unwrap();
assert!(out.score > 0.0 && out.version == 1);
```

## The stages, precisely

**Validate** (`Invariant::Identity`) rejects tiles failing any gate;
`failures()` returns every failed gate by name. Defaults, from
plato-tile-validate and the e2e pipeline: confidence ≥ 0.3, question and
answer each at least 10 bytes and at most 100,000 bytes combined, non-empty
domain, and age (`ctx.now − created_at`) under 30 days.

**Score** (`Invariant::ScoreBudget`) writes only `tile.score`. A keyword
gate comes first: if `keyword_match(tile, query)` < 0.01 the score is
exactly 0.0 — an irrelevant tile cannot buy rank with confidence. Two
weightings, both preserved from the originals rather than re-tuned:

- `Score::e2e()` — keyword 0.30, confidence 0.25, domain relevance 0.20,
  temporal 0.15, frequency 0.10, controversy 0.10. These sum to 1.10. That
  is the originals' proven composition, kept exactly and documented, not a
  typo to silently fix; scores are therefore comparable within a weighting,
  not probabilities.
- `Score::eight_signal()` — the plato-tile-scorer weights (sum 1.0):
  keyword 0.25, confidence 0.20, domain 0.15, temporal 0.10, ghost 0.10,
  frequency 0.10, controversy 0.05, usage quality 0.05, with signals derived
  from tile telemetry (usage quality = success_rate · min(ln(use_count+1)/10, 1);
  controversy floor 0.3 · confidence when unchallenged).

**Dedup** (`Invariant::Identity`) is stateful across calls: a tile is
rejected as `exact_duplicate` if question and answer both match a seen tile,
or `keyword_jaccard_above_0.9` if the Jaccard similarity of question word
sets, |A∩B|/|A∪B|, exceeds 0.9. It is a linear scan over seen tiles — exact,
and O(seen) per tile (see Limitations).

**Store** (`Invariant::VersionMonotone`) keeps every version immutably:
inserting an existing `id` stamps version n+1 with `parent_version = n`;
rollback is reading an older version, nothing is mutated. `get_latest`,
`get_version`, `version_count`, `all_latest` (sorted by id) read it back.

**Functions on the same type:** `search` (e2e score, keyword gate, ranked
descending with id tie-break), `diff` (which fields changed between
versions), `dependents_of` (cascade lookup over dependency lists),
`priority`/`deadband_boost` (confidence ≥ 0.9 → P0 boost 10, ≥ 0.6 → P1
boost 1, else P2 boost 0), `jaccard`, `is_duplicate`, and `checksum` over a
tile set.

**Codecs.** `Tile::to_json`/`from_json` is the shared payload schema (id,
question, answer, domain, confidence, polarity, sentiment, tags, timestamps,
telemetry, provenance, dependencies, version, score) that a plato-torch room
export and this pipeline agree on; field names are the contract.
`Tile::to_binary384`/`from_binary384` is the plato-tile-encoder 384-byte
layout, byte for byte.

## API guide

| Item | Role |
|---|---|
| `Tile::new(id, question, answer, domain, confidence)`, `.created_at(t)`, `.with_tags(..)`, `.with_sentiment(..)` | construction |
| `Ctx { query, now }` | per-run context; time is supplied, never read from a clock |
| `Pipeline::new().stage(..)`, `run`, `run_batch`, `stage_names` | composition + identity enforcement |
| `Stage` trait (`name`, `invariant`, `apply`) | write your own stage under the same contract |
| `Validate`, `Score::e2e`/`eight_signal`, `Dedup`, `Store` | the four built-in stages |
| `search`, `diff`, `dependents_of`, `priority`, `deadband_boost` | readings over tile sets |
| `to_json`/`from_json`, `to_binary384`/`from_binary384`, `checksum` | wire forms |

## Honest limitations

- **In-memory only.** `Store` and `Dedup` hold state in `HashMap`/`Vec`;
  persistence, replication, and concurrent access are the host's job. There
  is no locking; a `Pipeline` is `&mut` state.
- **Dedup is O(n) per tile, O(n²) per corpus**, and Jaccard is over
  whitespace word sets of the question only — no stemming, no embeddings,
  no semantic similarity. Near-duplicates that rephrase will pass.
- **Scores are heuristics with inherited weights**, not calibrated
  probabilities; the e2e weighting sums to 1.10 by design (above). The
  keyword gate means score is query-relative: the same tile scores 0
  against an unrelated query.
- **JSON is hand-rolled** for this one schema (zero dependencies): it parses
  the payload this crate and plato-torch emit, not arbitrary JSON. Do not
  feed it untrusted general JSON and expect a general parser's errors.
- **Time is caller-supplied** (`Ctx::now`, unix seconds). Freshness and
  temporal signals are only as honest as that input.

## References

- Jaccard, P. (1912). The distribution of the flora in the alpine zone.
  *New Phytologist* 11(2), 37–50. (The similarity coefficient Dedup uses.)
- Design record: [SuperInstance/synergy-brainstorming
  COMBINATIONS.md #5](https://github.com/SuperInstance/synergy-brainstorming/blob/main/COMBINATIONS.md);
  parity behaviors are pinned in `tests/parity.rs` against the original
  `plato-tile-*` crates.

## Not this? Look next

- Need raw-submission intake (dedup + TF-IDF structuring)? That feeder is [tile-refiner](https://github.com/SuperInstance/tile-refiner-rs); this crate starts from a structured `Tile` and runs lifecycle stages (Validate/Score/Dedup/Store) as `Tile -> Result<Tile, Reject>` transforms.
- Need persistence/replication/concurrency? In-memory only (`HashMap`/`Vec`), `Pipeline` is `&mut` state; hosts own storage and locking. JSON is hand-rolled for this one schema — not a general JSON parser; do not feed untrusted general JSON.
- Need semantic/embedding dedup? Jaccard over whitespace word sets of the question only; rephrased near-duplicates pass. Scores are heuristics with inherited weights, not calibrated probabilities.

## Goes with

Recipe: tile-refiner output → `Pipeline::new().stage(Validate).stage(Score).stage(Dedup).stage(Store)` → identity (id+provenance) conserved by all stages and enforced by the pipeline; only Store advances `version`, only Score writes `score`; rejection is data (`Reject {stage, reason}`), never a panic. Companions: [conservation-core](https://github.com/SuperInstance/conservation-core) (conserved-lifecycle idea for quantities), [flux-vm-core](https://github.com/SuperInstance/flux-vm-core) (profiles as budgets), [deadband-primitive](https://github.com/SuperInstance/deadband-primitive) (`deadband_boost` reading). Wire forms: `to_json`/`from_json`, `to_binary384`/`from_binary384`, `checksum`.

## Help improve / expand

- New stage under the `Stage` trait (`name`, `invariant`, `apply`): declare what it conserves; done when a test shows the pipeline rejecting an identity-rewriting stage.
- Embedding-based dedup behind a feature: state similarity metric and threshold; Jaccard behaviour must not change silently.
- A stage sequence where identity/version/score invariants break without a `Reject` falsifies the lifecycle claim — submit the tiles.

## Related

- [tile-refiner](https://github.com/SuperInstance/tile-refiner-rs) — the
  feeder: raw submissions in, structured tiles out (dedup + TF-IDF); the
  Python original is [SuperInstance/tile-refiner](https://github.com/SuperInstance/tile-refiner).
- [conservation-core](https://github.com/SuperInstance/conservation-core) —
  sibling core: budgets, ledger, drift audit; the conserved-lifecycle idea
  applied to quantities.
- [flux-vm-core](https://github.com/SuperInstance/flux-vm-core) — sibling
  core: one machine, profiles as budgets.

MIT. Zero dependencies.
