//! Proving ground: N deterministic tiles through Validate -> Score ->
//! Store (3 stages; Dedup is O(seen) by design and excluded from the
//! throughput number, stated plainly). Prints tiles/sec + checksum.
//! Same checksum on any machine = same pipeline semantics.
use plato_tile_core::*;
use std::time::Instant;

fn main() {
    let n: usize = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(200_000);
    let now = 1_700_000_000u64;
    let ctx = Ctx {
        query: "constraint theory flux tile".into(),
        now,
    };
    let domains = ["constraint_theory", "flux", "plato", "deadband"];
    let tiles: Vec<Tile> = (0..n)
        .map(|i| {
            let mut t = Tile::new(
                &format!("tile-{i}"),
                &format!("What is constraint theory topic {i}?"),
                &format!("Flux tile answer number {i} with deterministic content."),
                domains[i % 4],
                0.5 + (i % 50) as f64 / 100.0,
            )
            .created_at(now - (i as u64 % 86_400));
            t.use_count = (i % 20) as u64;
            t.challenge_count = (i % 7) as u64;
            t
        })
        .collect();
    let mut pipe = Pipeline::new()
        .stage(Validate::default())
        .stage(Score::e2e())
        .stage(Store::new());
    let start = Instant::now();
    let (accepted, rejected) = pipe.run_batch(tiles, &ctx);
    let secs = start.elapsed().as_secs_f64();
    println!(
        "tiles={} accepted={} rejected={} secs={:.3} tiles_per_sec={:.0} checksum={:016x}",
        n,
        accepted.len(),
        rejected.len(),
        secs,
        n as f64 / secs,
        checksum(&accepted)
    );
}
