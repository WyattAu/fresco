//! Numerical waveform import and visualization for the fresco stack
//! (app-support layer above charts and paint-kit, unpublished).
//!
//! The core is a deterministic ngspice ASCII raw parser and a CSV
//! parser producing a [`Sweep`]: one independent variable (time,
//! frequency, sweep parameter) plus named traces. Rendering maps a
//! sweep onto charts' `Multiline` for deterministic plot output, and
//! the sweep animation composes with video-kit for mp4 export.

use std::fmt;
use std::io;

use fresco_charts::Multiline;
use paint_kit::{Painter, Rect, Surface};

/// Import and render failure modes.
#[derive(Debug)]
pub enum WaveError {
    /// Filesystem I/O failed.
    Io(io::Error),
    /// The text was not a parsable waveform file.
    Format(String),
    /// The sweep carries no samples.
    Empty,
}

impl fmt::Display for WaveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WaveError::Io(e) => write!(f, "waveform i/o: {e}"),
            WaveError::Format(why) => write!(f, "waveform format: {why}"),
            WaveError::Empty => write!(f, "waveform has no samples"),
        }
    }
}

impl std::error::Error for WaveError {}

impl From<io::Error> for WaveError {
    fn from(e: io::Error) -> Self {
        WaveError::Io(e)
    }
}

/// One named series of samples.
#[derive(Clone, Debug, PartialEq)]
pub struct Trace {
    /// Trace name (the ngspice variable name or the CSV column).
    pub name: String,
    /// Samples in sweep order.
    pub samples: Vec<f64>,
}

impl Trace {
    /// Summary statistics over the samples.
    #[must_use]
    pub fn stats(&self) -> TraceStats {
        let mut min = f64::INFINITY;
        let mut max = f64::NEG_INFINITY;
        let mut sum = 0.0_f64;
        for value in &self.samples {
            min = min.min(*value);
            max = max.max(*value);
            sum += *value;
        }
        let count = self.samples.len() as f64;
        TraceStats {
            min: if count > 0.0 { min } else { 0.0 },
            max: if count > 0.0 { max } else { 0.0 },
            mean: if count > 0.0 { sum / count } else { 0.0 },
            count: self.samples.len(),
        }
    }
}

/// Summary statistics for a [`Trace`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TraceStats {
    /// Minimum sample.
    pub min: f64,
    /// Maximum sample.
    pub max: f64,
    /// Arithmetic mean.
    pub mean: f64,
    /// Sample count.
    pub count: usize,
}

/// A sweep: one independent variable plus named traces over it.
#[derive(Clone, Debug, PartialEq)]
pub struct Sweep {
    /// The independent variable's name (`time`, `frequency`, ...).
    pub variable: String,
    /// The dependent traces, in file order.
    pub traces: Vec<Trace>,
}

impl Sweep {
    /// Chart-ready series: the dependent traces in order.
    #[must_use]
    pub fn to_series(&self) -> Vec<Vec<f64>> {
        self.traces.iter().map(|t| t.samples.clone()).collect()
    }
}

/// Parse ngspice ASCII raw text (`.flags real`): directives, a
/// `.variables` block (index, name, type per line, first entry is the
/// sweep variable), then a `.values` block of numbers chunked into
/// rows of one value per variable.
///
/// # Errors
/// [`WaveError::Format`] on missing blocks or malformed values;
/// [`WaveError::Empty`] on zero points.
pub fn parse_ngspice_raw(text: &str) -> Result<Sweep, WaveError> {
    let mut names: Vec<String> = Vec::new();
    let mut in_variables = false;
    let mut in_values = false;
    let mut numbers: Vec<f64> = Vec::new();
    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with(".values") {
            in_variables = false;
            in_values = true;
            continue;
        }
        if line.starts_with('.') {
            in_variables = line.starts_with(".variables");
            if let Some(rest) = line.strip_prefix(".no. variables") {
                let _ = rest
                    .trim()
                    .parse::<usize>()
                    .map_err(|_| WaveError::Format(format!("bad variable count: {rest}")))?;
            }
            continue;
        }
        if in_variables {
            let mut parts = line.split_whitespace();
            let _index = parts.next();
            let name = parts
                .next()
                .ok_or_else(|| WaveError::Format("variable without name".to_string()))?;
            names.push(name.to_string());
            continue;
        }
        if in_values {
            let first = line
                .split(',')
                .next()
                .ok_or_else(|| WaveError::Format("empty value line".to_string()))?
                .trim();
            let value = first
                .parse::<f64>()
                .map_err(|_| WaveError::Format(format!("bad number: {first}")))?;
            numbers.push(value);
        }
    }
    finish_raw(names, &numbers)
}

/// Assemble a sweep from parsed variable names and the flat value
/// stream (row-major: one row per point, one value per variable).
fn finish_raw(names: Vec<String>, numbers: &[f64]) -> Result<Sweep, WaveError> {
    let Some(variable) = names.first() else {
        return Err(WaveError::Format("no variables declared".to_string()));
    };
    if names.len() < 2 {
        return Err(WaveError::Format(
            "a sweep needs the variable plus at least one trace".to_string(),
        ));
    }
    if numbers.is_empty() {
        return Err(WaveError::Empty);
    }
    let nvars = names.len();
    if !numbers.len().is_multiple_of(nvars) {
        return Err(WaveError::Format(format!(
            "value count {} is not a multiple of the variable count {nvars}",
            numbers.len()
        )));
    }
    let points = numbers.len() / nvars;
    let mut traces: Vec<Vec<f64>> = vec![Vec::new(); nvars.saturating_sub(1)];
    for (row, chunk) in numbers.chunks(nvars).enumerate() {
        let _ = row;
        for (j, value) in chunk.iter().enumerate() {
            if j == 0 {
                continue; // the sweep variable itself
            }
            if let Some(slot) = traces.get_mut(j - 1) {
                slot.push(*value);
            }
        }
    }
    let traces = traces
        .into_iter()
        .zip(names.iter().skip(1))
        .map(|(samples, name)| Trace {
            name: name.clone(),
            samples,
        })
        .collect();
    let points_u = points as f64;
    let _ = points_u;
    Ok(Sweep {
        variable: variable.clone(),
        traces,
    })
}

/// Parse CSV text: a header row of names (first name is the sweep
/// variable), then numeric rows.
///
/// # Errors
/// [`WaveError::Format`] on ragged rows or malformed numbers;
/// [`WaveError::Empty`] on zero rows.
pub fn parse_csv(text: &str) -> Result<Sweep, WaveError> {
    let mut lines = text.lines().filter(|l| !l.trim().is_empty());
    let header = lines
        .next()
        .ok_or_else(|| WaveError::Format("csv has no header".to_string()))?;
    let names: Vec<String> = header
        .split(',')
        .map(|name| name.trim().to_string())
        .collect();
    if names.len() < 2 {
        return Err(WaveError::Format(
            "a sweep needs the variable plus at least one trace".to_string(),
        ));
    }
    let mut columns: Vec<Vec<f64>> = vec![Vec::new(); names.len()];
    for line in lines {
        for (j, cell) in line.split(',').enumerate() {
            let Some(slot) = columns.get_mut(j) else {
                return Err(WaveError::Format(format!(
                    "row has {} cells, header has {}",
                    line.split(',').count(),
                    names.len()
                )));
            };
            let value = cell
                .trim()
                .parse::<f64>()
                .map_err(|_| WaveError::Format(format!("bad number: {cell}")))?;
            slot.push(value);
        }
    }
    if columns.first().is_none_or(|c| c.is_empty()) {
        return Err(WaveError::Empty);
    }
    let traces = names
        .iter()
        .enumerate()
        .skip(1)
        .map(|(j, name)| Trace {
            name: name.clone(),
            samples: columns.get(j).cloned().unwrap_or_default(),
        })
        .collect();
    let _ = columns;
    Ok(Sweep {
        variable: names.first().cloned().unwrap_or_default(),
        traces,
    })
}

/// Render a sweep into a rect through charts' `Multiline` (each trace
/// normalized independently; colors cycled per trace).
pub fn render_sweep(
    sweep: &Sweep,
    surface: &mut Surface,
    painter: &mut Painter,
    rect: Rect,
    t: f64,
) {
    let mut fx = fresco_charts::ChartFx::new(surface, painter, t);
    Multiline::new(sweep.to_series()).draw(&mut fx, rect, t);
}

/// The sweep variable's point count (oracle and pacing use).
#[must_use]
pub fn point_count(sweep: &Sweep) -> usize {
    sweep.traces.first().map(|t| t.samples.len()).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use paint_kit::Vec2;

    const FIXTURE: &str = ".title demo
.date
.plotno
.flags real
.no. variables 3
.no. points 4
.variables
\t0\ttime\ttime
\t1\tv(out)\tvoltage
\t2\ti(vmeas)\tcurrent
.values
0.000000000000000e+00
0.000000000000000e+00
1.000000000000000e+00
1.000000000000000e-09
2.000000000000000e+00
3.000000000000000e+00
2.000000000000000e-09
4.000000000000000e+00
5.000000000000000e+00
3.000000000000000e-09
6.000000000000000e+00
7.000000000000000e+00
";

    /// Oracle (REQ-N1): the ngspice fixture parses into the sweep
    /// variable plus exact traces.
    #[test]
    fn ngspice_fixture_parses() -> Result<(), WaveError> {
        let sweep = parse_ngspice_raw(FIXTURE)?;
        assert_eq!(sweep.variable, "time");
        assert_eq!(sweep.traces.len(), 2, "two dependent traces");
        assert_eq!(
            sweep.traces.first().map(|t| t.name.as_str()),
            Some("v(out)")
        );
        assert_eq!(
            sweep.traces.first().map(|t| t.samples.as_slice()),
            Some(&[0.0, 2.0, 4.0, 6.0][..])
        );
        assert_eq!(
            sweep.traces.get(1).map(|t| t.samples.as_slice()),
            Some(&[1.0, 3.0, 5.0, 7.0][..])
        );
        Ok(())
    }

    /// Oracle (REQ-N1): trace statistics are exact.
    #[test]
    fn stats_are_exact() -> Result<(), WaveError> {
        let sweep = parse_ngspice_raw(FIXTURE)?;
        let trace = sweep.traces.first().ok_or(WaveError::Empty)?;
        let stats = trace.stats();
        assert_eq!(stats.min, 0.0);
        assert_eq!(stats.max, 6.0);
        assert_eq!(stats.mean, 3.0);
        assert_eq!(stats.count, 4);
        Ok(())
    }

    /// Oracle (REQ-N2): CSV parses into the same sweep shape.
    #[test]
    fn csv_fixture_parses() -> Result<(), WaveError> {
        let sweep = parse_csv("time,vout,imin\n0,0,10\n1,2,9\n2,4,8\n")?;
        assert_eq!(sweep.variable, "time");
        assert_eq!(sweep.traces.len(), 2);
        assert_eq!(
            sweep.traces.first().map(|t| t.samples.as_slice()),
            Some(&[0.0, 2.0, 4.0][..])
        );
        assert_eq!(
            sweep.traces.get(1).map(|t| t.samples.as_slice()),
            Some(&[10.0, 9.0, 8.0][..])
        );
        Ok(())
    }

    /// Oracle (REQ-N3): rendering a sweep is deterministic and puts
    /// ink in the rect.
    #[test]
    fn render_is_deterministic_with_ink() -> Result<(), Box<dyn std::error::Error>> {
        let sweep = parse_ngspice_raw(FIXTURE)?;
        let paint = || -> Surface {
            let mut surface = Surface::new(96, 64).unwrap_or_default();
            let mut painter = Painter::default();
            surface.fill_solid([12, 14, 20, 255]);
            render_sweep(
                &sweep,
                &mut surface,
                &mut painter,
                Rect::from_size(Vec2::new(4.0, 4.0), Vec2::new(88.0, 56.0)),
                0.0,
            );
            surface
        };
        let a = paint();
        let b = paint();
        let lit = a
            .data()
            .iter()
            .skip(3)
            .step_by(4)
            .filter(|&&alpha| alpha > 0)
            .count();
        assert!(lit > 200, "plot put ink down: {lit} lit pixels");
        assert_eq!(a.data(), b.data(), "deterministic render");
        Ok(())
    }

    /// Oracle (REQ-N4): an animated sweep-window export through
    /// video-kit is deterministic (two runs, identical per-frame
    /// hashes) and every frame carries ink.
    #[test]
    fn sweep_export_is_deterministic_with_ink() -> Result<(), Box<dyn std::error::Error>> {
        use video_kit::{BmpSequenceSink, FrameSink, export};
        let sweep = parse_ngspice_raw(FIXTURE)?;
        let hash_run = || -> Result<Vec<u64>, Box<dyn std::error::Error>> {
            let dir = std::env::temp_dir().join(format!(
                "wave-kit-export-{}-{}",
                std::process::id(),
                u64::from(
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.subsec_nanos())
                        .unwrap_or(0)
                )
            ));
            let mut sink = BmpSequenceSink::new(&dir, "s")?;
            let mut frame_hashes: Vec<u64> = Vec::new();
            let mut draw = |t: f64, surface: &mut Surface| {
                surface.fill_solid([12, 14, 20, 255]);
                // A sliding window over the trace samples: the frame
                // index drives which slice renders.
                let offset = ((t * 4.0) as usize).min(2);
                let windowed = Sweep {
                    variable: sweep.variable.clone(),
                    traces: sweep
                        .traces
                        .iter()
                        .map(|trace| Trace {
                            name: trace.name.clone(),
                            samples: trace
                                .samples
                                .get(offset..offset + 2)
                                .unwrap_or(&trace.samples[..])
                                .to_vec(),
                        })
                        .collect(),
                };
                let mut painter = Painter::default();
                render_sweep(
                    &windowed,
                    surface,
                    &mut painter,
                    Rect::from_size(Vec2::new(4.0, 4.0), Vec2::new(88.0, 56.0)),
                    t,
                );
                frame_hashes.push(video_kit::fnv1a(surface.data()));
            };
            export(96, 64, 12, 8, &mut sink, &mut draw)?;
            sink.finish()?;
            let _ = std::fs::remove_dir_all(&dir);
            Ok(frame_hashes)
        };
        let a = hash_run()?;
        let b = hash_run()?;
        assert_eq!(a.len(), 8, "eight frames exported");
        assert!(a.iter().all(|h| *h != 0), "every frame carries pixels");
        assert_eq!(a, b, "two exports identical");
        Ok(())
    }

    /// Oracle: malformed input is a Format error, never a panic.
    #[test]
    fn malformed_is_format_error() {
        assert!(matches!(
            parse_ngspice_raw(".no. variables 2\n.values\nnot-a-number\n"),
            Err(WaveError::Format(_))
        ));
        assert!(matches!(parse_ngspice_raw(""), Err(WaveError::Format(_))));
        assert!(matches!(
            parse_csv("only-one-column\n1\n"),
            Err(WaveError::Format(_))
        ));
    }
}
