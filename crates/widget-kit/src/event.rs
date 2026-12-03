//! Text-free editing and navigation keys for widget focus and caret
//! movement. Defined here (widget-kit) rather than re-exported from
//! window-kit: widget-kit sits below windowing in the layering, and a
//! normal dependency back up would close a package cycle with
//! window-kit's dev-dependency on this crate.

/// Text-free editing and navigation keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavKey {
    /// Delete the cluster before the caret.
    Backspace,
    /// Delete the cluster after the caret.
    Delete,
    /// Caret one cluster left.
    Left,
    /// Caret one cluster right.
    Right,
    /// Caret to the start.
    Home,
    /// Caret to the end.
    End,
    /// Focus the next focusable widget.
    Tab,
    /// Focus the previous focusable widget.
    BackTab,
    /// Selection one row up.
    Up,
    /// Selection one row down.
    Down,
}
