//! Parity with the originals. Expected values are the originals' formulas
//! and test cases (plato-e2e-pipeline-v2, plato-tile-scorer/-validate/
//! -dedup/-store/-encoder), reproduced on the one Tile type.
use plato_tile_core::*;

const NOW: u64 = 1_700_000_000;
fn tile(id: &str, q: &str, a: &str, d: &str, conf: f64) -> Tile {
    Tile::new(id, q, a, d, conf).created_at(NOW)
}
fn ctx(q: &str) -> Ctx {
    Ctx {
        query: q.into(),
        now: NOW,
    }
}
fn full_pipe() -> Pipeline {
    Pipeline::new()
        .stage(Validate::default())
        .stage(Score::e2e())
        .stage(Dedup::default())
        .stage(Store::new())
}

#[test]
fn e2e_accept_valid_and_exact_score() {
    // e2e test_full_pipeline_accept_valid_tile + scorer formula, exact:
    // keyword: original match is punctuation-sensitive ("theory?" !=
    // "theory"), so 1 hit / max(2,9) = 1/9; belief .9 domain .8
    // temporal 1 freq 0 controversy 0
    let mut p = full_pipe();
    let out = p
        .run(
            tile(
                "t1",
                "What is constraint theory?",
                "Geometric snapping for deterministic computation.",
                "constraint_theory",
                0.9,
            ),
            &ctx("constraint theory"),
        )
        .unwrap();
    let expected = (1.0 / 9.0) * 0.30 + 0.9 * 0.25 + 0.8 * 0.20 + 1.0 * 0.15;
    assert!(
        (out.score - expected).abs() < 1e-12,
        "{} vs {}",
        out.score,
        expected
    );
    assert_eq!(out.version, 1);
}

#[test]
fn e2e_reject_low_confidence_and_short_content() {
    let mut p = full_pipe();
    let r = p.run(
        tile(
            "t2",
            "Short question here",
            "Short answer here ok",
            "test",
            0.1,
        ),
        &ctx("x"),
    );
    assert_eq!(r.unwrap_err().reason, "confidence");
    let mut p = full_pipe();
    let r = p.run(tile("t3", "Q?", "A.", "test", 0.9), &ctx("x"));
    assert_eq!(r.unwrap_err().reason, "content_length");
}

#[test]
fn keyword_gating() {
    // e2e test_scorer_keyword_gating
    let s = Score::e2e();
    let t = tile(
        "kg",
        "What is quantum computing?",
        "Qubits and superposition.",
        "physics",
        0.9,
    );
    assert!(s.score(&t, &ctx("quantum computing")) > 0.1);
    assert!(s.score(&t, &ctx("fishing salmon trolling")) < 0.01);
}

#[test]
fn controversy_and_temporal_signals() {
    let mut t = tile(
        "c1",
        "What is LoRA?",
        "Low-rank adaptation for fine-tuning.",
        "training",
        0.9,
    );
    t.challenge_count = 4;
    assert!((controversy_signal(&t) - 0.2).abs() < 1e-12); // 4*0.05
    t.challenge_count = 100;
    assert_eq!(controversy_signal(&t), 0.3); // capped
    t.refreshed_at = NOW - 7 * 24 * 3600;
    assert!((temporal_signal(&t, NOW) - 0.5).abs() < 1e-12); // 7-day half-life
    t.use_count = 25;
    assert_eq!(frequency_signal(&t), 1.0);
}

#[test]
fn eight_signal_weights() {
    // plato-tile-scorer ScoringWeights::default sum to 1.0; a tile with
    // every derived signal at 1.0 and full keyword match scores ~1.0
    // minus the controversy mapping (challenged: min(ch*.05,.3)/.3 = 1).
    let mut t = tile(
        "s",
        "alpha beta",
        "alpha beta gamma delta epsilon zeta",
        "d",
        1.0,
    );
    t.ghost_score = 1.0;
    t.use_count = 100_000; // ln(n+1)/10 > 1, capped
    t.success_rate = 1.0;
    t.challenge_count = 6;
    let score = Score::eight_signal().score(&t, &ctx("alpha beta"));
    // keyword = 2/6 distinct tile words, frequency = 1 (use>=10)
    let expected = 0.10 + 0.10 + 0.20 + 0.8 * 0.15 + 0.10 + (2.0 / 6.0) * 0.25 + 0.05 + 0.05;
    assert!((score - expected).abs() < 1e-9, "{score} vs {expected}");
}

#[test]
fn dedup_exact_and_jaccard() {
    let a = tile(
        "da",
        "What is flux?",
        "Bytecode runtime for agents.",
        "flux",
        0.9,
    );
    let b = tile(
        "db",
        "What is flux?",
        "Bytecode runtime for agents.",
        "flux",
        0.9,
    );
    let c = tile(
        "dc",
        "What is flux runtime?",
        "Bytecode VM for deterministic execution.",
        "flux",
        0.9,
    );
    assert!(is_duplicate(&a, &b));
    assert!(!is_duplicate(&a, &c));
    assert_eq!(jaccard("a b c", "a b c"), 1.0);
    let mut p = full_pipe();
    assert!(p.run(a, &ctx("flux")).is_ok());
    assert_eq!(p.run(b, &ctx("flux")).unwrap_err().stage, "dedup");
}

#[test]
fn store_versioning_and_diff() {
    let mut store = Store::new();
    let v1 = store.insert(
        tile(
            "v1",
            "What is PLATO?",
            "Training pipeline for agents.",
            "plato",
            0.9,
        ),
        NOW,
    );
    let v2 = store.insert(
        tile(
            "v1",
            "What is PLATO?",
            "Training pipeline with tiles, rooms, and ensigns.",
            "plato",
            0.95,
        ),
        NOW,
    );
    assert_eq!((v1.version, v2.version), (1, 2));
    assert_eq!(store.version_count("v1"), 2);
    assert_eq!(
        store.get_version("v1", 1).unwrap().tile.answer,
        "Training pipeline for agents."
    );
    assert_eq!(store.get_latest("v1").unwrap().parent_version, Some(1));
    let a = tile("va", "Q?", "A1 answer here", "d", 0.9);
    let b = tile("vb", "Q?", "A2 answer here", "d", 0.9);
    let c = tile("vc", "Q?", "A2 answer here", "d2", 0.9);
    assert_eq!(diff(&a, &b), vec!["answer_changed"]);
    assert!(diff(&b, &c).contains(&"domain_changed"));
}

#[test]
fn search_ranks_and_filters() {
    let tiles = vec![
        tile("s1", "What is flux?", "Bytecode runtime.", "flux", 0.8),
        tile("s2", "What is fishing?", "Catching fish.", "fishing", 0.9),
        tile(
            "s3",
            "What is flux runtime?",
            "Deterministic bytecode VM.",
            "flux",
            0.9,
        ),
    ];
    let r = search(&tiles, &ctx("flux runtime"));
    // punctuation-sensitive original: s1 has "flux?"/"runtime.", no exact
    // hit, gated; fishing gated; only s3 survives
    assert_eq!(r.len(), 1);
    assert_eq!(r[0].1.id, "s3");
}

#[test]
fn cascade_dependents() {
    let mut t2 = tile("dep2", "What is a room?", "Tile collection.", "plato", 0.9);
    t2.dependencies = vec!["dep1".into()];
    let all = vec![
        tile(
            "dep1",
            "What is a tile?",
            "Atomic knowledge unit.",
            "plato",
            0.9,
        ),
        t2,
    ];
    let deps = dependents_of("dep1", &all);
    assert_eq!(deps.len(), 1);
    assert_eq!(deps[0].id, "dep2");
}

#[test]
fn binary384_roundtrip_encoder_layout() {
    let mut t =
        tile("enc1", "What is flux?", "Bytecode runtime.", "flux", 0.75).with_tags(&["vm", "isa"]);
    t.ghost_score = 0.25;
    t.use_count = 42;
    let b = t.to_binary384();
    assert_eq!(b.len(), 384);
    assert_eq!(&b[372..376], &0.75f32.to_le_bytes());
    assert_eq!(&b[380..384], &42u32.to_le_bytes());
    let back = Tile::from_binary384(&b).unwrap();
    assert_eq!(back.id, "enc1");
    assert_eq!(back.tags, vec!["vm", "isa"]);
    assert_eq!(back.use_count, 42);
    assert!((back.confidence - 0.75).abs() < 1e-6);
}

#[test]
fn json_payload_roundtrip_with_sentiment_telemetry() {
    let mut t = tile("j1", "What is \"flux\"?", "Bytecode\nruntime.", "flux", 0.9)
        .with_tags(&["vm"])
        .with_sentiment(0.6);
    t.use_count = 7;
    t.success_rate = 0.5;
    t.provenance.source_room = "reinforce-room".into();
    let json = t.to_json();
    let back = Tile::from_json(&json).unwrap();
    assert_eq!(back.question, t.question);
    assert_eq!(back.answer, t.answer);
    assert_eq!(back.polarity, Polarity::Positive);
    assert_eq!(back.provenance.source_room, "reinforce-room");
    assert_eq!(back.use_count, 7);
    // room-export shape: extra fields tolerated, order free
    let room = r#"{"room":"poker","id":"r1","question":"What beats what?","answer":"Flush beats straight.","domain":"poker","confidence":0.8,"sentiment":-0.2}"#;
    let rt = Tile::from_json(room).unwrap();
    assert_eq!(rt.id, "r1");
    assert_eq!(rt.sentiment, -0.2);
}

#[test]
fn identity_invariant_enforced_by_pipeline() {
    struct Rogue;
    impl Stage for Rogue {
        fn name(&self) -> &'static str {
            "rogue"
        }
        fn apply(&mut self, mut t: Tile, _c: &Ctx) -> Result<Tile, Reject> {
            t.id = "stolen".into();
            Ok(t)
        }
    }
    let mut p = Pipeline::new().stage(Rogue);
    let r = p.run(
        tile(
            "mine",
            "What is a tile?",
            "Atomic knowledge unit.",
            "plato",
            0.9,
        ),
        &ctx("tile"),
    );
    assert!(r.unwrap_err().reason.contains("identity invariant"));
}

#[test]
fn deadband_priority() {
    assert_eq!(
        priority(&tile("a", "q q q q q", "a a a a a", "d", 0.95)),
        Priority::P0
    );
    assert_eq!(deadband_boost(Priority::P0), 10.0);
    assert_eq!(deadband_boost(Priority::P1), 1.0);
    assert_eq!(deadband_boost(Priority::P2), 0.0);
}
