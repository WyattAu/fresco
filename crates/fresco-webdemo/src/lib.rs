//! WEB-1 runtime demo (unpublished): renders the widget panel into a
//! static frame buffer and exposes raw-ABI accessors so a JS page
//! can instantiate the module with zero glue tooling, read the
//! pixels straight out of linear memory, and hash them. The hash the
//! wasm side computes should equal the native FNV over the same
//! render - cross-platform byte-exactness is the claim under test.
//!
//! Single-threaded, single-frame, no randomness: the render is a
//! pure function, so the hash is a deterministic constant.

use std::sync::Mutex;

use paint_kit::{Painter, Surface};
use widget_kit::{Size2D, WidgetColors, WidgetKind, WidgetTree, paint_tree};

const WIDTH: usize = 240;
const HEIGHT: usize = 140;

static FRAME: Mutex<Vec<u8>> = Mutex::new(Vec::new());
static KEY: Mutex<u64> = Mutex::new(0);

fn build_tree() -> WidgetTree {
    let mut tree = WidgetTree::new();
    let root = tree.push(WidgetKind::Column { gap: 8.0 });
    let title = tree.push(WidgetKind::Label {
        text: "fresco on wasm".to_string(),
        px_size: 16.0,
    });
    tree.add_child(root, title);
    let button = tree.push(WidgetKind::Button {
        label: "Render".to_string(),
        action: 1,
    });
    tree.add_child(root, button);
    let checkbox = tree.push(WidgetKind::Checkbox {
        label: "web".to_string(),
        checked: true,
    });
    tree.add_child(root, checkbox);
    let field = tree.push(WidgetKind::TextField {
        placeholder: "ime ready".to_string(),
        field: ui_text_edit::TextField::new(ui_text_edit::StringBuffer::new()),
    });
    tree.add_child(root, field);
    tree
}

fn render_frame() -> Vec<u8> {
    let mut tree = build_tree();
    tree.compute(Size2D {
        width: f64::from(WIDTH as u32),
        height: f64::from(HEIGHT as u32),
    });
    let mut surface = Surface::new(WIDTH, HEIGHT).unwrap_or_default();
    surface.fill_solid([16, 18, 26, 255]);
    let mut painter = Painter::default();
    paint_tree(&tree, &mut surface, &mut painter, &WidgetColors::default());
    surface.data().to_vec()
}

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

/// Render the panel into the static frame buffer and record the FNV
/// key. Returns the key so JS can display it.
#[unsafe(no_mangle)]
pub extern "C" fn fresco_webdemo_render() -> u64 {
    let frame = render_frame();
    let key = fnv1a(&frame);
    if let Ok(mut slot) = FRAME.lock() {
        *slot = frame;
    }
    if let Ok(mut slot) = KEY.lock() {
        *slot = key;
    }
    key
}

/// Frame width.
#[unsafe(no_mangle)]
pub extern "C" fn fresco_webdemo_width() -> u32 {
    WIDTH as u32
}

/// Frame height.
#[unsafe(no_mangle)]
pub extern "C" fn fresco_webdemo_height() -> u32 {
    HEIGHT as u32
}

/// Byte length of the frame buffer (width * height * 4).
#[unsafe(no_mangle)]
pub extern "C" fn fresco_webdemo_frame_len() -> u32 {
    (WIDTH * HEIGHT * 4) as u32
}

/// Pointer into linear memory for the rendered RGBA frame.
#[unsafe(no_mangle)]
pub extern "C" fn fresco_webdemo_frame_ptr() -> *const u8 {
    FRAME
        .lock()
        .map(|slot| slot.as_ptr())
        .unwrap_or(std::ptr::null())
}

/// The FNV key recorded by the last render (lets JS cross-check
/// against the frame bytes it reads).
#[unsafe(no_mangle)]
pub extern "C" fn fresco_webdemo_key() -> u64 {
    KEY.lock().map(|slot| *slot).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Oracle (WEB-1): the render is deterministic - the key is the
    /// same constant on every call, and a second render of a fresh
    /// frame matches.
    #[test]
    fn render_is_deterministic() {
        let k1 = fresco_webdemo_render();
        let k2 = fresco_webdemo_render();
        println!("[webdemo] native x86_64 key: {k1}");
        assert_eq!(k1, k2, "deterministic render");
        assert_ne!(k1, 0);
        let len = fresco_webdemo_frame_len();
        assert_eq!(len as usize, WIDTH * HEIGHT * 4);
    }

    /// Oracle (WEB-1): the frame buffer holds exactly the bytes the
    /// key was computed over.
    #[test]
    fn frame_matches_key() {
        let key = fresco_webdemo_render();
        let frame = FRAME.lock().map(|slot| slot.clone()).unwrap_or_default();
        assert_eq!(frame.len(), WIDTH * HEIGHT * 4);
        assert_eq!(fnv1a(&frame), key, "frame bytes match the key");
    }
}

#[cfg(all(feature = "web", target_arch = "wasm32"))]
pub mod webgpu;
