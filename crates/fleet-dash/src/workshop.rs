//! A-01: the quant workshop shell. Composes the replay chart, the
//! depth ladder, the live blotter, and the strategy-correlation
//! heatmap into one multi-panel surface with a deterministic split
//! layout and the ADR-0007 L0 signature skip (paint+present only
//! when an input changes).
//!
//! The layout is pure: same workspace dims, same panel rects.

use crate::blotter::BlotterFeed;
use crate::cache::fnv64;
use crate::compare::{StrategySample, correlation_matrix};
use crate::replay::replay;

use fresco_charts::ChartFx;
use paint_kit::painter::PaintBackend;
use paint_kit::{Paint, Painter, Rect, Solid, Surface, Vec2};
use scene_kit::{DamageTracker, FramePlan};
use tape_kit::Rng;
use widget_kit::DrawListPainter;
use widget_kit::Rect2D;
use widget_kit::dock::Dock;
use widget_kit::form::{OrderTicket, TicketKey, TicketOrder};
use widget_kit::render::{WidgetColors, WidgetRenderer};

/// Panel ids of the canonical workshop dock (the tuple order of
/// [`panel_rects`]): the left column stacks the ladder and blotter,
/// the middle column stacks the replay and the correlation heatmap,
/// and the right rail stacks the order ticket over the strategy
/// monitor (the classic trading-workstation ticket rail).
pub const REPLAY: usize = 0;
/// Depth ladder panel id.
pub const LADDER: usize = 1;
/// Blotter panel id.
pub const BLOTTER: usize = 2;
/// Correlation heatmap panel id.
pub const HEAT: usize = 3;
/// Order ticket panel id.
pub const TICKET: usize = 4;
/// Strategy monitor panel id.
pub const MONITOR: usize = 5;

/// The canonical workshop dock (A-01 adoption of D-05): left column
/// ladder over blotter, middle column replay over heatmap, right
/// rail ticket over monitor.
#[must_use]
pub fn default_dock() -> Dock {
    let mid_share = 0.429_f64 / 0.649;
    Dock::HSplit(
        Box::new(Dock::VSplit(
            Box::new(Dock::Leaf(LADDER)),
            0.5,
            Box::new(Dock::Leaf(BLOTTER)),
        )),
        0.351,
        Box::new(Dock::HSplit(
            Box::new(Dock::VSplit(
                Box::new(Dock::Leaf(REPLAY)),
                0.5,
                Box::new(Dock::Leaf(HEAT)),
            )),
            mid_share,
            Box::new(Dock::VSplit(
                Box::new(Dock::Leaf(TICKET)),
                0.6,
                Box::new(Dock::Leaf(MONITOR)),
            )),
        )),
    )
}

/// Lay `dock` out into the workshop chrome: the pad-inset viewport,
/// each panel shrunk by half the gap so the 4px seams survive. The
/// dock is the single source of truth for the panel geometry.
#[must_use]
pub fn dock_to_rects(dock: &Dock, w: u32, h: u32) -> Vec<(usize, Rect)> {
    let wf = f64::from(w);
    let hf = f64::from(h);
    let pad = 4.0;
    let gap = 4.0;
    let inset = gap * 0.5;
    let mut out = vec![
        (
            REPLAY,
            Rect {
                x0: 0.0,
                y0: 0.0,
                x1: 0.0,
                y1: 0.0,
            },
        ),
        (
            LADDER,
            Rect {
                x0: 0.0,
                y0: 0.0,
                x1: 0.0,
                y1: 0.0,
            },
        ),
        (
            BLOTTER,
            Rect {
                x0: 0.0,
                y0: 0.0,
                x1: 0.0,
                y1: 0.0,
            },
        ),
        (
            HEAT,
            Rect {
                x0: 0.0,
                y0: 0.0,
                x1: 0.0,
                y1: 0.0,
            },
        ),
        (
            TICKET,
            Rect {
                x0: 0.0,
                y0: 0.0,
                x1: 0.0,
                y1: 0.0,
            },
        ),
        (
            MONITOR,
            Rect {
                x0: 0.0,
                y0: 0.0,
                x1: 0.0,
                y1: 0.0,
            },
        ),
    ];
    for (id, r) in dock.layout_tagged(widget_kit::Size2D {
        width: wf - pad * 2.0,
        height: hf - pad * 2.0,
    }) {
        if let Some(slot) = out.iter_mut().find(|(pid, _)| *pid == id) {
            slot.1 = Rect {
                x0: r.x + pad + inset,
                y0: r.y + pad + inset,
                x1: r.x + pad + r.width - inset,
                y1: r.y + pad + r.height - inset,
            };
        }
    }
    out
}

/// The canonical six-panel layout: the default dock laid out into
/// (replay, ladder, blotter, heat, ticket, monitor).
#[must_use]
pub fn panel_rects(w: u32, h: u32) -> (Rect, Rect, Rect, Rect, Rect, Rect) {
    let rects = dock_to_rects(&default_dock(), w, h);
    let get = |id: usize| -> Rect {
        rects
            .iter()
            .find(|(pid, _)| *pid == id)
            .map(|(_, r)| *r)
            .unwrap_or(Rect {
                x0: 0.0,
                y0: 0.0,
                x1: 0.0,
                y1: 0.0,
            })
    };
    (
        get(REPLAY),
        get(LADDER),
        get(BLOTTER),
        get(HEAT),
        get(TICKET),
        get(MONITOR),
    )
}

/// The N-cell grid layout: `cols` x `rows` equal cells with the
/// same pad/gap as `panel_rects`, ordered row-major. The D-05 seam:
/// a panel framework allocates these rects to widgets.
#[must_use]
pub fn grid_rects(w: u32, h: u32, cols: usize, rows: usize) -> Vec<Rect> {
    let wf = f64::from(w);
    let hf = f64::from(h);
    let pad = 4.0;
    let gap = 4.0;
    let cols = cols.max(1);
    let rows = rows.max(1);
    let cell_w = (wf - pad * 2.0 - gap * (cols - 1) as f64) / cols as f64;
    let cell_h = (hf - pad * 2.0 - gap * (rows - 1) as f64) / rows as f64;
    let mut rects = Vec::with_capacity(cols * rows);
    for r in 0..rows {
        for c in 0..cols {
            rects.push(Rect {
                x0: pad + (cell_w + gap) * c as f64,
                y0: pad + (cell_h + gap) * r as f64,
                x1: pad + (cell_w + gap) * c as f64 + cell_w,
                y1: pad + (cell_h + gap) * r as f64 + cell_h,
            });
        }
    }
    rects
}

/// The M-03 ops console strip: the snapshot rendered as one
/// deterministic text row - the operator view the fleet-dash
/// pattern implies. Same snapshot in, same pixels out.
pub fn draw_ops_console(
    renderer: &mut dyn WidgetRenderer,
    rect: Rect2D,
    snap: &OpsSnapshot,
    colors: &WidgetColors,
) {
    renderer.panel(rect, colors.button);
    let line = format!(
        "ops ticks {} sessions {} cursor {} orders {} renders {} skips {} skip {:.0}% panels {}",
        snap.ticks,
        snap.sessions,
        snap.cursor,
        snap.orders,
        snap.renders,
        snap.skips,
        snap.skip_pct,
        snap.panels,
    );
    renderer.label_text(
        Rect2D {
            x: rect.x + 4.0,
            y: rect.y + (rect.height - 14.0) * 0.5,
            width: (rect.width - 8.0).max(0.0),
            height: 14.0,
        },
        &line,
        12.0,
        colors.text,
    );
}

/// The status bar: a bottom strip with text segments. Deterministic:
/// segments in, pinned pixels out.
pub fn draw_status_bar(
    renderer: &mut dyn WidgetRenderer,
    rect: Rect2D,
    segments: &[String],
    colors: &WidgetColors,
) {
    if segments.is_empty() || rect.width <= 0.0 || rect.height <= 0.0 {
        return;
    }
    renderer.panel(rect, colors.button);
    let seg_w = rect.width / segments.len() as f64;
    for (i, seg) in segments.iter().enumerate() {
        renderer.label_text(
            Rect2D {
                x: rect.x + seg_w * i as f64 + 4.0,
                y: rect.y + (rect.height - 14.0) * 0.5,
                width: seg_w - 8.0,
                height: 14.0,
            },
            seg,
            12.0,
            colors.text,
        );
    }
}

/// A streaming comparison strategy: the equity curve grows one
/// session per workshop tick, seeded per strategy (deterministic).
pub struct LiveStrategy {
    /// The strategy name.
    pub name: String,
    /// Equity per session (grows with ticks).
    pub equity: Vec<f64>,
    /// Synthetic position: 1 long, 0 flat (A-04 monitor state).
    pub position: i64,
    /// Synthetic fill count (a flip logs one fill).
    pub fills: usize,
    rng: Rng,
}

/// The per-window frame cache bound (A-02): the workshop presents
/// up to four windows without unbounded memory (the S-03 doctrine).
pub const MAX_WINDOWS: usize = 4;

/// One window's held frame: the composited bytes of the last
/// produced frame at these dims (the region-composited render seeds
/// from it), plus the per-component signatures the frame was
/// painted with (the damage plan compares against these - per
/// window, so N windows present one state independently).
struct FrameEntry {
    data: Vec<u8>,
    comp_sigs: [u64; 6],
}

/// The A-04 monitor row state for one streaming strategy.
#[derive(Debug, Clone, PartialEq)]
pub struct StrategyStatus {
    /// The strategy name.
    pub name: String,
    /// Mark equity (last session).
    pub equity: f64,
    /// 1 long, 0 flat.
    pub position: i64,
    /// Fills logged so far (position flips).
    pub fills: usize,
}

/// The M-03 ops snapshot: workshop health for the operator console.
#[derive(Debug, Clone, PartialEq)]
pub struct OpsSnapshot {
    /// Feed ticks so far.
    pub ticks: u64,
    /// Sessions per streaming strategy.
    pub sessions: usize,
    /// The replay cursor.
    pub cursor: usize,
    /// Orders in the log.
    pub orders: usize,
    /// Frames actually painted (ADR-0007).
    pub renders: u64,
    /// Frames skipped by the compositor signature.
    pub skips: u64,
    /// The skip ratio in percent (the damage-tracking evidence).
    pub skip_pct: f64,
    /// Docked panel count.
    pub panels: usize,
    /// The dock serialization (the saved-layout artifact).
    pub dock: String,
}

impl LiveStrategy {
    fn new(name: &str, seed: u64) -> Self {
        Self {
            name: name.to_string(),
            equity: vec![10_000.0],
            position: 0,
            fills: 0,
            rng: Rng::new(seed),
        }
    }

    fn advance(&mut self, vol: f64) {
        let last = self.equity.last().copied().unwrap_or(10_000.0);
        let next = last * (1.0 + self.rng.normal() * vol);
        self.equity.push(next);
        // A-04: a deterministic synthetic regime - one chance in five
        // per session that the position flips, logging a fill. The
        // seed drives everything: the same seed, the same trade
        // history.
        if self.rng.unit() < 0.2 {
            self.position = 1 - self.position;
            self.fills += 1;
        }
    }
}

/// The A-01 splitter handles: which dock split a ratio change
/// addresses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Split {
    /// The left column's ladder/blotter row split.
    LeftRow,
    /// The middle column's replay/heatmap row split.
    MidRow,
    /// The right rail's ticket/monitor row split.
    RailRow,
    /// The left/middle/rest column split (the root).
    Columns,
    /// The middle column vs the right rail split.
    MidRight,
}

impl Split {
    /// Apply `ratio` (clamped) to the addressed split. Returns false
    /// when the tree shape does not carry the split (never, for the
    /// canonical dock).
    pub fn apply(self, dock: &mut Dock, ratio: f64) -> bool {
        match self {
            Split::LeftRow => match dock {
                Dock::HSplit(a, _, _) => {
                    a.set_ratio(ratio);
                    true
                }
                _ => false,
            },
            Split::MidRow => match dock {
                Dock::HSplit(_, _, b) => match b.as_mut() {
                    Dock::HSplit(c, _, _) => {
                        c.set_ratio(ratio);
                        true
                    }
                    _ => false,
                },
                _ => false,
            },
            Split::RailRow => match dock {
                Dock::HSplit(_, _, b) => match b.as_mut() {
                    Dock::HSplit(_, _, c) => {
                        c.set_ratio(ratio);
                        true
                    }
                    _ => false,
                },
                _ => false,
            },
            Split::Columns => {
                dock.set_ratio(ratio);
                true
            }
            Split::MidRight => match dock {
                Dock::HSplit(_, _, b) => {
                    b.set_ratio(ratio);
                    true
                }
                _ => false,
            },
        }
    }
}

/// The composed quant workshop: streaming blotter, depth ladder,
/// replay chart, and the strategy-correlation heatmap in one
/// skip-gated surface.
pub struct Workshop {
    feed: BlotterFeed,
    tape: tape_kit::Tape,
    /// D-03: the order ticket + the submitted order log (in-memory).
    ticket: OrderTicket,
    orders: Vec<TicketOrder>,
    /// B-02: the streaming comparison strategies (correlation heatmap
    /// panel) - one session per workshop tick.
    strategies: Vec<LiveStrategy>,
    /// A-01: the dock tree driving the panel geometry (the saved
    /// layout is a corpus artifact).
    dock: Dock,

    /// S2: the GPU scene path (the `gpu` feature). `None` until
    /// armed and probed; chart panels record into vello scenes
    /// rendered offscreen, then copy into the CPU frame.
    #[cfg(feature = "gpu")]
    charts: Option<fresco_paint_gpu_kit::OffscreenGpu>,
    #[cfg(feature = "gpu")]
    charts_armed: bool,
    #[cfg(feature = "gpu")]
    charts_probed: bool,
    /// S3/L1: the damage regions of the last produced frame (the
    /// damage plan's Regions output, render coordinates). The GPU
    /// upload path feeds these to `present_with_damage`.
    last_regions: Option<Vec<Rect>>,
    cursor: usize,
    /// A-02: per-window frame caches - each presenter (dims) holds
    /// its own last frame and signature, so N windows present one
    /// workspace state independently. Bounded: MAX_WINDOWS entries,
    /// cleared wholesale when full (deterministic, never unbounded).
    frames: std::collections::HashMap<(u32, u32), FrameEntry>,
    /// Frames rendered since construction (ADR-0007 skip-ratio metric).
    renders: u64,
    /// Frames skipped by the compositor signature (ADR-0007: the skip
    /// ratio is the damage-tracking evidence).
    skips: u64,
}

impl Default for Workshop {
    fn default() -> Self {
        Self::with_instruments(
            ["BTC", "ETH", "SOL", "DOGE"]
                .iter()
                .map(|s| (*s).to_string())
                .collect(),
            2026,
        )
    }
}

impl Workshop {
    /// A workshop over a custom instrument list (the scale lab drives
    /// this with 120 symbols).
    #[must_use]
    pub fn with_instruments(symbols: Vec<String>, seed: u64) -> Self {
        // The comparison set: four streaming strategies, seeded per
        // strategy (deterministic from the workshop seed).
        let strategies: Vec<LiveStrategy> = ["alpha", "beta", "gamma", "delta"]
            .iter()
            .enumerate()
            .map(|(i, name)| LiveStrategy::new(name, seed.wrapping_add(0x51 + i as u64)))
            .collect();
        Self {
            feed: BlotterFeed::new(symbols, seed, 24_000.0, 0.008),
            tape: tape_kit::generate(&tape_kit::TapeSpec {
                instrument: "WS".to_string(),
                seed: 12,
                n_bars: 200,
                dt_secs: 3600,
                base_price: 500.0,
                drift: 0.002,
                vol: 0.02,
                regime_p: 0.05,
                gap_p: 0.01,
                base_volume: 500.0,
            }),
            strategies,
            dock: default_dock(),

            #[cfg(feature = "gpu")]
            charts: None,
            #[cfg(feature = "gpu")]
            charts_armed: false,
            #[cfg(feature = "gpu")]
            charts_probed: false,
            last_regions: None,
            ticket: OrderTicket::new("BTC"),
            orders: Vec::new(),
            cursor: 0,
            frames: std::collections::HashMap::new(),
            renders: 0,
            skips: 0,
        }
    }

    /// Advance one blotter tick: the feed moves and every comparison
    /// strategy gains a session.
    pub fn tick(&mut self) {
        self.feed.tick();
        for strat in &mut self.strategies {
            strat.advance(0.015);
        }
    }

    /// Advance `k` ticks (the scale lab and the monitors drive this).
    pub fn tick_n(&mut self, k: usize) {
        for _ in 0..k {
            self.tick();
        }
    }

    /// Route a ticket key into the order ticket. A valid Submit
    /// appends the order to the log and resets the ticket.
    pub fn handle_ticket_key(&mut self, key: TicketKey) -> bool {
        if key == TicketKey::Submit {
            if let Ok(order) = self.ticket.validate() {
                self.orders.push(order);
                self.ticket = OrderTicket::new("BTC");
                return true;
            }
            return false;
        }
        self.ticket.handle(key)
    }

    /// The submitted order log.
    #[must_use]
    pub fn orders(&self) -> &[TicketOrder] {
        &self.orders
    }

    /// Move the replay cursor to `n` (clamped to the tape).
    pub fn set_cursor(&mut self, n: usize) {
        self.cursor = n.min(self.tape.bars.len());
    }

    /// The workshop dock (A-01): the panel geometry's source of
    /// truth.
    #[must_use]
    pub fn dock(&self) -> &Dock {
        &self.dock
    }

    /// Move a splitter (clamped to the D-05 range). A ratio change
    /// is scene state: the next render picks it up through the
    /// signature.
    pub fn set_split(&mut self, which: Split, ratio: f64) {
        let _ = which.apply(&mut self.dock, ratio);
    }

    /// Save the dock layout (the canonical serialization - the
    /// saved layout is a corpus artifact).
    #[must_use]
    pub fn dock_save(&self) -> String {
        self.dock.save()
    }

    /// Load a dock layout. Returns false (and keeps the current
    /// dock) for any malformed serialization - bad bytes are
    /// rejected, never guessed at.
    pub fn dock_load(&mut self, text: &str) -> bool {
        match Dock::load(text) {
            Some(d) => {
                self.dock = d;
                true
            }
            None => false,
        }
    }

    /// The cursor position.
    #[must_use]
    pub const fn cursor(&self) -> usize {
        self.cursor
    }

    /// Frames rendered since construction (vs loop frames: the skip
    /// ratio is the ADR-0007 evidence).
    #[must_use]
    pub fn renders(&self) -> u64 {
        self.renders
    }

    /// Frames skipped by the compositor signature. With `renders()`,
    /// the skip ratio is the ADR-0007 damage-tracking evidence.
    #[must_use]
    pub fn skips(&self) -> u64 {
        self.skips
    }

    /// The correlation matrix of the live strategies' daily returns.
    #[must_use]
    pub fn correlation(&self) -> Vec<Vec<f64>> {
        let samples: Vec<StrategySample> = self
            .strategies
            .iter()
            .map(|s| StrategySample::new(&s.name, s.equity.clone()))
            .collect();
        correlation_matrix(&samples)
    }

    /// Feed ticks so far (the blotter's update counter).
    #[must_use]
    pub fn feed_ticks(&self) -> u64 {
        self.feed.ticks()
    }

    /// The M-03 ops snapshot: the workshop health an operator (or an
    /// agent) reads. Pure function of the render history + inputs.
    #[must_use]
    pub fn ops_snapshot(&self) -> OpsSnapshot {
        let total = self.renders.saturating_add(self.skips);
        let skip_pct = if total > 0 {
            let s = f64::from(u32::try_from(self.skips).unwrap_or(0));
            let t = f64::from(u32::try_from(total).unwrap_or(1));
            100.0 * s / t
        } else {
            0.0
        };
        OpsSnapshot {
            ticks: self.feed.ticks(),
            sessions: self.strategy_sessions(),
            cursor: self.cursor,
            orders: self.orders.len(),
            renders: self.renders,
            skips: self.skips,
            skip_pct,
            panels: self.dock.leaves(),
            dock: self.dock.save(),
        }
    }

    /// Sessions per streaming strategy (grows one per workshop tick).
    #[must_use]
    pub fn strategy_sessions(&self) -> usize {
        self.strategies.first().map(|s| s.equity.len()).unwrap_or(0)
    }

    /// The A-04 monitor state: per-strategy name, equity, position,
    /// and fill count, in registration order. Pure function of the
    /// tick count (the seed drives the regime).
    #[must_use]
    pub fn strategy_status(&self) -> Vec<StrategyStatus> {
        self.strategies
            .iter()
            .map(|s| StrategyStatus {
                name: s.name.clone(),
                equity: s.equity.last().copied().unwrap_or(10_000.0),
                position: s.position,
                fills: s.fills,
            })
            .collect()
    }

    /// Paint the composed workspace if any input changed. Returns
    /// None when the signature is unchanged (paint and present both
    /// skipped; the compositor holds the last frame).
    /// The frame signature at `w` x `h`: cursor + tick counter +
    /// session count + the ticket state + the dock layout + dims.
    /// The GPU path's change detector (the caller skips the paint
    /// when the signature is unchanged). The ticket is part of the
    /// visible surface - a ticket edit that misses the signature
    /// goes stale (the oracle caught exactly that).
    #[must_use]
    pub fn frame_sig(&self, w: u32, h: u32) -> u64 {
        let mut sig_bytes = Vec::new();
        sig_bytes.extend_from_slice(&w.to_le_bytes());
        sig_bytes.extend_from_slice(&h.to_le_bytes());
        sig_bytes.extend_from_slice(&self.cursor.to_le_bytes());
        sig_bytes.extend_from_slice(&self.feed.ticks().to_le_bytes());
        sig_bytes.extend_from_slice(self.dock.save().as_bytes());
        sig_bytes.push(0);
        sig_bytes.extend_from_slice(
            &u64::try_from(self.strategy_sessions())
                .unwrap_or(0)
                .to_le_bytes(),
        );
        sig_bytes.extend_from_slice(self.ticket.sym().as_bytes());
        sig_bytes.push(0);
        sig_bytes.extend_from_slice(self.ticket.qty().as_bytes());
        sig_bytes.push(0);
        sig_bytes.extend_from_slice(self.ticket.price().as_bytes());
        sig_bytes.push(0);
        sig_bytes.push(u8::from(self.ticket.is_sell()));
        sig_bytes.push(self.ticket.error_code());
        sig_bytes.extend_from_slice(&u64::try_from(self.orders.len()).unwrap_or(0).to_le_bytes());
        fnv64(&sig_bytes)
    }

    /// Paint the composed workspace into `surface` through `painter`:
    /// the CPU raster, or a GPU scene recorder (the S2 scene path,
    /// where the same composition flows through the same
    /// `PaintBackend` contract).
    ///
    /// The status bar reserves the bottom 22px. Pair with
    /// [`Self::frame_sig`]: the caller skips the paint when the
    /// signature is unchanged. Pure composition - no counters, no
    /// caches.
    pub fn paint_composition(
        &mut self,
        surface: &mut Surface,
        painter: &mut dyn PaintBackend,
        w: u32,
        h: u32,
    ) {
        // The status bar reserves the bottom 22px; panels sit above it.
        let bar_h = 22.0_f64;
        let panel_h = h.saturating_sub(22);
        let (replay_r, ladder_r, blotter_r, heat_r, ticket_r, monitor_r) = {
            let rects = dock_to_rects(&self.dock, w, panel_h);
            let get = |id: usize| -> Rect {
                rects
                    .iter()
                    .find(|(pid, _)| *pid == id)
                    .map(|(_, r)| *r)
                    .unwrap_or(Rect {
                        x0: 0.0,
                        y0: 0.0,
                        x1: 0.0,
                        y1: 0.0,
                    })
            };
            (
                get(REPLAY),
                get(LADDER),
                get(BLOTTER),
                get(HEAT),
                get(TICKET),
                get(MONITOR),
            )
        };
        let bar_rect = Rect2D {
            x: 0.0,
            y: f64::from(panel_h),
            width: f64::from(w),
            height: bar_h,
        };
        let title_h = 16.0_f64;
        painter.fill_rect(
            surface,
            Rect::from_size(Vec2::ZERO, Vec2::new(f64::from(w), f64::from(h))),
            &Paint::from(Solid::new([16, 18, 24, 255])),
        );
        // Panel title strips (content insets below each title). The
        // strips are part of the full paint - the frame signature
        // covers them.
        for (name, r) in [
            ("REPLAY", &replay_r),
            ("BOOK", &ladder_r),
            ("BLOTTER", &blotter_r),
            ("CORRELATION", &heat_r),
        ] {
            painter.fill_rect(
                surface,
                Rect::from_size(Vec2::new(r.x0, r.y0), Vec2::new(r.width(), title_h)),
                &Paint::from(Solid::new([40, 44, 54, 255])),
            );
            painter.fill_rect(
                surface,
                Rect::from_size(
                    Vec2::new(r.x0 + 3.0, r.y0 + 3.0),
                    Vec2::new(r.width() - 6.0, title_h - 6.0),
                ),
                &Paint::from(Solid::new([200, 204, 214, 255])),
            );
            let _ = name;
        }
        // Replay chart at the cursor. The scene path when the GPU
        // panel path is armed: the chart records into a vello scene
        // rendered offscreen, then copies into the frame.
        let frame = replay(&self.tape, self.cursor);
        let replay_local =
            Rect::from_size(Vec2::ZERO, Vec2::new(replay_r.width(), replay_r.height()));
        {
            #[cfg(feature = "gpu")]
            let via_gpu = self.chart_via_gpu(
                u32::try_from(replay_r.width() as u64).unwrap_or(1),
                u32::try_from(replay_r.height() as u64).unwrap_or(1),
                replay_r.x0,
                replay_r.y0,
                surface,
                |fx| {
                    Self::panel_backdrop(fx, replay_local);
                    fresco_charts::EquityChart::new(frame.equity.clone()).draw(fx, replay_local);
                },
            );
            #[cfg(not(feature = "gpu"))]
            let via_gpu = false;
            if !via_gpu {
                let mut fx = ChartFx::new(surface, painter, 0.0);
                let equity = fresco_charts::EquityChart::new(frame.equity.clone());
                equity.draw(&mut fx, replay_r);
            }
        }
        // Depth ladder from the tape's last bars (the live book proxy).
        let ladder_levels: Vec<fresco_charts::DepthLevel> = self
            .tape
            .bars
            .iter()
            .rev()
            .take(8)
            .map(|b| fresco_charts::DepthLevel {
                price: b.c,
                bid: b.v * 0.6,
                ask: b.v * 0.4,
            })
            .collect();
        let ladder = fresco_charts::DepthLadder::new(ladder_levels);
        let ladder_local =
            Rect::from_size(Vec2::ZERO, Vec2::new(ladder_r.width(), ladder_r.height()));
        {
            #[cfg(feature = "gpu")]
            let via_gpu = self.chart_via_gpu(
                u32::try_from(ladder_r.width() as u64).unwrap_or(1),
                u32::try_from(ladder_r.height() as u64).unwrap_or(1),
                ladder_r.x0,
                ladder_r.y0,
                surface,
                |fx| {
                    Self::panel_backdrop(fx, ladder_local);
                    ladder.draw(fx, ladder_local);
                },
            );
            #[cfg(not(feature = "gpu"))]
            let via_gpu = false;
            if !via_gpu {
                let mut fx = ChartFx::new(surface, painter, 0.0);
                ladder.draw(&mut fx, ladder_r);
            }
        }
        // Blotter table (windowed).
        {
            let mut dl = DrawListPainter {
                surface,
                painter,
                colors: WidgetColors::default(),
            };
            let table = widget_kit::table::Table::default();
            table.render(
                self.feed.model(),
                &mut dl,
                Rect2D {
                    x: blotter_r.x0,
                    y: blotter_r.y0,
                    width: blotter_r.width(),
                    height: blotter_r.height(),
                },
                0,
                &widget_kit::WidgetColors::default(),
            );
        }
        // Strategy-correlation heatmap (B-02): recomputed from the
        // live strategies - it streams with the ticks.
        let matrix = self.correlation();
        let heat = fresco_charts::Heatmap::new(matrix);
        // The CPU path insets the heatmap 2px on the right and
        // bottom; the scene path mirrors the exact inset so the
        // cells land on the same pixels.
        let heat_w = (heat_r.width() - 2.0).max(1.0);
        let heat_h = (heat_r.height() - title_h - 2.0).max(1.0);
        {
            #[cfg(feature = "gpu")]
            let via_gpu = self.chart_via_gpu(
                u32::try_from(heat_w as u64).unwrap_or(1),
                u32::try_from(heat_h as u64).unwrap_or(1),
                heat_r.x0,
                heat_r.y0 + title_h,
                surface,
                |fx| {
                    // The inset region only: the CPU title strip above
                    // stays untouched, and the chart composites over
                    // the panel background - exactly the CPU layering.
                    fx.painter.fill_rect(
                        fx.surface,
                        Rect::from_size(Vec2::ZERO, Vec2::new(heat_w, heat_h)),
                        &Paint::from(Solid::new([16, 18, 24, 255])),
                    );
                    heat.draw_diverging(
                        fx,
                        Rect::from_size(Vec2::ZERO, Vec2::new(heat_w, heat_h)),
                        [60, 110, 220, 255],
                        [34, 38, 46, 255],
                        [220, 90, 70, 255],
                    );
                },
            );
            #[cfg(not(feature = "gpu"))]
            let via_gpu = false;
            if !via_gpu {
                let mut fx = ChartFx::new(surface, painter, 0.0);
                heat.draw_diverging(
                    &mut fx,
                    Rect {
                        x0: heat_r.x0,
                        y0: heat_r.y0 + title_h,
                        x1: heat_r.x1 - 2.0,
                        y1: heat_r.y1 - 2.0,
                    },
                    [60, 110, 220, 255],
                    [34, 38, 46, 255],
                    [220, 90, 70, 255],
                );
            }
        }
        // The order ticket (D-03): the right rail, top 60 percent.
        {
            let mut dl = DrawListPainter {
                surface,
                painter,
                colors: widget_kit::WidgetColors::default(),
            };
            self.ticket.draw(
                &mut dl,
                Rect2D {
                    x: ticket_r.x0,
                    y: ticket_r.y0,
                    width: ticket_r.width(),
                    height: ticket_r.height(),
                },
                &widget_kit::WidgetColors::default(),
            );
        }
        // The strategy monitor (A-04): the quant operator's home
        // screen - per-strategy equity, position, fills. Deterministic
        // text rows: the seed drives the regime, so the same tick
        // count paints the same rows.
        {
            let mut dl = DrawListPainter {
                surface,
                painter,
                colors: widget_kit::WidgetColors::default(),
            };
            dl.panel(
                Rect2D {
                    x: monitor_r.x0,
                    y: monitor_r.y0,
                    width: monitor_r.width(),
                    height: monitor_r.height(),
                },
                WidgetColors::default().button,
            );
            dl.label_text(
                Rect2D {
                    x: monitor_r.x0 + 4.0,
                    y: monitor_r.y0 + 2.0,
                    width: monitor_r.width() - 8.0,
                    height: title_h,
                },
                "strategies",
                12.0,
                WidgetColors::default().text,
            );
            let row_h = 15.0_f64;
            for (i, st) in self.strategy_status().into_iter().enumerate() {
                let y = monitor_r.y0 + title_h + 2.0 + row_h * i as f64;
                if y + row_h > monitor_r.y1 {
                    break;
                }
                let pos = if st.position == 1 { "LONG" } else { "flat" };
                let line = format!("{} {:.1} {pos} fills {}", st.name, st.equity, st.fills);
                dl.label_text(
                    Rect2D {
                        x: monitor_r.x0 + 4.0,
                        y,
                        width: monitor_r.width() - 8.0,
                        height: row_h,
                    },
                    &line,
                    12.0,
                    WidgetColors::default().text,
                );
            }
        }
        // The status bar: cursor / ticks / renders / skip ratio. The
        // counters are process telemetry, not scene state: they are
        // deliberately outside the compositor signature (a counter in
        // the sig would defeat skipping) and outside the determinism
        // contract (the oracle compares the panel region only).
        let total = self.renders.saturating_add(self.skips);
        let skip_pct = if total > 0 {
            let s = f64::from(u32::try_from(self.skips).unwrap_or(0));
            let t = f64::from(u32::try_from(total).unwrap_or(1));
            100.0 * s / t
        } else {
            0.0
        };
        let segments = [
            format!("cursor {}", self.cursor),
            format!("ticks {}", self.feed.ticks()),
            format!("renders {}", self.renders),
            format!("skip {skip_pct:.0}%"),
        ];
        let mut dl = DrawListPainter {
            surface,
            painter,
            colors: WidgetColors::default(),
        };
        draw_status_bar(&mut dl, bar_rect, &segments, &WidgetColors::default());
    }

    /// Arm the chart panels for the GPU scene path (the `gpu`
    /// feature). The device probes lazily on the first armed paint;
    /// without an adapter the panels fall back to the CPU raster.
    #[cfg(feature = "gpu")]
    pub fn arm_gpu(&mut self) {
        self.charts_armed = true;
    }

    /// Render `draw` (a chart in panel-local coordinates) through
    /// the GPU scene path and copy the result into `surface` at
    /// (px, py). Returns false when the scene path is not armed or
    /// the device is unavailable - the caller falls back to the CPU
    /// raster.
    #[cfg(feature = "gpu")]
    fn chart_via_gpu(
        &mut self,
        pw: u32,
        ph: u32,
        px: f64,
        py: f64,
        surface: &mut Surface,
        draw: impl FnOnce(&mut ChartFx),
    ) -> bool {
        if !self.charts_armed {
            return false;
        }
        if !self.charts_probed {
            self.charts_probed = true;
            self.charts = fresco_paint_gpu_kit::OffscreenGpu::new().ok();
        }
        let Some(gpu) = self.charts.as_mut() else {
            return false;
        };
        let mut rec = fresco_paint_gpu_kit::GpuPainter::new(0.25);
        let mut scratch = Surface::new(pw as usize, ph as usize).unwrap_or_default();
        {
            let mut fx = ChartFx::new(&mut scratch, &mut rec, 0.0);
            draw(&mut fx);
        }
        gpu.render_to_surface_default(rec.scene(), &mut scratch, [20, 22, 30, 255])
            .is_ok()
            && {
                Self::blit_panel(&scratch, surface, px, py);
                true
            }
    }

    /// The panel backdrop beneath a scene-path chart: the frame
    /// background plus the two title-strip fills, recorded at panel-
    /// local coordinates so the offscreen render reproduces exactly
    /// what the CPU composition paints beneath the chart.
    fn panel_backdrop(fx: &mut ChartFx, panel: Rect) {
        fx.painter.fill_rect(
            fx.surface,
            Rect::from_size(Vec2::ZERO, Vec2::new(panel.width(), panel.height())),
            &Paint::from(Solid::new([16, 18, 24, 255])),
        );
        fx.painter.fill_rect(
            fx.surface,
            Rect::from_size(Vec2::ZERO, Vec2::new(panel.width(), 16.0)),
            &Paint::from(Solid::new([40, 44, 54, 255])),
        );
        fx.painter.fill_rect(
            fx.surface,
            Rect::from_size(Vec2::new(3.0, 3.0), Vec2::new(panel.width() - 6.0, 10.0)),
            &Paint::from(Solid::new([200, 204, 214, 255])),
        );
    }

    /// Copy `src`'s pixels into `dst` at (px, py), clamped to both
    /// surfaces' bounds. Row-major RGBA8, deterministic memcpy.
    fn blit_panel(src: &Surface, dst: &mut Surface, px: f64, py: f64) {
        let (sw, sh) = {
            let r = src.rect();
            (
                usize::try_from(r.width() as u64).unwrap_or(0),
                usize::try_from(r.height() as u64).unwrap_or(0),
            )
        };
        let (dw, dh) = {
            let r = dst.rect();
            (
                usize::try_from(r.width() as u64).unwrap_or(0),
                usize::try_from(r.height() as u64).unwrap_or(0),
            )
        };
        let x0 = usize::try_from(px as i64).unwrap_or(0);
        let y0 = usize::try_from(py as i64).unwrap_or(0);
        if sw == 0 || sh == 0 {
            return;
        }
        let sdata = src.data();
        let ddata = dst.data_mut();
        let src_stride = sw * 4;
        let dst_stride = dw * 4;
        for row in 0..sh {
            let dy = y0 + row;
            if dy >= dh {
                break;
            }
            for col in 0..sw {
                let dx = x0 + col;
                if dx >= dw {
                    break;
                }
                let si = row * src_stride + col * 4;
                let di = dy * dst_stride + dx * 4;
                if let (Some(s), Some(d)) = (sdata.get(si..si + 4), ddata.get_mut(di..di + 4)) {
                    d.copy_from_slice(s);
                }
            }
        }
    }

    /// The CPU path: paint the composed workspace into a fresh
    /// surface when the frame signature changed, cache it, and
    /// return the bytes (None when skipped - the compositor holds
    /// the last frame).
    /// The S3 damage plan for a frame at `w` x `h`: the per-
    /// component signatures compare against the signatures of the
    /// CACHED frame for these dims (a missing cache entry means
    /// everything changed - a new window or a resize repaints
    /// fully), and every changed component invalidates its panel's
    /// rect (the dock invalidates all panels; any change invalidates
    /// the status bar, whose segments show the changed values). The
    /// tracker coalesces into a [`FramePlan`] (scene-kit REQ-S2):
    /// [`FramePlan::None`] when nothing changed, [`FramePlan::Full`]
    /// when the regions would cost more than the blit,
    /// [`FramePlan::Regions`] otherwise - the caller repaints each
    /// region's content into the cached previous frame (the
    /// strip_damage compositor model, byte-exact).
    ///
    /// Per window: N windows present one workspace state
    /// independently (A-02), each with its own damage.
    pub fn damage_plan(&mut self, w: u32, h: u32) -> (FramePlan, [u64; 6]) {
        let mut sigs = [0_u64; 5];
        sigs[0] = fnv64(&self.cursor.to_le_bytes());
        sigs[1] = fnv64(&self.feed.ticks().to_le_bytes());
        sigs[2] = fnv64(
            &u64::try_from(self.strategy_sessions())
                .unwrap_or(0)
                .to_le_bytes(),
        );
        let mut ticket_bytes = Vec::new();
        ticket_bytes.extend_from_slice(self.ticket.sym().as_bytes());
        ticket_bytes.push(0);
        ticket_bytes.extend_from_slice(self.ticket.qty().as_bytes());
        ticket_bytes.push(0);
        ticket_bytes.extend_from_slice(self.ticket.price().as_bytes());
        ticket_bytes.push(0);
        ticket_bytes.push(u8::from(self.ticket.is_sell()));
        ticket_bytes.push(self.ticket.error_code());
        ticket_bytes
            .extend_from_slice(&u64::try_from(self.orders.len()).unwrap_or(0).to_le_bytes());
        sigs[3] = fnv64(&ticket_bytes);
        sigs[4] = fnv64(self.dock.save().as_bytes());
        // The monitor panel rides the sessions (its rows stream with
        // the ticks): slot 5 mirrors slot 2.
        let mut comp = [0_u64; 6];
        comp[..5].copy_from_slice(&sigs);
        comp[5] = sigs[2];

        let panel_h = h.saturating_sub(22);
        let rects = dock_to_rects(&self.dock, w, panel_h);
        let rect_of = |id: usize| -> Rect {
            rects
                .iter()
                .find(|(pid, _)| *pid == id)
                .map(|(_, r)| *r)
                .unwrap_or(Rect {
                    x0: 0.0,
                    y0: 0.0,
                    x1: 0.0,
                    y1: 0.0,
                })
        };

        let panels = [
            (0, rect_of(REPLAY)),
            (1, rect_of(LADDER)),
            (2, rect_of(BLOTTER)),
            (3, rect_of(HEAT)),
            (4, rect_of(TICKET)),
            (5, rect_of(MONITOR)),
        ];
        let mut tracker = DamageTracker::new(8, 0.85);
        let cached = self.frames.get(&(w, h));
        let dbg = std::env::var_os("FRESCO_DAMAGE_DEBUG").is_some();
        // Panel -> component pairing (semantic): each panel is
        // damaged by exactly the component it renders. The ladder is
        // static (the tape does not mutate); the dock invalidates
        // every panel (a splitter move re-lays the geometry); any
        // component change redraws the status bar strip (its
        // segments show the changed values).
        const PANEL_COMPONENT: [(usize, usize); 6] = [
            (0, 0), // replay rides the cursor
            (1, 4), // ladder rides the dock geometry only
            (2, 1), // blotter rides the ticks
            (3, 2), // correlation rides the sessions
            (4, 3), // ticket rides the ticket state
            (5, 2), // monitor rides the sessions
        ];
        let changed = |panel_slot: usize| -> bool {
            let Some((_, comp_slot)) = PANEL_COMPONENT.get(panel_slot) else {
                return false;
            };
            match cached {
                // No cached frame at these dims: a new window paints
                // its full frame.
                None => true,
                Some(entry) => entry.comp_sigs.get(*comp_slot) != comp.get(*comp_slot),
            }
        };
        // The monitor rides the sessions (the strategy rows stream).
        if changed(5) {
            tracker.invalidate(rect_of(MONITOR));
        }
        // Any component change redraws the status bar strip: its
        // segments show the changed values.
        if (0..5).any(changed) {
            tracker.invalidate(Rect {
                x0: 0.0,
                y0: f64::from(panel_h),
                x1: f64::from(w),
                y1: f64::from(h),
            });
        }
        // The dock's geometry covers every panel.
        if changed(1) {
            for (_, rect) in &panels {
                tracker.invalidate(*rect);
            }
        }
        for (panel_slot, (_, rect)) in panels.iter().enumerate() {
            if panel_slot != 5 && changed(panel_slot) {
                tracker.invalidate(*rect);
            }
        }

        let viewport = Rect {
            x0: 0.0,
            y0: 0.0,
            x1: f64::from(w),
            y1: f64::from(h),
        };
        let plan = tracker.take_plan(viewport);
        if dbg {
            println!(
                "[damage] w {w} h {h} plan {plan:?} pending {}",
                tracker.pending()
            );
            println!("[damage] comp {comp:?}");
            println!("[damage] cache sigs {:?}", cached.map(|e| e.comp_sigs));
        }
        (plan, comp)
    }

    /// The S3/L1 damage regions of the last produced frame (render
    /// coordinates, pixel-aligned): the GPU upload path feeds these
    /// to `present_with_damage`. Empty after a Full repaint or a
    /// skipped frame.
    #[must_use]
    pub fn last_damage_regions(&self) -> Vec<(u32, u32, u32, u32)> {
        self.last_regions
            .as_ref()
            .map(|regions| {
                regions
                    .iter()
                    .map(|r| {
                        (
                            u32::try_from(r.x0 as i64).unwrap_or(0),
                            u32::try_from(r.y0 as i64).unwrap_or(0),
                            u32::try_from(r.width() as i64).unwrap_or(0),
                            u32::try_from(r.height() as i64).unwrap_or(0),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The CPU+GPU render entry: the S3 damage plan decides between
    /// skip (None returned - the compositor holds the last frame),
    /// the full repaint, and the region-composited repaint (the
    /// cached previous frame seeded, the full composition clipped to
    /// each damaged region). The returned bytes are the presented
    /// frame.
    pub fn render(&mut self, w: u32, h: u32) -> Option<&[u8]> {
        // S3: the damage plan drives the render. None - nothing
        // changed, skip (the compositor holds the last frame). Full -
        // repaint everything. Regions - repaint only the damaged
        // regions into the cached previous frame (the compositor
        // model, byte-exact per the strip_damage proof), then present
        // the whole cached frame.
        let (plan, comp_sigs) = self.damage_plan(w, h);
        let mut surface = Surface::new(w as usize, h as usize).unwrap_or_default();
        match plan {
            FramePlan::None => {
                self.skips += 1;
                return None;
            }
            FramePlan::Full => {
                let mut painter = Painter::default();
                self.paint_composition(&mut surface, &mut painter, w, h);
            }
            FramePlan::Regions(regions) => {
                // Seed with the cached previous frame: the undamaged
                // regions keep their bytes.
                if let Some(prev) = self.frames.get(&(w, h)) {
                    surface.data_mut().copy_from_slice(&prev.data);
                }
                let mut painter = Painter::default();
                for region in regions {
                    // Pixel-aligned clip (the strip_damage lesson).
                    let clip = Rect {
                        x0: region.x0.floor(),
                        y0: region.y0.floor(),
                        x1: region.x1.ceil(),
                        y1: region.y1.ceil(),
                    };
                    painter.push_clip(clip);
                    self.paint_composition(&mut surface, &mut painter, w, h);
                    painter.pop_clip();
                }
            }
        }
        if !self.frames.contains_key(&(w, h)) && self.frames.len() >= MAX_WINDOWS {
            self.frames.clear();
        }
        self.frames.insert(
            (w, h),
            FrameEntry {
                data: surface.data().to_vec(),
                comp_sigs,
            },
        );
        self.renders += 1;
        self.frames.get(&(w, h)).map(|e| e.data.as_slice())
    }
}
