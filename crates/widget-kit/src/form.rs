//! D-03: the order-ticket form. A deterministic input state machine:
//! a typed key sequence in, form state out, validated submit, and a
//! draw through `&mut dyn WidgetRenderer` (either backend, same
//! pixels). No winit dependency - the shell maps real keys onto
//! [`TicketKey`] and calls [`OrderTicket::handle`].

use crate::render::{WidgetColors, WidgetRenderer};
use crate::{Rect2D, Size2D};

/// Keys the ticket responds to. The shell maps platform events onto
/// these; tests drive them directly (deterministic).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TicketKey {
    /// A character typed into the focused field.
    Char(char),
    /// Delete the last character of the focused field.
    Backspace,
    /// Move focus to the next field.
    NextField,
    /// Flip the order side.
    ToggleSide,
    /// Attempt validation + submit.
    Submit,
}

/// The order side.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    /// Buy.
    Buy,
    /// Sell.
    Sell,
}

/// A validated order.
#[derive(Debug, Clone, PartialEq)]
pub struct TicketOrder {
    /// Instrument symbol.
    pub sym: String,
    /// Quantity (whole units).
    pub qty: u64,
    /// Limit price.
    pub price: f64,
    /// Order side.
    pub side: Side,
}

/// Validation failures, one per field rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TicketError {
    /// The symbol is empty.
    EmptySym,
    /// The quantity is not a positive integer.
    BadQty,
    /// The price is not a positive number.
    BadPrice,
}

impl std::fmt::Display for TicketError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TicketError::EmptySym => write!(f, "symbol required"),
            TicketError::BadQty => write!(f, "quantity must be a positive integer"),
            TicketError::BadPrice => write!(f, "price must be a positive number"),
        }
    }
}

impl std::error::Error for TicketError {}

/// The focused field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Focus {
    Sym,
    Qty,
    Price,
}

/// The order-ticket form state machine.
#[derive(Debug, Clone)]
pub struct OrderTicket {
    sym: String,
    qty: String,
    price: String,
    focus: Focus,
    side: Side,
    /// Set when a Submit was attempted while invalid (the error line
    /// renders until the next edit).
    submit_error: Option<TicketError>,
}

impl OrderTicket {
    /// A ticket prefilled with `sym`, empty qty/price, Buy side.
    #[must_use]
    pub fn new(sym: &str) -> Self {
        Self {
            sym: sym.to_string(),
            qty: String::new(),
            price: String::new(),
            focus: Focus::Qty,
            side: Side::Buy,
            submit_error: None,
        }
    }

    /// Handle one key. Returns true when the form state changed
    /// (the caller re-renders; false = skip).
    pub fn handle(&mut self, key: TicketKey) -> bool {
        match key {
            TicketKey::Char(c) => {
                self.submit_error = None;
                let slot = match self.focus {
                    Focus::Sym => &mut self.sym,
                    Focus::Qty => &mut self.qty,
                    Focus::Price => &mut self.price,
                };
                slot.push(c);
                true
            }
            TicketKey::Backspace => {
                self.submit_error = None;
                let slot = match self.focus {
                    Focus::Sym => &mut self.sym,
                    Focus::Qty => &mut self.qty,
                    Focus::Price => &mut self.price,
                };
                slot.pop().is_some()
            }
            TicketKey::NextField => {
                self.focus = match self.focus {
                    Focus::Sym => Focus::Qty,
                    Focus::Qty => Focus::Price,
                    Focus::Price => Focus::Sym,
                };
                true
            }
            TicketKey::ToggleSide => {
                self.side = match self.side {
                    Side::Buy => Side::Sell,
                    Side::Sell => Side::Buy,
                };
                true
            }
            TicketKey::Submit => {
                self.submit_error = Some(match self.validate() {
                    Ok(_) => return false, // valid: the caller submits and closes
                    Err(e) => e,
                });
                true
            }
        }
    }

    /// Validate the fields.
    ///
    /// # Errors
    /// [`TicketError::EmptySym`], [`TicketError::BadQty`], or
    /// [`TicketError::BadPrice`] per the failing rule.
    pub fn validate(&self) -> Result<TicketOrder, TicketError> {
        if self.sym.is_empty() {
            return Err(TicketError::EmptySym);
        }
        let qty: u64 = self.qty.parse().map_err(|_| TicketError::BadQty)?;
        if qty == 0 {
            return Err(TicketError::BadQty);
        }
        let price: f64 = self.price.parse().map_err(|_| TicketError::BadPrice)?;
        if !(price.is_finite() && price > 0.0) {
            return Err(TicketError::BadPrice);
        }
        Ok(TicketOrder {
            sym: self.sym.clone(),
            qty,
            price,
            side: self.side,
        })
    }

    /// The order side.
    #[must_use]
    pub const fn side(&self) -> Side {
        self.side
    }

    /// Whether the side is Sell.
    #[must_use]
    pub fn is_sell(&self) -> bool {
        self.side == Side::Sell
    }

    /// The symbol field.
    #[must_use]
    pub fn sym(&self) -> &str {
        &self.sym
    }

    /// The quantity field.
    #[must_use]
    pub fn qty(&self) -> &str {
        &self.qty
    }

    /// The price field.
    #[must_use]
    pub fn price(&self) -> &str {
        &self.price
    }

    /// The pending validation error (None while the fields are clean
    /// or the last submit was valid).
    #[must_use]
    pub const fn submit_error(&self) -> Option<TicketError> {
        self.submit_error
    }

    /// A compact code for the pending error (0 none, 1 empty sym,
    /// 2 bad qty, 3 bad price) - for signature hashing.
    #[must_use]
    pub const fn error_code(&self) -> u8 {
        match self.submit_error {
            None => 0,
            Some(TicketError::EmptySym) => 1,
            Some(TicketError::BadQty) => 2,
            Some(TicketError::BadPrice) => 3,
        }
    }

    /// Draw into `rect` through the dyn renderer: title, three
    /// labeled field rows, the Buy/Sell buttons, the Submit button,
    /// and the error line when a submit was attempted while invalid.
    pub fn draw(&self, renderer: &mut dyn WidgetRenderer, rect: Rect2D, colors: &WidgetColors) {
        if rect.width <= 0.0 || rect.height <= 0.0 {
            return;
        }
        renderer.panel(rect, colors.surface);
        let row_h = 22.0_f64;
        let label_w = 52.0;
        let mut y = rect.y + 6.0;
        // Title.
        renderer.label_text(
            Rect2D {
                x: rect.x + 6.0,
                y,
                width: rect.width - 12.0,
                height: row_h,
            },
            "ORDER TICKET",
            14.0,
            colors.text,
        );
        y += row_h;
        // Field rows: label + focused-highlighted box + text.
        let rows: [(&str, Focus, &String); 3] = [
            ("SYM", Focus::Sym, &self.sym),
            ("QTY", Focus::Qty, &self.qty),
            ("PRICE", Focus::Price, &self.price),
        ];
        for (label, focus, text) in rows {
            let focused = self.focus == focus;
            let row = Rect2D {
                x: rect.x + 6.0,
                y,
                width: rect.width - 12.0,
                height: row_h,
            };
            renderer.label_text(
                Rect2D {
                    x: row.x,
                    y: y + 3.0,
                    width: label_w,
                    height: row_h - 4.0,
                },
                label,
                12.0,
                colors.text,
            );
            let box_color = if focused {
                colors.focus_ring
            } else {
                colors.button
            };
            renderer.label_box(
                Rect2D {
                    x: row.x + label_w,
                    y,
                    width: row.width - label_w,
                    height: row_h,
                },
                box_color,
            );
            renderer.label_text(
                Rect2D {
                    x: row.x + label_w + 4.0,
                    y: y + 3.0,
                    width: row.width - label_w - 8.0,
                    height: row_h - 4.0,
                },
                text,
                13.0,
                colors.text,
            );
            y += row_h;
        }
        // Buy / Sell buttons.
        let btn_w = (rect.width - 24.0) * 0.5;
        let buy_color = if self.side == Side::Buy {
            [80, 200, 120, 255]
        } else {
            colors.button
        };
        let sell_color = if self.side == Side::Sell {
            [220, 80, 80, 255]
        } else {
            colors.button
        };
        renderer.label_box(
            Rect2D {
                x: rect.x + 6.0,
                y,
                width: btn_w,
                height: row_h,
            },
            buy_color,
        );
        renderer.label_text(
            Rect2D {
                x: rect.x + 6.0,
                y: y + 3.0,
                width: btn_w,
                height: row_h - 4.0,
            },
            "BUY",
            13.0,
            colors.text,
        );
        renderer.label_box(
            Rect2D {
                x: rect.x + 10.0 + btn_w,
                y,
                width: btn_w,
                height: row_h,
            },
            sell_color,
        );
        renderer.label_text(
            Rect2D {
                x: rect.x + 10.0 + btn_w,
                y: y + 3.0,
                width: btn_w,
                height: row_h - 4.0,
            },
            "SELL",
            13.0,
            colors.text,
        );
        y += row_h;
        // Submit: green when valid, dim when not.
        let (submit_color, submit_label) = if self.submit_error.is_none() && self.validate().is_ok()
        {
            (colors.focus_ring, "SUBMIT")
        } else {
            (colors.button, "SUBMIT (invalid)")
        };
        renderer.label_box(
            Rect2D {
                x: rect.x + 6.0,
                y,
                width: rect.width - 12.0,
                height: row_h,
            },
            submit_color,
        );
        renderer.label_text(
            Rect2D {
                x: rect.x + 10.0,
                y: y + 3.0,
                width: rect.width - 20.0,
                height: row_h - 4.0,
            },
            submit_label,
            13.0,
            colors.text,
        );
        y += row_h;
        // Error line after an invalid submit attempt.
        if let Some(err) = self.submit_error {
            renderer.label_text(
                Rect2D {
                    x: rect.x + 6.0,
                    y,
                    width: rect.width - 12.0,
                    height: row_h,
                },
                &err.to_string(),
                12.0,
                [220, 90, 70, 255],
            );
        }
    }

    /// The minimal viewport that fits the ticket.
    #[must_use]
    pub const fn viewport() -> Size2D {
        Size2D {
            width: 300.0,
            height: 190.0,
        }
    }
}
