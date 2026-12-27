# Proving ground — plato-tile-core 0.1.0

2026-12-26. Reinvention #5 (synergy-brainstorming COMBINATIONS.md):
25 plato-tile-* stage crates → one `Tile` + stage traits.

## Parity (originals untouched, behaviors reproduced)

13 parity tests + 1 doctest, green on ProArt (x86_64, cargo 1.93.1) and
Thor (aarch64, cargo 1.100.1):

- e2e accept + exact score: keyword 1/9 (original match is
  punctuation-sensitive, preserved), weights .30/.25/.20/.15/.10/.10
  (sum 1.10, preserved — it is the originals' composition)
- validate rejects: confidence < 0.3, content < 10 chars (e2e gates;
  freshness default 30 d e2e vs 7 d in plato-tile-validate config —
  configurable, difference stated not hidden)
- keyword gate < 0.01 → 0; controversy min(challenges·0.05, 0.3);
  temporal 7-day half-life; frequency min(use,10)/10
- plato-tile-scorer 8-signal weights (sum 1.0), controversy floor
  0.3·confidence unchallenged, usage_quality success·min(ln(n+1)/10,1)
- dedup exact + question Jaccard > 0.9; store immutable versions,
  parent pointers, rollback read; version diff; cascade dependents
- search rank + gate; deadband P0/P1/P2 boosts 10/1/0
- encoder 384-byte layout byte-for-byte (tags 20 B, confidence f32 @372,
  ghost @376, use_count u32 @380) round-trip
- JSON shared payload round-trip incl. sentiment/telemetry/provenance;
  room-export shape (extra fields, any order) parses
- identity invariant: a rogue stage rewriting `id` is rejected by the
  pipeline itself

Not reproduced (stated): cache LRU/TTL, batch partition, metrics,
prompt assembly, split/fountain/import text engines, graph topo-sort,
current/room transport — these are applications *on* the Tile, now
writable as stages/functions without a new format each. Dedup here is
exact+Jaccard (original's embedding/structure stages not ported).

## Throughput (CPU, release, CARGO_BUILD_JOBS=2)

200,000 deterministic tiles through Validate → Score → Store
(Dedup excluded: O(seen) by design). `examples/bench.rs`.

| box | tiles/sec (runs) | checksum |
|---|---|---|
| ProArt (eileen, x86_64) | 203k–306k | `d5dc470b3823a7e3` |
| Thor (aarch64) | 414k–445k | `d5dc470b3823a7e3` |

Checksum identical across architectures. First attempt differed:
`powf` last-bit libm differences in score bits — checksum now quantizes
score to 1e-9 (semantics identical, bits aren't). Accepted 200,000 /
rejected 0 both boxes, every run.

## plato-torch note

PyPI plato-torch at survey time: 0.5.1 (rooms feed experience, export
tiles). The JSON payload schema here is the shared contract; sentiment
and telemetry fields are in the Tile from the start so a room export
needs no bridge format.
