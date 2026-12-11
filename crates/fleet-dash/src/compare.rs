//! B-02: strategy comparison - aligned equity overlays and the
//! Pearson correlation matrix of daily returns feeding the diverging
//! heatmap. All pure functions of the strategy set.

/// One named equity curve (mark-to-market per session).
#[derive(Debug, Clone)]
pub struct StrategySample {
    /// The strategy name.
    pub name: String,
    /// Equity values per session.
    pub equity: Vec<f64>,
}

impl StrategySample {
    /// A sample from `name` and `equity`.
    #[must_use]
    pub fn new(name: &str, equity: Vec<f64>) -> Self {
        Self {
            name: name.to_string(),
            equity,
        }
    }

    /// Daily returns: `v[i] / v[i-1] - 1` per session (the first
    /// session has no return and is dropped).
    #[must_use]
    pub fn returns(&self) -> Vec<f64> {
        self.equity
            .windows(2)
            .map(|w| {
                let [prev, cur] = w else {
                    return 0.0;
                };
                cur / prev.max(f64::EPSILON) - 1.0
            })
            .collect()
    }
}

/// Pearson correlation of two equal-length samples.
#[must_use]
pub fn pearson(a: &[f64], b: &[f64]) -> f64 {
    if a.len() != b.len() || a.len() < 2 {
        return 0.0;
    }
    let n = a.len() as f64;
    let (mut sa, mut sb) = (0.0, 0.0);
    for pair in a.iter().zip(b.iter()) {
        sa += pair.0;
        sb += pair.1;
    }
    let (ma, mb) = (sa / n, sb / n);
    let mut cov = 0.0;
    let mut va = 0.0;
    let mut vb = 0.0;
    for pair in a.iter().zip(b.iter()) {
        let (da, db) = (pair.0 - ma, pair.1 - mb);
        cov += da * db;
        va += da * da;
        vb += db * db;
    }
    let denom = (va * vb).sqrt();
    if denom < f64::EPSILON {
        return 0.0;
    }
    cov / denom
}

/// The NxN correlation matrix of the strategies' daily returns,
/// aligned to the shortest sample. Diagonal is 1.0 by definition;
/// off-diagonal entries are Pearson correlations in [-1, 1] (the
/// diverging heatmap's native domain).
#[must_use]
pub fn correlation_matrix(strategies: &[StrategySample]) -> Vec<Vec<f64>> {
    let n = strategies.len();
    let mut matrix = vec![vec![0.0; n]; n];
    let returns: Vec<Vec<f64>> = strategies.iter().map(|s| s.returns()).collect();
    // Align to the shortest return series.
    let len = returns.iter().map(Vec::len).min().unwrap_or(0);
    for (i, ri) in returns.iter().enumerate() {
        let Some(row) = matrix.get_mut(i) else {
            continue;
        };
        for (j, rj) in returns.iter().enumerate() {
            let value = if i == j {
                1.0
            } else {
                let a: Vec<f64> = ri.iter().take(len).copied().collect();
                let b: Vec<f64> = rj.iter().take(len).copied().collect();
                pearson(&a, &b)
            };
            if let Some(slot) = row.get_mut(j) {
                *slot = value;
            }
        }
    }
    matrix
}

/// Align all samples to the shortest equity length (truncate).
#[must_use]
pub fn aligned(strategies: &[StrategySample]) -> Vec<Vec<f64>> {
    let len = strategies.iter().map(|s| s.equity.len()).min().unwrap_or(0);
    strategies
        .iter()
        .map(|s| s.equity.iter().take(len).copied().collect())
        .collect()
}
