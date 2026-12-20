//! Kestrel GUI: the estate's consumer application shell, bootstrapped
//! on the fresco UI stack.
//!
//! The integration milestone for the fresco roadmap: a product-facing
//! application hosting real widget-kit components (labels, buttons)
//! laid out by the flow engine, painted through paint-kit's raster,
//! with pacing evidence wired from frame one.
//!
//! M9 bootstrap scope: a static info panel (title, lines, a refresh
//! button) rendered into any paint-kit surface. Windowed shells
//! follow the fresco-game pattern.

pub mod app;

use audio_kit::{Envelope, Oscillator, SilentSink, WaveKind, render_clip};
use paint_kit::{Painter, Surface};
use widget_kit::{LogicalAt, Size2D, WidgetColors, WidgetKind, WidgetRef, WidgetTree, paint_tree};

/// The shell's click: a deterministic audio-kit clip played into the
/// SilentSink on kestrel's own button activations (the consumer
/// shell's audio hook - the same pattern fresco-game's Sfx uses).
struct Click {
    sink: SilentSink,
    clip: Vec<f32>,
}

impl Click {
    fn new() -> Self {
        let mut osc = Oscillator::new(WaveKind::Sine, 660.0);
        let mut env = Envelope::adsr(0.002, 0.04, 0.0, 0.02);
        let clip = render_clip(&mut osc, &mut env, 0.06, 8000);
        Click {
            sink: SilentSink::new(),
            clip,
        }
    }

    fn play(&mut self) {
        for frame in self.clip.chunks(1) {
            self.sink.write(frame);
        }
    }

    fn frames(&self) -> u64 {
        self.sink.frames_written()
    }

    fn len(&self) -> usize {
        self.clip.len()
    }
}

/// The kestrel panel: title, status lines, refresh button.
/// The session-feed row count: large enough that virtualization
/// matters (only a few rows are visible at once).
pub const FEED_ROWS: usize = 240;

/// The kestrel menu surface: labels, the action menu, and the
/// virtualized session feed over the fresco widget tree.
pub struct KestrelPanel {
    tree: WidgetTree,
    colors: WidgetColors,
    status_ref: WidgetRef,
    best_ref: WidgetRef,
    menu_ref: WidgetRef,
    feed_ref: WidgetRef,
    refreshes: u64,
    /// The displayed best score (read from fresco-game's persist dir).
    best: u64,
    click: Click,
    /// Play activation staged by `pointer_up`: the tree's action
    /// queue is drained there (the refresh handler), so `play_pressed`
    /// must consume a staging flag, not the spent queue.
    play_pending: bool,
    /// The open context menu (a popup Menu tree over the panel).
    popup: Option<WidgetTree>,
    /// The last laid-out viewport (the popup computes over it).
    popup_size: (f64, f64),
}

impl Default for KestrelPanel {
    fn default() -> Self {
        KestrelPanel::new()
    }
}

impl KestrelPanel {
    /// Build the panel.
    #[must_use]
    pub fn new() -> Self {
        let mut tree = WidgetTree::new();
        // Root: full-viewport panel; content inside an inset frame so
        // controls never touch the screen edge (same tracked finding
        // as the fresco-game menu).
        let root = tree.push(WidgetKind::Column { gap: 0.0 });
        let top = tree.push(WidgetKind::Row { gap: 0.0 });
        if let Some(w) = tree.widget_mut(top) {
            w.fixed_height = Some(24.0);
        }
        tree.add_child(root, top);
        let mid = tree.push(WidgetKind::Row { gap: 0.0 });
        tree.add_child(root, mid);
        let left = tree.push(WidgetKind::Row { gap: 0.0 });
        if let Some(w) = tree.widget_mut(left) {
            w.fixed_width = Some(18.0);
        }
        tree.add_child(mid, left);
        let content = tree.push(WidgetKind::Column { gap: 12.0 });
        tree.add_child(mid, content);
        let right = tree.push(WidgetKind::Row { gap: 0.0 });
        if let Some(w) = tree.widget_mut(right) {
            w.fixed_width = Some(18.0);
        }
        tree.add_child(mid, right);
        let bottom = tree.push(WidgetKind::Row { gap: 0.0 });
        if let Some(w) = tree.widget_mut(bottom) {
            w.fixed_height = Some(24.0);
        }
        tree.add_child(root, bottom);
        let title = tree.push(WidgetKind::Label {
            text: "kestrel".to_string(),
            px_size: 22.0,
        });
        tree.add_child(content, title);
        let status = tree.push(WidgetKind::Label {
            text: "panel ready".to_string(),
            px_size: 14.0,
        });
        tree.add_child(content, status);
        let best = tree.push(WidgetKind::Label {
            text: "best 0".to_string(),
            px_size: 14.0,
        });
        tree.add_child(content, best);
        let menu = tree.push(WidgetKind::Menu {
            items: vec!["Refresh".to_string(), "Play fresco game".to_string()],
            actions: vec![1, 2],
            selected: 0,
        });
        tree.add_child(content, menu);
        tree.set_tooltip(menu, "Up/Down moves; Enter or click activates");
        tree.set_tooltip(status, "live refresh count");
        tree.set_tooltip(best, "best score, persisted across runs");
        // The session feed: a virtualized ScrollPane (the S5
        // virtualization-lite consumer - the paint cost is bounded by
        // the visible band, not the FEED_ROWS count).
        let feed = tree.push(WidgetKind::ScrollPane { scroll_y: 0.0 });
        if let Some(w) = tree.widget_mut(feed) {
            w.fixed_height = Some(96.0);
        }
        tree.set_tooltip(feed, "session feed; wheel scrolls");
        let feed_rows = tree.push(WidgetKind::Column { gap: 0.0 });
        tree.add_child(feed, feed_rows);
        for i in 0..FEED_ROWS {
            let row = tree.push(WidgetKind::Label {
                text: format!("session {i:04}  open"),
                px_size: 12.0,
            });
            tree.add_child(feed_rows, row);
        }
        tree.add_child(content, feed);
        tree.focus_next();
        KestrelPanel {
            tree,
            colors: WidgetColors::default(),
            status_ref: status,
            best_ref: best,
            menu_ref: menu,
            feed_ref: feed,
            refreshes: 0,
            best: 0,
            click: Click::new(),
            play_pending: false,
            popup: None,
            popup_size: (0.0, 0.0),
        }
    }
    /// Lay out into the viewport (call on resize).
    pub fn resize(&mut self, width: usize, height: usize) {
        let w = f64::from(u32::try_from(width.max(1)).unwrap_or(1));
        let h = f64::from(u32::try_from(height.max(1)).unwrap_or(1));
        self.popup_size = (w, h);
        self.tree.compute(Size2D {
            width: w,
            height: h,
        });
        if let Some(popup) = &mut self.popup {
            popup.compute(Size2D {
                width: w,
                height: h,
            });
        }
    }

    /// Open the context menu at (x, y): a popup Menu tree painted
    /// over the panel (the S5 context-menu layer). Any pointer press
    /// closes it; a press on an item routes its action.
    pub fn show_context_menu(&mut self, x: f64, y: f64) {
        let (vw, vh) = if self.popup_size.0 > 0.0 {
            self.popup_size
        } else {
            (360.0, 740.0)
        };
        let mut popup = WidgetTree::new();
        let root = popup.push(WidgetKind::Column { gap: 0.0 });
        // Positioning uses empty fixed-size containers (the panel
        // frame pattern): Spacers are flex gaps, not padding.
        let top = popup.push(WidgetKind::Column { gap: 0.0 });
        if let Some(w) = popup.widget_mut(top) {
            w.fixed_height = Some(y.max(0.0));
        }
        popup.add_child(root, top);
        let row = popup.push(WidgetKind::Row { gap: 0.0 });
        popup.add_child(root, row);
        let left = popup.push(WidgetKind::Column { gap: 0.0 });
        if let Some(w) = popup.widget_mut(left) {
            w.fixed_width = Some(x.max(0.0));
        }
        popup.add_child(row, left);
        let menu = popup.push(WidgetKind::Menu {
            items: vec![
                "Refresh".to_string(),
                "Play fresco game".to_string(),
                "About kestrel".to_string(),
            ],
            actions: vec![1, 2, 3],
            selected: 0,
        });
        if let Some(w) = popup.widget_mut(menu) {
            w.fixed_width = Some(180.0);
            w.fixed_height = Some(72.0);
        }
        popup.add_child(row, menu);
        popup.focus_next();
        popup.compute(Size2D {
            width: vw,
            height: vh,
        });
        self.popup = Some(popup);
    }

    /// Close the context menu (no action).
    pub fn close_context_menu(&mut self) {
        self.popup = None;
    }

    /// Whether the context menu is open (oracle + routing use).
    #[must_use]
    pub const fn context_open(&self) -> bool {
        self.popup.is_some()
    }

    /// Pointer down (touch start / mouse press).
    pub fn pointer_down(&mut self, x: f64, y: f64) {
        if let Some(popup) = &mut self.popup {
            popup.pointer_down(LogicalAt { x, y });
            return;
        }
        self.tree.pointer_down(LogicalAt { x, y });
    }

    /// Pointer up: activates the pressed widget.
    pub fn pointer_up(&mut self, x: f64, y: f64) {
        if let Some(popup) = &mut self.popup {
            popup.pointer_up(LogicalAt { x, y });
            let actions = popup.take_actions();
            self.popup = None;
            self.handle_actions(&actions);
            return;
        }
        self.tree.pointer_up(LogicalAt { x, y });
        let actions = self.tree.take_actions();
        self.handle_actions(&actions);
    }

    /// Shared action handling (the main tree and the context menu
    /// drain into the same ids: 1 refresh, 2 play, 3 about).
    fn handle_actions(&mut self, actions: &[u32]) {
        if actions.contains(&1) {
            self.refreshes += 1;
            self.best = fresco_game::best_score();
            self.refresh_status();
            self.set_best(self.best);
            self.refresh_feed();
            self.click.play();
        }
        if actions.contains(&2) {
            self.play_pending = true;
            self.click.play();
        }
        if actions.contains(&3) {
            if let Some(w) = self.tree.widget_mut(self.status_ref)
                && let WidgetKind::Label { text, .. } = &mut w.kind
            {
                *text = "kestrel: the fresco widgets shell".to_string();
            }
            self.click.play();
        }
    }

    /// Regenerate the feed rows from the refresh count (each refresh
    /// re-stamps the sessions; the first row's text is the oracle).
    fn refresh_feed(&mut self) {
        let stamp = self.refreshes;
        let mut row_refs: Vec<WidgetRef> = Vec::new();
        if let Some(w) = self.tree.widget(self.feed_ref)
            && let WidgetKind::ScrollPane { .. } = w.kind
        {
            let _ = w;
        }
        // The feed rows are the content column's children; walk the
        // tree by index (the feed's subtree is contiguous from its
        // push order).
        for i in 0..FEED_ROWS {
            if let Some(w) = self.tree.widget(self.feed_row_ref(i)) {
                let _ = w;
                row_refs.push(self.feed_row_ref(i));
            }
        }
        for (i, r) in row_refs.into_iter().enumerate() {
            if let Some(w) = self.tree.widget_mut(r)
                && let WidgetKind::Label { text, .. } = &mut w.kind
            {
                *text = format!("session {i:04}  tick {stamp}");
            }
        }
    }

    /// A feed row's widget ref (the rows sit at a fixed offset after
    /// the feed's content column in push order).
    fn feed_row_ref(&self, index: usize) -> WidgetRef {
        // feed, feed_rows, then rows: base = the feed's child + 1.
        let feed_child = self
            .tree
            .children_of(self.feed_ref)
            .first()
            .copied()
            .unwrap_or(WidgetRef(0));
        WidgetRef(feed_child.0 + 1 + index)
    }

    /// The feed's first row text (oracle use).
    #[must_use]
    pub fn feed_first_row_text(&self) -> String {
        match self.tree.widget(self.feed_row_ref(0)).map(|w| &w.kind) {
            Some(WidgetKind::Label { text, .. }) => text.clone(),
            _ => String::new(),
        }
    }

    /// Scroll the feed directly (deterministic state setup).
    pub fn feed_scroll_to(&mut self, offset: f64) {
        self.tree.set_scroll(self.feed_ref, offset);
    }

    /// The feed's scroll offset (oracle use).
    #[must_use]
    pub fn feed_scroll_offset(&self) -> f64 {
        self.tree.scroll_offset(self.feed_ref)
    }

    /// Refresh the status label from live state.
    fn refresh_status(&mut self) {
        if let Some(w) = self.tree.widget_mut(self.status_ref)
            && let WidgetKind::Label { text, .. } = &mut w.kind
        {
            *text = format!("panel ready  refreshes {}", self.refreshes);
        }
    }

    /// The status label's text (oracle use).
    #[must_use]
    pub fn status_text(&self) -> String {
        match self.tree.widget(self.status_ref) {
            Some(w) => match &w.kind {
                WidgetKind::Label { text, .. } => text.clone(),
                _ => String::new(),
            },
            None => String::new(),
        }
    }

    /// Refresh count (oracle use).
    #[must_use]
    pub const fn refreshes(&self) -> u64 {
        self.refreshes
    }

    /// IME preedit: sets the composition string on the focused text
    /// field (each event carries the full composition).
    pub fn ime_preedit(&mut self, text: &str) {
        self.tree.ime_preedit(text);
    }

    /// IME commit: inserts the committed text at the caret and
    /// clears the composition.
    pub fn ime_commit(&mut self, text: &str) {
        self.tree.ime_commit(text);
    }

    /// IME cancel: discards the composition.
    pub fn ime_cancel(&mut self) {
        self.tree.ime_cancel();
    }

    /// Whether the Play button activated since the last call.
    ///
    /// Consumes the staging flag `pointer_up` set: the tree's action
    /// queue is drained during `pointer_up` (the refresh handler
    /// lives there), so reading the queue here saw it already spent
    /// and the Play button could never activate.
    pub fn play_pressed(&mut self) -> bool {
        std::mem::take(&mut self.play_pending)
    }

    /// Set the displayed best score (the shell reads it from the
    /// game's persist dir and pushes it here).
    pub fn set_best(&mut self, best: u64) {
        self.best = best;
        if let Some(w) = self.tree.widget_mut(self.best_ref)
            && let WidgetKind::Label { text, .. } = &mut w.kind
        {
            *text = format!("best {best}");
        }
    }

    /// The best label's text (oracle use).
    #[must_use]
    pub fn best_text(&self) -> String {
        match self.tree.widget(self.best_ref) {
            Some(w) => match &w.kind {
                WidgetKind::Label { text, .. } => text.clone(),
                _ => String::new(),
            },
            None => String::new(),
        }
    }

    /// Click frames written to the sink (oracle use).
    #[must_use]
    pub fn click_frames(&self) -> u64 {
        self.click.frames()
    }

    /// The click clip's length in samples (oracle use).
    #[must_use]
    pub fn click_clip_len(&self) -> usize {
        self.click.len()
    }

    /// The menu's laid-out rect (oracle + routing use).
    #[must_use]
    pub fn menu_rect(&self) -> Option<(f64, f64, f64, f64)> {
        let w = self.tree.widget(self.menu_ref)?;
        Some((w.rect.x, w.rect.y, w.rect.width, w.rect.height))
    }

    /// A menu item's laid-out row rect (the chrome's geometry:
    /// full-width rows at MENU_ROW_H from the menu's top).
    #[must_use]
    pub fn menu_item_rect(&self, index: usize) -> Option<(f64, f64, f64, f64)> {
        let (mx, my, mw, _mh) = self.menu_rect()?;
        let y = my + index as f64 * widget_kit::MENU_ROW_H;
        Some((mx, y, mw, widget_kit::MENU_ROW_H))
    }

    /// The Play control's laid-out rect (oracle + routing use).
    ///
    /// Compatibility accessor: the Button pair became the menu; this
    /// is the Play row's rect (`menu_item_rect(1)`).
    #[must_use]
    pub fn play_rect(&self) -> Option<(f64, f64, f64, f64)> {
        self.menu_item_rect(1)
    }

    /// The Refresh control's laid-out rect (oracle use).
    ///
    /// Compatibility accessor: the Button pair became the menu; this
    /// is the Refresh row's rect (`menu_item_rect(0)`).
    #[must_use]
    pub fn refresh_rect(&self) -> Option<(f64, f64, f64, f64)> {
        self.menu_item_rect(0)
    }

    /// Keyboard navigation passthrough (the menu is focused at
    /// build, so Up/Down step its selection).
    pub fn key_nav(&mut self, key: widget_kit::NavKey) {
        if let Some(popup) = &mut self.popup {
            popup.key_nav(key);
            return;
        }
        self.tree.key_nav(key);
    }

    /// The menu's selected item label (oracle use).
    #[must_use]
    pub fn menu_selected_item(&self) -> Option<String> {
        self.tree.selected_menu_item(self.menu_ref)
    }

    /// Paint the panel.
    pub fn paint(&mut self, surface: &mut Surface, painter: &mut Painter) {
        paint_tree(&self.tree, surface, painter, &self.colors);
        // The context menu paints over the panel (topmost).
        if let Some(popup) = &mut self.popup {
            paint_tree(popup, surface, painter, &self.colors);
        }
    }

    /// The tooltip overlay pass (REQ-W6): resolve the hint under
    /// `cursor` and draw the box near it, topmost. Called after
    /// `paint` by the shell when the tracked cursor is over the
    /// panel.
    pub fn paint_tooltip(
        &mut self,
        surface: &mut Surface,
        painter: &mut Painter,
        cursor: widget_kit::LogicalAt,
    ) {
        let Some(text) = self.tree.tooltip_at(cursor) else {
            return;
        };
        // The box sits below-right of the cursor, clamped into the
        // surface so near-edge hints stay readable.
        let (w, h) = (surface.width(), surface.height());
        let bw = (text.len() as f64 * 7.0 + 16.0).min(w as f64 - 4.0);
        let bh = 22.0;
        let bx = (cursor.x + 10.0).min(w as f64 - bw - 2.0).max(2.0);
        let by = (cursor.y + 16.0).min(h as f64 - bh - 2.0).max(2.0);
        use widget_kit::render::WidgetRenderer;
        let mut dl = widget_kit::DrawListPainter {
            surface,
            painter,
            colors: self.colors,
        };
        dl.tooltip_box(
            widget_kit::Rect2D {
                x: bx,
                y: by,
                width: bw,
                height: bh,
            },
            &text,
            &self.colors,
        );
    }
}

#[cfg(test)]
#[allow(clippy::indexing_slicing)]
mod tests {
    use super::*;

    /// Oracle: the panel paints deterministically.
    #[test]
    fn panel_paints_deterministically() {
        let paint = || {
            let mut panel = KestrelPanel::new();
            panel.resize(360, 740);
            let mut surface = Surface::new(360, 740).unwrap_or_default();
            let mut painter = Painter::default();
            panel.paint(&mut surface, &mut painter);
            surface.data().to_vec()
        };
        assert_eq!(paint(), paint(), "panel bytes must be deterministic");
    }

    /// Oracle: the refresh button increments the counter and updates
    /// the status label.
    #[test]
    fn refresh_button_updates_status() {
        let mut panel = KestrelPanel::new();
        panel.resize(360, 740);
        // Press + release on the selected (first) item's row center.
        let Some((bx, by, bw, bh)) = panel.menu_item_rect(0) else {
            return;
        };
        panel.pointer_down(bx + bw * 0.5, by + bh * 0.5);
        panel.pointer_up(bx + bw * 0.5, by + bh * 0.5);
        assert_eq!(panel.refreshes(), 1, "first refresh");
        assert!(
            panel.status_text().contains("refreshes 1"),
            "status reflects refreshes: {:?}",
            panel.status_text()
        );
    }

    /// Oracle: status starts at zero refreshes.
    #[test]
    fn status_starts_ready() {
        let panel = KestrelPanel::new();
        assert_eq!(panel.status_text(), "panel ready");
        assert_eq!(panel.refreshes(), 0);
    }

    /// Oracle: set_best updates the best label.
    #[test]
    fn set_best_updates_label() {
        let mut panel = KestrelPanel::new();
        assert_eq!(panel.best_text(), "best 0");
        panel.set_best(42);
        assert_eq!(panel.best_text(), "best 42");
    }

    /// Oracle: kestrel's own button activations feed the click into
    /// the sink - one activation writes exactly one clip.
    #[test]
    fn button_click_feeds_sink() {
        let mut panel = KestrelPanel::new();
        panel.resize(360, 740);
        let before = panel.click_frames();
        let Some((bx, by, bw, bh)) = panel.menu_item_rect(0) else {
            return;
        };
        panel.pointer_down(bx + bw * 0.5, by + bh * 0.5);
        panel.pointer_up(bx + bw * 0.5, by + bh * 0.5);
        assert_eq!(
            panel.click_frames(),
            before + panel.click_clip_len() as u64,
            "refresh writes one click"
        );
        // Down moves the selection to the Play item; the click
        // activates the selected item.
        panel.key_nav(widget_kit::NavKey::Down);
        assert_eq!(
            panel.menu_selected_item().as_deref(),
            Some("Play fresco game"),
            "Down selects the second item"
        );
        let Some((px, py, pw, ph)) = panel.menu_item_rect(1) else {
            return;
        };
        panel.pointer_down(px + pw * 0.5, py + ph * 0.5);
        panel.pointer_up(px + pw * 0.5, py + ph * 0.5);
        assert!(panel.play_pressed(), "play activated");
        assert_eq!(
            panel.click_frames(),
            before + 2 * panel.click_clip_len() as u64,
            "play writes the second click"
        );
    }

    /// Oracle (S5 context menus): right-click opens the popup (it
    /// paints new pixels and context_open reports it), a click on an
    /// item fires its action AND closes, and the main-tree buttons
    /// keep working after close.
    #[test]
    fn context_menu_opens_activates_and_closes() {
        let mut panel = KestrelPanel::new();
        panel.resize(360, 740);
        let closed_paint = {
            let mut surface = Surface::new(360, 740).unwrap_or_default();
            let mut painter = Painter::default();
            panel.paint(&mut surface, &mut painter);
            surface.data().to_vec()
        };
        panel.show_context_menu(120.0, 220.0);
        assert!(panel.context_open());
        let open_paint = {
            let mut surface = Surface::new(360, 740).unwrap_or_default();
            let mut painter = Painter::default();
            panel.paint(&mut surface, &mut painter);
            surface.data().to_vec()
        };
        assert_ne!(open_paint, closed_paint, "the popup paints new pixels");
        // Keyboard inside the popup: Down steps the popup's own
        // selection (the main tree's menu selection is untouched).
        panel.key_nav(widget_kit::NavKey::Down);
        panel.key_nav(widget_kit::NavKey::Down);
        assert_eq!(
            panel.menu_selected_item().as_deref(),
            Some("Refresh"),
            "the main menu selection is untouched by popup navigation"
        );
        // A click outside the popup rows just closes it.
        panel.pointer_down(10.0, 700.0);
        panel.pointer_up(10.0, 700.0);
        assert!(!panel.context_open(), "outside click closes");
        assert_eq!(panel.refreshes(), 0, "no action from a close click");
        // Re-open and activate the Refresh item (its row center).
        panel.show_context_menu(120.0, 220.0);
        let Some((rx, ry, _rw, rh)) = panel.menu_item_rect(0) else {
            return;
        };
        let _ = (rx, ry);
        panel.pointer_down(120.0 + 40.0, 220.0 + rh * 0.5);
        panel.pointer_up(120.0 + 40.0, 220.0 + rh * 0.5);
        assert!(!panel.context_open(), "activation closes the popup");
        assert_eq!(panel.refreshes(), 1, "the item action routed");
    }

    /// Oracle (S5 virtualized feeds): the feed scrolls (the offset
    /// moves and the pixels change), paints deterministically, and a
    /// refresh re-stamps the rows.
    #[test]
    fn feed_scrolls_deterministically_and_refresh_restamps() {
        let mut panel = KestrelPanel::new();
        panel.resize(360, 740);
        assert!(
            panel.feed_first_row_text().contains("open"),
            "fresh rows say open: {:?}",
            panel.feed_first_row_text()
        );
        fn paint(panel: &mut KestrelPanel) -> Vec<u8> {
            let mut surface = Surface::new(360, 740).unwrap_or_default();
            let mut painter = Painter::default();
            panel.paint(&mut surface, &mut painter);
            surface.data().to_vec()
        }
        let at_top = paint(&mut panel);
        panel.feed_scroll_to(240.0);
        assert!((panel.feed_scroll_offset() - 240.0).abs() < 1e-9);
        let scrolled = paint(&mut panel);
        assert_ne!(scrolled, at_top, "the scroll reaches the pixels");
        // Deterministic: the same state paints identical bytes.
        let scrolled_again = paint(&mut panel);
        assert_eq!(scrolled, scrolled_again);
        // A refresh (the action id) re-stamps the first row.
        panel.handle_actions(&[1]);
        assert!(
            panel.feed_first_row_text().contains("tick 1"),
            "refresh re-stamps: {:?}",
            panel.feed_first_row_text()
        );
    }

    /// Oracle (S11, startup budget): panel construction plus the
    /// first paint stays under the pinned ceiling. Timing gates are
    /// machine-calibrated: the test skips (marked) under system load -
    /// a contaminated measurement is not evidence.
    #[test]
    fn startup_budget() {
        let load = std::fs::read_to_string("/proc/loadavg")
            .ok()
            .and_then(|s| {
                s.split_whitespace()
                    .next()
                    .and_then(|f| f.parse::<f64>().ok())
            })
            .unwrap_or(0.0);
        let nproc = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
        if load >= nproc as f64 {
            eprintln!("skip: startup gate under load (1m {load:.2} >= nproc {nproc})");
            return;
        }
        // Cold sequence: build, lay out, first paint.
        let start = std::time::Instant::now();
        let mut panel = KestrelPanel::new();
        panel.resize(360, 740);
        let mut surface = Surface::new(360, 740).unwrap_or_default();
        let mut painter = Painter::default();
        panel.paint(&mut surface, &mut painter);
        let elapsed_us = start.elapsed().as_micros();
        if std::env::var_os("STARTUP_DEBUG").is_some() {
            eprintln!("startup: {elapsed_us} us");
        }
        // Pinned ceiling (generous: a debug build on a loaded box is
        // still far under it; a real regression - e.g. shaping every
        // feed row at startup - is not).
        assert!(
            elapsed_us < 100_000,
            "startup took {elapsed_us} us (cap 100000): the first paint must not shape the whole feed"
        );
    }
}
