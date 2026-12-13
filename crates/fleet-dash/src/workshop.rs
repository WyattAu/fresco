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
use paint_kit::{Paint, Painter, Rect, Solid, Surface, Vec2};
use tape_kit::Rng;
use widget_kit::DrawListPainter;
use widget_kit::Rect2D;
use widget_kit::form::{OrderTicket, TicketKey, TicketOrder};
use widget_kit::render::{WidgetColors, WidgetRenderer};

/// The panel rects for a workspace of `w` x `h`: (replay, ladder,
/// blotter, heatmap, ticket). Three columns: the left column stacks
/// the ladder and blotter, the middle column stacks the replay and
/// the correlation heatmap, the right column is the order ticket
/// (the classic trading-workstation ticket rail).
#[must_use]
pub fn panel_rects(w: u32, h: u32) -> (Rect, Rect, Rect, Rect, Rect, Rect) {
    let wf = f64::from(w);
    let hf = f64::from(h);
    let pad = 4.0;
    let gap = 4.0;
    let usable_w = wf - pad * 2.0 - gap * 2.0;
    let ticket_w = usable_w * 0.22;
    let mid_w = (usable_w - ticket_w) * 0.55;
    let left_w = usable_w - ticket_w - mid_w;
    let row_h = (hf - pad * 2.0 - gap) * 0.5;
    let lx = pad;
    let mx = pad + left_w + gap;
    let tx = mx + mid_w + gap;
    let ty = pad;
    let by = pad + row_h + gap;
    // The right rail: the ticket above, the A-04 strategy monitor
    // below, split at 60/40 of the rail height.
    let rail_h = hf - pad * 2.0;
    let ticket_h = rail_h * 0.6;
    let mon_y = ty + ticket_h + gap;
    let mon_h = rail_h - ticket_h - gap;
    (
        // Replay: middle, top.
        Rect {
            x0: mx,
            y0: ty,
            x1: mx + mid_w,
            y1: ty + row_h,
        },
        // Ladder: left, top.
        Rect {
            x0: lx,
            y0: ty,
            x1: lx + left_w,
            y1: ty + row_h,
        },
        // Blotter: left, bottom.
        Rect {
            x0: lx,
            y0: by,
            x1: lx + left_w,
            y1: by + row_h,
        },
        // Heatmap: middle, bottom.
        Rect {
            x0: mx,
            y0: by,
            x1: mx + mid_w,
            y1: by + row_h,
        },
        // Ticket: the right rail, top 60 percent.
        Rect {
            x0: tx,
            y0: ty,
            x1: tx + ticket_w,
            y1: ty + ticket_h,
        },
        // Strategy monitor: the right rail, bottom 40 percent.
        Rect {
            x0: tx,
            y0: mon_y,
            x1: tx + ticket_w,
            y1: mon_y + mon_h,
        },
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
    cursor: usize,
    last_sig: u64,
    last_dims: (u32, u32),
    last_frame: Option<Vec<u8>>,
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
            ticket: OrderTicket::new("BTC"),
            orders: Vec::new(),
            cursor: 0,
            last_sig: 0,
            last_dims: (0, 0),
            last_frame: None,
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
    pub fn render(&mut self, w: u32, h: u32) -> Option<&[u8]> {
        // Signature: cursor + tick counter + session count + the
        // ticket state (fields, side, order log length) + dims. The
        // ticket is part of the visible surface - a ticket edit that
        // misses the signature goes stale (the oracle caught exactly
        // that).
        let mut sig_bytes = Vec::new();
        sig_bytes.extend_from_slice(&self.cursor.to_le_bytes());
        sig_bytes.extend_from_slice(&self.feed.ticks().to_le_bytes());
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
        sig_bytes.extend_from_slice(&w.to_le_bytes());
        sig_bytes.extend_from_slice(&h.to_le_bytes());
        let sig = fnv64(&sig_bytes);
        if sig == self.last_sig && self.last_dims == (w, h) && self.last_frame.is_some() {
            self.skips += 1;
            return None;
        }
        // The status bar reserves the bottom 22px; panels sit above it.
        let bar_h = 22.0_f64;
        let panel_h = h.saturating_sub(22);
        let (replay_r, ladder_r, blotter_r, heat_r, ticket_r, monitor_r) = panel_rects(w, panel_h);
        let bar_rect = Rect2D {
            x: 0.0,
            y: f64::from(panel_h),
            width: f64::from(w),
            height: bar_h,
        };
        let title_h = 16.0_f64;
        let mut surface = Surface::new(w as usize, h as usize).unwrap_or_default();
        let mut painter = Painter::default();
        painter.fill_rect(
            &mut surface,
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
                &mut surface,
                Rect::from_size(Vec2::new(r.x0, r.y0), Vec2::new(r.width(), title_h)),
                &Paint::from(Solid::new([40, 44, 54, 255])),
            );
            painter.fill_rect(
                &mut surface,
                Rect::from_size(
                    Vec2::new(r.x0 + 3.0, r.y0 + 3.0),
                    Vec2::new(r.width() - 6.0, title_h - 6.0),
                ),
                &Paint::from(Solid::new([200, 204, 214, 255])),
            );
            let _ = name;
        }
        // Replay chart at the cursor.
        let frame = replay(&self.tape, self.cursor);
        {
            let mut fx = ChartFx::new(&mut surface, &mut painter, 0.0);
            let equity = fresco_charts::EquityChart::new(frame.equity.clone());
            equity.draw(&mut fx, replay_r);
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
        {
            let mut fx = ChartFx::new(&mut surface, &mut painter, 0.0);
            ladder.draw(&mut fx, ladder_r);
        }
        // Blotter table (windowed).
        {
            let mut dl = DrawListPainter {
                surface: &mut surface,
                painter: &mut painter,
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
        {
            let mut fx = ChartFx::new(&mut surface, &mut painter, 0.0);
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
        // The order ticket (D-03): the right rail, top 60 percent.
        {
            let mut dl = DrawListPainter {
                surface: &mut surface,
                painter: &mut painter,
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
                surface: &mut surface,
                painter: &mut painter,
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
            surface: &mut surface,
            painter: &mut painter,
            colors: WidgetColors::default(),
        };
        draw_status_bar(&mut dl, bar_rect, &segments, &WidgetColors::default());
        self.last_frame = Some(surface.data().to_vec());
        self.last_sig = sig;
        self.last_dims = (w, h);
        self.renders += 1;
        self.last_frame.as_deref()
    }
}
