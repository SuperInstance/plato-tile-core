//! plato-tile-core — one `Tile`, stage traits, a conserved lifecycle.
//!
//! Reinvention #5 from SuperInstance/synergy-brainstorming COMBINATIONS.md.
//! The 25 plato-tile-* crates each asked one stage question (score? store?
//! search? dedup? version?) and each invented its own tile format to answer
//! it — `TileInput`, `ScoringInput`, `SearchableTile`, `RawTile`,
//! `EncodedTile`, the e2e `Tile` — with bridges in the negative space.
//!
//! The unasked question: *what is a tile, such that the stages are views of
//! one lifecycle rather than 25 formats?*
//!
//! Equation: a tile lifecycle is a conserved pipeline. Every stage is a
//! transform `Tile -> Result<Tile, Reject>` with a declared [`Invariant`]:
//! identity (`id` + `provenance`) is conserved by every stage; only
//! [`Store`] may advance `version`; only [`Score`] may write `score`, and
//! the score budget is bounded. Stages compose; formats don't multiply.
//!
//! The originals stay published and untouched. Their behaviors live here as
//! stage implementations with parity tests (see `tests/parity.rs`):
//! validation gates and scoring weights from plato-e2e-pipeline-v2 /
//! plato-tile-validate / plato-tile-scorer, dedup from plato-tile-dedup,
//! versioning store from plato-tile-store, 384-byte binary codec from
//! plato-tile-encoder, search/rank and deadband priority from
//! plato-tile-search / plato-tile-ranker / plato-tile-priority.
//!
//! Python compatibility: plato-torch rooms feed experience and export
//! tiles; [`Tile::to_json`] emits the shared payload schema (id, question,
//! answer, domain, confidence, polarity, sentiment, tags, timestamps,
//! telemetry, provenance, dependencies, version, score) so a room-exported
//! tile and a Rust pipeline tile are the same object on the wire.
//!
//! Zero dependencies.
//!
//! ```
//! use plato_tile_core::*;
//! let mut pipe = Pipeline::new()
//!     .stage(Validate::default())
//!     .stage(Score::e2e())
//!     .stage(Dedup::default())
//!     .stage(Store::new());
//! let ctx = Ctx { query: "constraint theory".into(), now: 1_700_000_000 };
//! let tile = Tile::new("t1", "What is constraint theory?",
//!     "Geometric snapping for deterministic computation.", "constraint_theory", 0.9)
//!     .created_at(ctx.now);
//! let out = pipe.run(tile, &ctx).unwrap();
//! assert!(out.score > 0.0 && out.version == 1);
//! ```

#![doc = include_str!("../README.md")]
#![forbid(unsafe_code)]
use std::collections::{HashMap, HashSet};

/// Polarity of a tile's claim (e2e `Polarity`; sentiment sign).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Polarity {
    Positive,
    Negative,
    #[default]
    Neutral,
}
impl Polarity {
    pub fn as_str(&self) -> &'static str {
        match self {
            Polarity::Positive => "positive",
            Polarity::Negative => "negative",
            Polarity::Neutral => "neutral",
        }
    }
    /// Infallible by design: unknown strings read as `Neutral`, matching
    /// the original pipeline. Hence not `std::str::FromStr`.
    #[allow(clippy::should_implement_trait)]
    pub fn from_str(s: &str) -> Polarity {
        match s {
            "positive" => Polarity::Positive,
            "negative" => Polarity::Negative,
            _ => Polarity::Neutral,
        }
    }
}

/// Where a tile came from. Part of identity: no stage rewrites it.
#[derive(Debug, Clone, PartialEq)]
pub struct Provenance {
    pub created_by: String,
    pub validation_method: String,
    pub source_room: String,
}
impl Default for Provenance {
    fn default() -> Self {
        Provenance {
            created_by: "unknown".into(),
            validation_method: "none".into(),
            source_room: String::new(),
        }
    }
}

/// The one Tile. Union of the originals' shapes: e2e core fields,
/// scorer/encoder telemetry (`ghost_score`), polarity + `sentiment`,
/// and the two pipeline annotations (`version`, `score`) that stages —
/// and only their owning stages — may write.
#[derive(Debug, Clone, PartialEq)]
pub struct Tile {
    pub id: String,
    pub question: String,
    pub answer: String,
    pub domain: String,
    pub confidence: f64,
    pub polarity: Polarity,
    /// -1.0..=1.0, sign agrees with `polarity` when set via `with_sentiment`.
    pub sentiment: f64,
    pub tags: Vec<String>,
    pub created_at: u64,
    pub refreshed_at: u64,
    // telemetry
    pub use_count: u64,
    pub success_rate: f64,
    pub challenge_count: u64,
    pub ghost_score: f64,
    pub provenance: Provenance,
    pub dependencies: Vec<String>,
    // pipeline annotations (stage-owned)
    pub version: u32,
    pub score: f64,
}

impl Tile {
    pub fn new(id: &str, question: &str, answer: &str, domain: &str, confidence: f64) -> Tile {
        Tile {
            id: id.into(),
            question: question.into(),
            answer: answer.into(),
            domain: domain.into(),
            confidence,
            polarity: Polarity::Neutral,
            sentiment: 0.0,
            tags: Vec::new(),
            created_at: 0,
            refreshed_at: 0,
            use_count: 0,
            success_rate: 0.0,
            challenge_count: 0,
            ghost_score: 0.0,
            provenance: Provenance::default(),
            dependencies: Vec::new(),
            version: 0,
            score: 0.0,
        }
    }
    pub fn created_at(mut self, t: u64) -> Tile {
        self.created_at = t;
        if self.refreshed_at == 0 {
            self.refreshed_at = t;
        }
        self
    }
    pub fn with_tags(mut self, tags: &[&str]) -> Tile {
        self.tags = tags.iter().map(|s| s.to_string()).collect();
        self
    }
    pub fn with_sentiment(mut self, sentiment: f64) -> Tile {
        self.sentiment = sentiment.clamp(-1.0, 1.0);
        self.polarity = if sentiment > 0.0 {
            Polarity::Positive
        } else if sentiment < 0.0 {
            Polarity::Negative
        } else {
            Polarity::Neutral
        };
        self
    }
    /// Identity fingerprint: what every stage must conserve.
    pub fn identity(&self) -> (&str, &Provenance) {
        (&self.id, &self.provenance)
    }
    pub fn all_text(&self) -> String {
        let mut s = self.question.clone();
        s.push(' ');
        s.push_str(&self.answer);
        for t in &self.tags {
            s.push(' ');
            s.push_str(t);
        }
        s
    }
}

/// Context a stage may read: the query being served and the clock.
/// Explicit, so pipelines are deterministic and replayable.
#[derive(Debug, Clone)]
pub struct Ctx {
    pub query: String,
    pub now: u64,
}

/// What a stage promises to conserve. The lifecycle equation, declared.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Invariant {
    /// Tile passes unchanged or is rejected (validate, dedup).
    Identity,
    /// Only `score` is written, within the stage's declared budget.
    ScoreBudget,
    /// Only `version` advances, monotonically per id (store).
    VersionMonotone,
    /// Caller-defined; identity still conserved by pipeline check.
    Custom,
}

/// A stage rejection: which stage, why. Rejection is data, not panic.
#[derive(Debug, Clone, PartialEq)]
pub struct Reject {
    pub stage: &'static str,
    pub reason: String,
}

/// One pipeline stage: a transform on the one Tile type.
pub trait Stage {
    fn name(&self) -> &'static str;
    fn invariant(&self) -> Invariant {
        Invariant::Custom
    }
    fn apply(&mut self, tile: Tile, ctx: &Ctx) -> Result<Tile, Reject>;
}

/// A composed pipeline. Verifies the conserved identity after every stage:
/// a stage that rewrites `id` or `provenance` is rejected by the pipeline
/// itself, whoever wrote the stage.
pub struct Pipeline {
    stages: Vec<Box<dyn Stage>>,
}

impl Pipeline {
    pub fn new() -> Pipeline {
        Pipeline { stages: Vec::new() }
    }
    pub fn stage<S: Stage + 'static>(mut self, s: S) -> Pipeline {
        self.stages.push(Box::new(s));
        self
    }
    pub fn stage_names(&self) -> Vec<&'static str> {
        self.stages.iter().map(|s| s.name()).collect()
    }
    pub fn run(&mut self, tile: Tile, ctx: &Ctx) -> Result<Tile, Reject> {
        let id = tile.id.clone();
        let prov = tile.provenance.clone();
        let mut cur = tile;
        for s in self.stages.iter_mut() {
            cur = s.apply(cur, ctx)?;
            if cur.id != id || cur.provenance != prov {
                return Err(Reject {
                    stage: s.name(),
                    reason: "identity invariant violated: stage rewrote id/provenance".into(),
                });
            }
        }
        Ok(cur)
    }
    /// Run a batch; accepted tiles and rejections, both in input order.
    pub fn run_batch(&mut self, tiles: Vec<Tile>, ctx: &Ctx) -> (Vec<Tile>, Vec<(String, Reject)>) {
        let mut ok = Vec::new();
        let mut bad = Vec::new();
        for t in tiles {
            let id = t.id.clone();
            match self.run(t, ctx) {
                Ok(t) => ok.push(t),
                Err(r) => bad.push((id, r)),
            }
        }
        (ok, bad)
    }
}
impl Default for Pipeline {
    fn default() -> Self {
        Self::new()
    }
}

// ── Validate (plato-tile-validate defaults + e2e gates) ─────────────────

#[derive(Debug, Clone)]
pub struct Validate {
    pub min_confidence: f64,
    pub min_content_len: usize,
    pub max_content_len: usize,
    pub freshness_window_secs: u64,
}
impl Default for Validate {
    fn default() -> Self {
        // plato-tile-validate ValidationConfig::default, except freshness:
        // e2e gate is 30 days; validate crate config is 7. Default follows
        // the e2e pipeline (the composition the originals proved together).
        Validate {
            min_confidence: 0.3,
            min_content_len: 10,
            max_content_len: 100_000,
            freshness_window_secs: 30 * 24 * 3600,
        }
    }
}
impl Validate {
    pub fn failures(&self, tile: &Tile, now: u64) -> Vec<&'static str> {
        let mut f = Vec::new();
        if tile.confidence < self.min_confidence {
            f.push("confidence");
        }
        if tile.question.len() < self.min_content_len
            || tile.answer.len() < self.min_content_len
            || tile.question.len() + tile.answer.len() > self.max_content_len
        {
            f.push("content_length");
        }
        if tile.domain.is_empty() {
            f.push("domain_format");
        }
        if now.saturating_sub(tile.created_at) >= self.freshness_window_secs {
            f.push("freshness");
        }
        f
    }
}
impl Stage for Validate {
    fn name(&self) -> &'static str {
        "validate"
    }
    fn invariant(&self) -> Invariant {
        Invariant::Identity
    }
    fn apply(&mut self, tile: Tile, ctx: &Ctx) -> Result<Tile, Reject> {
        let f = self.failures(&tile, ctx.now);
        if f.is_empty() {
            Ok(tile)
        } else {
            Err(Reject {
                stage: "validate",
                reason: f.join(","),
            })
        }
    }
}

// ── Score (plato-e2e-pipeline-v2 weights; plato-tile-scorer 8-signal) ───

pub fn keyword_match(tile: &Tile, query: &str) -> f64 {
    let q: HashSet<&str> = query.split_whitespace().collect();
    let t: HashSet<&str> = tile
        .question
        .split_whitespace()
        .chain(tile.answer.split_whitespace())
        .collect();
    if q.is_empty() || t.is_empty() {
        return 0.0;
    }
    q.intersection(&t).count() as f64 / q.len().max(t.len()) as f64
}
pub fn temporal_signal(tile: &Tile, now: u64) -> f64 {
    let age_hours = now.saturating_sub(tile.refreshed_at) as f64 / 3600.0;
    0.5_f64.powf(age_hours / 168.0) // 7-day half-life
}
pub fn frequency_signal(tile: &Tile) -> f64 {
    (tile.use_count as f64).min(10.0) / 10.0
}
pub fn controversy_signal(tile: &Tile) -> f64 {
    if tile.challenge_count == 0 {
        0.0
    } else {
        (tile.challenge_count as f64 * 0.05).min(0.3)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ScoreMode {
    /// e2e weights: kw .30 belief .25 domain .20 temporal .15 freq .10
    /// controversy .10 (sums to 1.10 — preserved exactly, it is the
    /// originals' proven composition, not a typo to silently fix).
    E2e,
    /// plato-tile-scorer 8-signal weights (sum 1.0), signals derived from
    /// tile telemetry: ghost, usage_quality = success_rate·min(ln(n+1)/10,1),
    /// controversy floor 0.3·confidence when unchallenged.
    EightSignal,
}

#[derive(Debug, Clone)]
pub struct Score {
    pub mode: ScoreMode,
    pub keyword_gate: f64,
    pub domain_relevance: f64,
}
impl Score {
    pub fn e2e() -> Score {
        Score {
            mode: ScoreMode::E2e,
            keyword_gate: 0.01,
            domain_relevance: 0.8,
        }
    }
    pub fn eight_signal() -> Score {
        Score {
            mode: ScoreMode::EightSignal,
            keyword_gate: 0.01,
            domain_relevance: 0.8,
        }
    }
    pub fn score(&self, tile: &Tile, ctx: &Ctx) -> f64 {
        let keyword = keyword_match(tile, &ctx.query);
        if keyword < self.keyword_gate {
            return 0.0;
        }
        match self.mode {
            ScoreMode::E2e => {
                keyword * 0.30
                    + tile.confidence * 0.25
                    + self.domain_relevance * 0.20
                    + temporal_signal(tile, ctx.now) * 0.15
                    + frequency_signal(tile) * 0.10
                    + controversy_signal(tile) * 0.10
            }
            ScoreMode::EightSignal => {
                let controversy = if tile.challenge_count > 0 {
                    controversy_signal(tile) / 0.3
                } else {
                    0.3 * tile.confidence
                };
                let usage_factor = ((tile.use_count as f64 + 1.0).ln() / 10.0).min(1.0);
                let usage_quality = tile.success_rate * usage_factor;
                temporal_signal(tile, ctx.now) * 0.10
                    + tile.ghost_score * 0.10
                    + tile.confidence * 0.20
                    + self.domain_relevance * 0.15
                    + frequency_signal(tile) * 0.10
                    + keyword * 0.25
                    + controversy * 0.05
                    + usage_quality * 0.05
            }
        }
    }
}
impl Stage for Score {
    fn name(&self) -> &'static str {
        "score"
    }
    fn invariant(&self) -> Invariant {
        Invariant::ScoreBudget
    }
    fn apply(&mut self, mut tile: Tile, ctx: &Ctx) -> Result<Tile, Reject> {
        tile.score = self.score(&tile, ctx);
        Ok(tile)
    }
}

// ── Dedup (plato-tile-dedup / e2e: exact, then keyword Jaccard) ─────────

pub fn jaccard(a: &str, b: &str) -> f64 {
    let sa: HashSet<&str> = a.split_whitespace().collect();
    let sb: HashSet<&str> = b.split_whitespace().collect();
    if sa.is_empty() && sb.is_empty() {
        return 1.0;
    }
    if sa.is_empty() || sb.is_empty() {
        return 0.0;
    }
    sa.intersection(&sb).count() as f64 / sa.union(&sb).count() as f64
}
pub fn is_duplicate(a: &Tile, b: &Tile) -> bool {
    if a.question == b.question && a.answer == b.answer {
        return true;
    }
    jaccard(&a.question, &b.question) > 0.9
}

#[derive(Debug, Default)]
pub struct Dedup {
    seen: Vec<(String, String)>, // (question, answer)
}
impl Stage for Dedup {
    fn name(&self) -> &'static str {
        "dedup"
    }
    fn invariant(&self) -> Invariant {
        Invariant::Identity
    }
    fn apply(&mut self, tile: Tile, _ctx: &Ctx) -> Result<Tile, Reject> {
        for (q, a) in &self.seen {
            if *q == tile.question && *a == tile.answer {
                return Err(Reject {
                    stage: "dedup",
                    reason: "exact_duplicate".into(),
                });
            }
            if jaccard(q, &tile.question) > 0.9 {
                return Err(Reject {
                    stage: "dedup",
                    reason: "keyword_jaccard_above_0.9".into(),
                });
            }
        }
        self.seen.push((tile.question.clone(), tile.answer.clone()));
        Ok(tile)
    }
}

// ── Store (plato-tile-store: immutable versions, monotone per id) ───────

#[derive(Debug, Clone)]
pub struct StoredTile {
    pub tile: Tile,
    pub version: u32,
    pub parent_version: Option<u32>,
    pub stored_at: u64,
}

/// Stateful stage: keeps every version, stamps the passing tile with its
/// new version. Rollback = read an older version; nothing is mutated.
#[derive(Debug, Default)]
pub struct Store {
    tiles: HashMap<String, Vec<StoredTile>>,
}
impl Store {
    pub fn new() -> Store {
        Store::default()
    }
    pub fn insert(&mut self, mut tile: Tile, now: u64) -> Tile {
        let version = self
            .tiles
            .get(&tile.id)
            .and_then(|v| v.last())
            .map(|s| s.version + 1)
            .unwrap_or(1);
        tile.version = version;
        let stored = StoredTile {
            tile: tile.clone(),
            version,
            parent_version: if version > 1 { Some(version - 1) } else { None },
            stored_at: now,
        };
        self.tiles.entry(tile.id.clone()).or_default().push(stored);
        tile
    }
    pub fn get_latest(&self, id: &str) -> Option<&StoredTile> {
        self.tiles.get(id).and_then(|v| v.last())
    }
    pub fn get_version(&self, id: &str, version: u32) -> Option<&StoredTile> {
        self.tiles
            .get(id)
            .and_then(|v| v.iter().find(|s| s.version == version))
    }
    pub fn version_count(&self, id: &str) -> usize {
        self.tiles.get(id).map(|v| v.len()).unwrap_or(0)
    }
    pub fn all_latest(&self) -> Vec<&StoredTile> {
        let mut v: Vec<&StoredTile> = self.tiles.values().filter_map(|x| x.last()).collect();
        v.sort_by(|a, b| a.tile.id.cmp(&b.tile.id));
        v
    }
}
impl Stage for Store {
    fn name(&self) -> &'static str {
        "store"
    }
    fn invariant(&self) -> Invariant {
        Invariant::VersionMonotone
    }
    fn apply(&mut self, tile: Tile, ctx: &Ctx) -> Result<Tile, Reject> {
        Ok(self.insert(tile, ctx.now))
    }
}

// ── Version diff + cascade (plato-tile-version / -cascade) ──────────────

pub fn diff(a: &Tile, b: &Tile) -> Vec<&'static str> {
    let mut c = Vec::new();
    if a.question != b.question {
        c.push("question_changed");
    }
    if a.answer != b.answer {
        c.push("answer_changed");
    }
    if a.domain != b.domain {
        c.push("domain_changed");
    }
    if (a.confidence - b.confidence).abs() > 0.01 {
        c.push("confidence_changed");
    }
    c
}
pub fn dependents_of<'a>(tile_id: &str, all: &'a [Tile]) -> Vec<&'a Tile> {
    all.iter()
        .filter(|t| t.dependencies.iter().any(|d| d == tile_id))
        .collect()
}

// ── Search / rank / deadband priority ────────────────────────────────────

/// Score every tile for the query, keep score > 0, best first
/// (ties broken by id, so ranking is deterministic).
pub fn search<'a>(tiles: &'a [Tile], ctx: &Ctx) -> Vec<(f64, &'a Tile)> {
    let scorer = Score::e2e();
    let mut v: Vec<(f64, &Tile)> = tiles
        .iter()
        .map(|t| (scorer.score(t, ctx), t))
        .filter(|(s, _)| *s > 0.0)
        .collect();
    v.sort_by(|a, b| {
        b.0.partial_cmp(&a.0)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.1.id.cmp(&b.1.id))
    });
    v
}

/// Deadband priority (plato-tile-priority / -ranker): P0 rocks, P1
/// channels, P2 optimize. Boost mirrors scorer `score_with_deadband`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Priority {
    P0,
    P1,
    P2,
}
pub fn priority(tile: &Tile) -> Priority {
    if tile.confidence >= 0.9 {
        Priority::P0
    } else if tile.confidence >= 0.6 {
        Priority::P1
    } else {
        Priority::P2
    }
}
pub fn deadband_boost(p: Priority) -> f64 {
    match p {
        Priority::P0 => 10.0,
        Priority::P1 => 1.0,
        Priority::P2 => 0.0,
    }
}

// ── Codec (plato-tile-encoder: JSON payload + 384-byte binary + base64) ─

fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o
}

impl Tile {
    /// Shared wire payload — the schema a plato-torch room export and this
    /// pipeline agree on. Field names are the contract.
    pub fn to_json(&self) -> String {
        let tags: Vec<String> = self
            .tags
            .iter()
            .map(|t| format!("\"{}\"", esc(t)))
            .collect();
        let deps: Vec<String> = self
            .dependencies
            .iter()
            .map(|t| format!("\"{}\"", esc(t)))
            .collect();
        format!(
            "{{\"id\":\"{}\",\"question\":\"{}\",\"answer\":\"{}\",\"domain\":\"{}\",\
\"confidence\":{},\"polarity\":\"{}\",\"sentiment\":{},\"tags\":[{}],\
\"created_at\":{},\"refreshed_at\":{},\"use_count\":{},\"success_rate\":{},\
\"challenge_count\":{},\"ghost_score\":{},\
\"provenance\":{{\"created_by\":\"{}\",\"validation_method\":\"{}\",\"source_room\":\"{}\"}},\
\"dependencies\":[{}],\"version\":{},\"score\":{}}}",
            esc(&self.id),
            esc(&self.question),
            esc(&self.answer),
            esc(&self.domain),
            self.confidence,
            self.polarity.as_str(),
            self.sentiment,
            tags.join(","),
            self.created_at,
            self.refreshed_at,
            self.use_count,
            self.success_rate,
            self.challenge_count,
            self.ghost_score,
            esc(&self.provenance.created_by),
            esc(&self.provenance.validation_method),
            esc(&self.provenance.source_room),
            deps.join(","),
            self.version,
            self.score,
        )
    }

    /// Parse the shared payload. Tolerant of field order and extra fields
    /// (a room may attach its own telemetry); strict about `id`.
    pub fn from_json(s: &str) -> Option<Tile> {
        let id = json_str(s, "id")?;
        let mut t = Tile::new(
            &id,
            &json_str(s, "question").unwrap_or_default(),
            &json_str(s, "answer").unwrap_or_default(),
            &json_str(s, "domain").unwrap_or_default(),
            json_num(s, "confidence").unwrap_or(0.0),
        );
        t.polarity = Polarity::from_str(&json_str(s, "polarity").unwrap_or_default());
        t.sentiment = json_num(s, "sentiment").unwrap_or(0.0);
        t.tags = json_str_array(s, "tags");
        t.created_at = json_num(s, "created_at").unwrap_or(0.0) as u64;
        t.refreshed_at = json_num(s, "refreshed_at").unwrap_or(0.0) as u64;
        t.use_count = json_num(s, "use_count").unwrap_or(0.0) as u64;
        t.success_rate = json_num(s, "success_rate").unwrap_or(0.0);
        t.challenge_count = json_num(s, "challenge_count").unwrap_or(0.0) as u64;
        t.ghost_score = json_num(s, "ghost_score").unwrap_or(0.0);
        if let Some(cb) = json_str(s, "created_by") {
            t.provenance.created_by = cb;
        }
        if let Some(vm) = json_str(s, "validation_method") {
            t.provenance.validation_method = vm;
        }
        if let Some(sr) = json_str(s, "source_room") {
            t.provenance.source_room = sr;
        }
        t.dependencies = json_str_array(s, "dependencies");
        t.version = json_num(s, "version").unwrap_or(0.0) as u32;
        t.score = json_num(s, "score").unwrap_or(0.0);
        Some(t)
    }

    /// plato-tile-encoder layout, byte for byte:
    /// id(64) question(128) answer(128) domain(32) tags(20)
    /// confidence f32 LE @372, ghost f32 LE @376, use_count u32 LE @380.
    pub fn to_binary384(&self) -> [u8; 384] {
        let mut b = [0u8; 384];
        let put = |b: &mut [u8], off: usize, cap: usize, s: &str| {
            let bytes = s.as_bytes();
            let n = bytes.len().min(cap);
            b[off..off + n].copy_from_slice(&bytes[..n]);
        };
        put(&mut b, 0, 64, &self.id);
        put(&mut b, 64, 128, &self.question);
        put(&mut b, 192, 128, &self.answer);
        put(&mut b, 320, 32, &self.domain);
        put(&mut b, 352, 20, &self.tags.join(","));
        b[372..376].copy_from_slice(&(self.confidence as f32).to_le_bytes());
        b[376..380].copy_from_slice(&(self.ghost_score as f32).to_le_bytes());
        b[380..384].copy_from_slice(&(self.use_count as u32).to_le_bytes());
        b
    }
    pub fn from_binary384(b: &[u8]) -> Option<Tile> {
        if b.len() != 384 {
            return None;
        }
        let get = |off: usize, cap: usize| -> String {
            let slice = &b[off..off + cap];
            let end = slice.iter().position(|&c| c == 0).unwrap_or(cap);
            String::from_utf8_lossy(&slice[..end]).into_owned()
        };
        let conf = f32::from_le_bytes(b[372..376].try_into().ok()?) as f64;
        let mut t = Tile::new(
            &get(0, 64),
            &get(64, 128),
            &get(192, 128),
            &get(320, 32),
            conf,
        );
        let tags = get(352, 20);
        if !tags.is_empty() {
            t.tags = tags.split(',').map(|s| s.to_string()).collect();
        }
        t.ghost_score = f32::from_le_bytes(b[376..380].try_into().ok()?) as f64;
        t.use_count = u32::from_le_bytes(b[380..384].try_into().ok()?) as u64;
        Some(t)
    }
}

fn json_str(s: &str, key: &str) -> Option<String> {
    let pat = format!("\"{}\"", key);
    let mut from = 0;
    loop {
        let i = s[from..].find(&pat)? + from + pat.len();
        let rest = s[i..].trim_start();
        if let Some(rest) = rest.strip_prefix(':') {
            let rest = rest.trim_start();
            if let Some(rest) = rest.strip_prefix('"') {
                let mut out = String::new();
                let mut chars = rest.chars();
                loop {
                    match chars.next()? {
                        '"' => return Some(out),
                        '\\' => match chars.next()? {
                            'n' => out.push('\n'),
                            'r' => out.push('\r'),
                            't' => out.push('\t'),
                            'u' => {
                                let hex: String = chars.by_ref().take(4).collect();
                                if let Some(c) =
                                    u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32)
                                {
                                    out.push(c);
                                }
                            }
                            c => out.push(c),
                        },
                        c => out.push(c),
                    }
                }
            }
            return None;
        }
        from = i;
    }
}
fn json_num(s: &str, key: &str) -> Option<f64> {
    let pat = format!("\"{}\"", key);
    let i = s.find(&pat)? + pat.len();
    let rest = s[i..].trim_start().strip_prefix(':')?.trim_start();
    let end = rest
        .find(|c: char| !(c.is_ascii_digit() || matches!(c, '-' | '+' | '.' | 'e' | 'E')))
        .unwrap_or(rest.len());
    rest[..end].parse().ok()
}
fn json_str_array(s: &str, key: &str) -> Vec<String> {
    let pat = format!("\"{}\"", key);
    let Some(i) = s.find(&pat) else {
        return Vec::new();
    };
    let Some(open) = s[i..].find('[') else {
        return Vec::new();
    };
    let start = i + open + 1;
    let Some(close) = s[start..].find(']') else {
        return Vec::new();
    };
    let inner = &s[start..start + close];
    let mut out = Vec::new();
    let mut chars = inner.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '"' {
            let mut cur = String::new();
            loop {
                match chars.next() {
                    Some('"') | None => break,
                    Some('\\') => {
                        if let Some(n) = chars.next() {
                            cur.push(match n {
                                'n' => '\n',
                                'r' => '\r',
                                't' => '\t',
                                other => other,
                            });
                        }
                    }
                    Some(ch) => cur.push(ch),
                }
            }
            out.push(cur);
        }
    }
    out
}

/// Deterministic checksum over a batch outcome (FNV-1a over id, version,
/// confidence bits, score quantized to 1e-9 — `powf` last bits differ
/// between libms, semantics don't). Same input, same checksum, any
/// machine — the proving ground's identity check.
pub fn checksum(tiles: &[Tile]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    let mut mix = |bytes: &[u8]| {
        for &b in bytes {
            h ^= b as u64;
            h = h.wrapping_mul(0x100000001b3);
        }
    };
    for t in tiles {
        mix(t.id.as_bytes());
        mix(&t.version.to_le_bytes());
        mix(&((t.score * 1e9).round() as i64).to_le_bytes());
        mix(&t.confidence.to_bits().to_le_bytes());
    }
    h
}

impl Tile {
    /// Lego stud: distance of `confidence` outside `[0, 1]` (0.0 = in range).
    pub fn max_constraint_error(&self) -> f64 {
        if self.confidence.is_nan() {
            return f64::INFINITY;
        }
        (-self.confidence).max(self.confidence - 1.0).max(0.0)
    }
}
