//! The A-03 command palette: keyboard-driven commands over a
//! registered action list. A query ranks deterministically - prefix
//! matches beat word-prefix matches beat subsequence matches,
//! shorter names win ties, and equal scores keep registration
//! order (the sort is stable). No wall clock, no RNG: the same
//! query over the same registrations ranks identically.

/// One registered command: a display name and the action id it
/// activates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Command {
    /// Display name (the match target).
    pub name: String,
    /// The action id surfaced on activation.
    pub action: u32,
}

impl Command {
    /// A convenience constructor.
    #[must_use]
    pub fn new(name: impl Into<String>, action: u32) -> Self {
        Command {
            name: name.into(),
            action,
        }
    }
}

/// The palette state: registrations, the live query, and the
/// deterministic ranking.
#[derive(Debug, Clone, Default)]
pub struct Palette {
    commands: Vec<Command>,
    query: String,
    ranked: Vec<usize>,
}

/// The deterministic match score of `query` against `name`. Higher
/// is better; `None` means no match.
fn score(query: &str, name: &str) -> Option<u32> {
    let q = query.to_lowercase();
    let n = name.to_lowercase();
    if q.is_empty() {
        // The empty query ranks everything, registration order.
        return Some(0);
    }
    if n.starts_with(&q) {
        // Prefix: shorter names rank higher.
        return Some(300 + u32::try_from(64usize.saturating_sub(n.len())).unwrap_or(0));
    }
    // Word-prefix: any word of the name starts with the query.
    if n.split_whitespace().any(|w| w.starts_with(&q)) {
        return Some(200 + u32::try_from(64usize.saturating_sub(n.len())).unwrap_or(0));
    }
    // Subsequence: every query char appears in order.
    let mut matched = 0usize;
    let mut cursor = n.chars();
    for qc in q.chars() {
        let mut hit = false;
        for nc in cursor.by_ref() {
            if nc == qc {
                hit = true;
                break;
            }
        }
        if !hit {
            return None;
        }
        matched += 1;
    }
    Some(100 + u32::try_from(matched).unwrap_or(0))
}

impl Palette {
    /// An empty palette.
    #[must_use]
    pub const fn new() -> Self {
        Palette {
            commands: Vec::new(),
            query: String::new(),
            ranked: Vec::new(),
        }
    }

    /// Register a command and re-rank (the query persists).
    pub fn register(&mut self, command: Command) {
        self.commands.push(command);
        self.rerank();
    }

    /// The registered command count.
    #[must_use]
    pub fn len(&self) -> usize {
        self.commands.len()
    }

    /// True when nothing is registered.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.commands.is_empty()
    }

    /// Set the query and re-rank. Deterministic: the same query over
    /// the same registrations produces the same order.
    pub fn set_query(&mut self, query: &str) {
        self.query = query.to_string();
        self.rerank();
    }

    /// The live query.
    #[must_use]
    pub fn query(&self) -> &str {
        &self.query
    }

    /// The ranked indices (into registration order), best first.
    #[must_use]
    pub fn ranked(&self) -> &[usize] {
        &self.ranked
    }

    /// The name of the ranked entry at `rank` (0 = best).
    #[must_use]
    pub fn name_at(&self, rank: usize) -> Option<&str> {
        self.ranked
            .get(rank)
            .and_then(|i| self.commands.get(*i))
            .map(|c| c.name.as_str())
    }

    /// Activate the ranked entry at `rank`, returning its action id
    /// (None when the rank is out of range).
    pub fn activate(&mut self, rank: usize) -> Option<u32> {
        let idx = *self.ranked.get(rank)?;
        self.commands.get(idx).map(|c| c.action)
    }

    fn rerank(&mut self) {
        let mut scored: Vec<(u32, usize)> = self
            .commands
            .iter()
            .enumerate()
            .filter_map(|(i, c)| score(&self.query, &c.name).map(|s| (s, i)))
            .collect();
        // Stable sort: equal scores keep registration order.
        scored.sort_by_key(|(s, _)| std::cmp::Reverse(*s));
        self.ranked = scored.into_iter().map(|(_, i)| i).collect();
    }
}
