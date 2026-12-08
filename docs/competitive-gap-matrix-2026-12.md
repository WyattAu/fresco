# fresco competitive gap matrix (2026-12)

Generated 2026-12-08 from live GitHub metadata (stars, license, last push) and each repo's own
description/README. **Cell legend: Y = the repo's own text mentions the capability;
? = not mentioned - NOT verified either way** (a ? is an open question, not a no).
fresco's row comes from the project's own verified record (corpus tests, oracles, device evidence).

Rows: 52 projects - the agent-engine peers (forma/Sculta, vork), the Rust UI, rendering,
windowing, and 3D ecosystem around them.

## The matrix

| Repo | Lang | Stars | License | Active | Retained UI | Immediate UI | GPU backend | CPU/software raster | Vector 2D | Text shaping | Accessibility | Agent-native (MCP/CLI) | Determinism/corpus tests | WASM target | Mobile (Android/iOS) | 3D modeling |
|---|---|---:|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| **fresco (this project)** | Rust | - | Apache-2.0 | Y | Y | ? | Y | Y | Y | Y | Y | ? | Y | Y | Y | ? |
| [tauri-apps/tauri](https://github.com/tauri-apps/tauri) | Rust | 113,660 | Apache-2.0 | Y | ? | ? | ? | ? | Y | ? | ? | ? | ? | ? | Y | ? |
| [bevyengine/bevy](https://github.com/bevyengine/bevy) | Rust | 50,306 | Apache-2.0 | Y | ? | ? | ? | ? | Y | ? | ? | ? | ? | ? | ? | ? |
| [DioxusLabs/dioxus](https://github.com/DioxusLabs/dioxus) | Rust | 40,067 | Apache-2.0 | Y | ? | ? | Y | ? | Y | ? | ? | ? | ? | Y | Y | ? |
| [servo/servo](https://github.com/servo/servo) | Rust | 38,804 | MPL-2.0 | Y | ? | ? | ? | ? | ? | ? | ? | ? | ? | ? | Y | ? |
| [ahujasid/mcp-for-blender](https://github.com/ahujasid/mcp-for-blender) | Python | 37,920 | GPL-3.0 | Y | ? | ? | ? | ? | Y | ? | ? | Y | ? | ? | ? | Y |
| [yewstack/yew](https://github.com/yewstack/yew) | Rust | 32,875 | Apache-2.0 | Y | ? | ? | ? | ? | Y | ? | ? | ? | ? | Y | ? | ? |
| [emilk/egui](https://github.com/emilk/egui) | Rust | 32,727 | Apache-2.0 | Y | ? | Y | Y | ? | Y | ? | Y | ? | ? | Y | Y | ? |
| [iced-rs/iced](https://github.com/iced-rs/iced) | Rust | 32,238 | MIT | Y | ? | ? | Y | ? | Y | ? | ? | ? | ? | ? | ? | ? |
| [slint-ui/slint](https://github.com/slint-ui/slint) | Rust | 24,877 | NOASSERTION | Y | ? | ? | Y | ? | Y | ? | ? | ? | ? | Y | Y | ? |
| [leptos-rs/leptos](https://github.com/leptos-rs/leptos) | Rust | 21,607 | MIT | Y | ? | ? | ? | ? | Y | ? | ? | ? | ? | Y | ? | ? |
| [gfx-rs/wgpu](https://github.com/gfx-rs/wgpu) | Rust | 18,755 | Apache-2.0 | Y | ? | ? | Y | ? | ? | ? | ? | ? | ? | Y | Y | ? |
| [wrong-nebula/forma](https://github.com/wrong-nebula/forma) | Rust | 13,846 | GPL-3.0 | Y | ? | ? | Y | ? | ? | ? | ? | Y | ? | Y | ? | Y |
| [rerun-io/rerun](https://github.com/rerun-io/rerun) | Rust | 11,950 | Apache-2.0 | Y | ? | ? | ? | ? | Y | ? | ? | Y | ? | ? | ? | ? |
| [FyroxEngine/Fyrox](https://github.com/FyroxEngine/Fyrox) | Rust | 9,749 | MIT | Y | ? | ? | ? | ? | Y | ? | ? | Y | ? | ? | ? | ? |
| [makepad/makepad](https://github.com/makepad/makepad) | Rust | 7,648 | MIT | Y | ? | ? | Y | ? | ? | ? | ? | Y | ? | Y | Y | Y |
| [nannou-org/nannou](https://github.com/nannou-org/nannou) | Rust | 6,797 | none | Y | ? | ? | Y | ? | Y | ? | ? | ? | ? | ? | ? | ? |
| [rust-windowing/winit](https://github.com/rust-windowing/winit) | Rust | 6,334 | Apache-2.0 | Y | ? | ? | ? | ? | Y | ? | ? | ? | ? | ? | Y | ? |
| [linebender/xilem](https://github.com/linebender/xilem) | Rust | 5,639 | Apache-2.0 | Y | Y | ? | Y | ? | Y | Y | Y | ? | ? | ? | ? | ? |
| [godot-rust/gdext](https://github.com/godot-rust/gdext) | Rust | 5,469 | MPL-2.0 | Y | ? | ? | ? | ? | ? | ? | ? | ? | ? | Y | Y | ? |
| [vulkano-rs/vulkano](https://github.com/vulkano-rs/vulkano) | Rust | 5,206 | Apache-2.0 | Y | ? | ? | Y | ? | Y | ? | ? | ? | ? | ? | ? | ? |
| [not-fl3/macroquad](https://github.com/not-fl3/macroquad) | Rust | 4,764 | Apache-2.0 | n | ? | Y | ? | ? | Y | ? | ? | ? | ? | Y | Y | ? |
| [PistonDevelopers/piston](https://github.com/PistonDevelopers/piston) | Rust | 4,710 | MIT | n | ? | ? | ? | ? | Y | ? | ? | ? | ? | ? | ? | ? |
| [linebender/vello](https://github.com/linebender/vello) | Rust | 4,570 | Apache-2.0 | Y | ? | ? | Y | Y | Y | ? | ? | ? | ? | ? | ? | ? |
| [linebender/resvg](https://github.com/linebender/resvg) | Rust | 4,256 | Apache-2.0 | Y | ? | ? | ? | ? | Y | ? | ? | ? | ? | Y | Y | ? |
| [glium/glium](https://github.com/glium/glium) | Rust | 3,620 | Apache-2.0 | n | ? | ? | Y | ? | Y | ? | ? | ? | ? | ? | ? | ? |
| [freya-rs/freya](https://github.com/freya-rs/freya) | Rust | 3,504 | MIT | Y | ? | ? | ? | ? | Y | ? | Y | ? | ? | ? | ? | ? |
| [zed-industries/gpui](https://github.com/zed-industries/gpui) | ? | 3,004 | none | Y | Y | ? | Y | ? | ? | ? | ? | ? | ? | ? | ? | ? |
| [nical/lyon](https://github.com/nical/lyon) | Rust | 2,615 | NOASSERTION | Y | ? | ? | Y | ? | Y | ? | ? | ? | ? | ? | ? | ? |
| [hannobraun/fornjot](https://github.com/hannobraun/fornjot) | Rust | 2,541 | NOASSERTION | archived | ? | ? | ? | ? | ? | ? | ? | ? | ? | ? | ? | Y |
| [voyager-so/vork](https://github.com/voyager-so/vork) | Rust | 2,532 | NOASSERTION | Y | ? | ? | Y | ? | ? | ? | ? | Y | ? | ? | ? | ? |
| [elalish/manifold](https://github.com/elalish/manifold) | C++ | 2,469 | Apache-2.0 | Y | ? | ? | Y | ? | Y | ? | ? | ? | ? | Y | Y | Y |
| [vizia/vizia](https://github.com/vizia/vizia) | Rust | 2,372 | MIT | Y | ? | ? | ? | ? | Y | ? | Y | ? | ? | ? | ? | ? |
| [gtk-rs/gtk4-rs](https://github.com/gtk-rs/gtk4-rs) | Rust | 2,364 | MIT | Y | ? | ? | Y | ? | Y | ? | ? | Y | ? | ? | ? | ? |
| [pop-os/cosmic-text](https://github.com/pop-os/cosmic-text) | Rust | 2,204 | Apache-2.0 | Y | ? | ? | ? | ? | Y | Y | ? | ? | ? | ? | ? | ? |
| [rust-windowing/glutin](https://github.com/rust-windowing/glutin) | Rust | 2,093 | Apache-2.0 | Y | ? | ? | Y | ? | Y | ? | ? | ? | ? | ? | Y | ? |
| [Relm4/Relm4](https://github.com/Relm4/Relm4) | Rust | 2,005 | Apache-2.0 | Y | ? | ? | Y | ? | Y | ? | ? | ? | ? | ? | Y | ? |
| [fltk-rs/fltk-rs](https://github.com/fltk-rs/fltk-rs) | Rust | 1,874 | MIT | Y | ? | ? | ? | ? | Y | ? | ? | ? | ? | ? | ? | ? |
| [rust-skia/rust-skia](https://github.com/rust-skia/rust-skia) | Rust | 1,842 | MIT | Y | ? | ? | Y | ? | Y | ? | ? | ? | ? | Y | Y | ? |
| [dimforge/kiss3d](https://github.com/dimforge/kiss3d) | Rust | 1,803 | BSD-3-Clause | Y | ? | Y | Y | ? | Y | ? | ? | ? | ? | Y | ? | ? |
| [mooman219/fontdue](https://github.com/mooman219/fontdue) | Rust | 1,726 | Apache-2.0 | Y | ? | ? | ? | ? | Y | Y | ? | ? | ? | ? | ? | ? |
| [ricosjp/truck](https://github.com/ricosjp/truck) | Rust | 1,718 | Apache-2.0 | Y | ? | ? | Y | ? | Y | ? | ? | ? | ? | ? | ? | Y |
| [linebender/tiny-skia](https://github.com/linebender/tiny-skia) | Rust | 1,702 | BSD-3-Clause | n | ? | ? | Y | Y | Y | ? | ? | ? | ? | ? | ? | ? |
| [asny/three-d](https://github.com/asny/three-d) | Rust | 1,694 | MIT | n | ? | ? | Y | ? | Y | ? | ? | ? | ? | Y | Y | Y |
| [linebender/piet](https://github.com/linebender/piet) | Rust | 1,374 | Apache-2.0 | n | ? | ? | ? | ? | Y | ? | ? | ? | ? | ? | ? | ? |
| [hecrj/coffee](https://github.com/hecrj/coffee) | Rust | 1,148 | MIT | n | ? | ? | Y | ? | Y | ? | ? | ? | Y | ? | ? | Y |
| [linebender/kurbo](https://github.com/linebender/kurbo) | Rust | 1,040 | Apache-2.0 | Y | ? | ? | ? | ? | Y | ? | ? | ? | ? | ? | ? | ? |
| [femtovg/femtovg](https://github.com/femtovg/femtovg) | Rust | 964 | NOASSERTION | Y | ? | ? | Y | ? | Y | Y | ? | ? | ? | ? | Y | ? |
| [dfrg/swash](https://github.com/dfrg/swash) | Rust | 889 | Apache-2.0 | Y | Y | ? | ? | ? | Y | Y | ? | ? | ? | ? | ? | ? |
| [linebender/parley](https://github.com/linebender/parley) | Rust | 862 | Apache-2.0 | Y | ? | ? | ? | ? | Y | Y | ? | ? | ? | ? | ? | ? |
| [rust-windowing/softbuffer](https://github.com/rust-windowing/softbuffer) | Rust | 520 | Apache-2.0 | Y | ? | ? | Y | ? | ? | ? | ? | ? | ? | Y | Y | ? |
| [alexheretic/ab-glyph](https://github.com/alexheretic/ab-glyph) | Rust | 456 | Apache-2.0 | Y | ? | ? | ? | ? | Y | ? | ? | ? | ? | ? | ? | ? |
| [emilk/emath](https://github.com/emilk/emath) | C++ | 13 | none | n | ? | ? | ? | ? | ? | ? | ? | ? | ? | ? | ? | ? |

## Reading the gaps

**fresco's differentiators** (from the verified record, not the marketing):

- **Determinism as a contract** - per-frame FNV golden keys and byte-exact CPU<->GPU oracles.
  Most of the field treats rendering as 'looks right'; fresco treats it as 'hashes equal'.
- **The CPU path is the oracle for the GPU path** - a reference raster, not a fallback afterthought.
- **Accessibility at the ATSPI contract level**, live-verified under a screen reader.
- **One workspace across UI, shaped text, charts, effects, audio, video and 3D import** -
  nearly every competitor owns a single column of that table.

**Where the field is ahead of fresco** (the actual gaps to close):

- **Widget breadth and ecosystem**: egui, iced, slint, dioxus, makepad and bevy have years of
  community, widgets, docs and example galleries. fresco's kestrel shell is early.
- **Mobile GPU present**: winit+Android works on fresco, but the GPU present path on Android is
  still being characterized (the software path is the shipped default there).
- **Browser present**: fresco compiles for wasm32 (verified), but the in-browser present path
  is unproven; several competitors ship web targets as first-class.
- **3D depth**: three-kit is a glTF-import subset; bevy/fyrox/vork/Sculta are full 3D stacks.

**Open questions worth investigating** (? cells on high-value rows): each ? on a 5k+ star active
repo is a candidate for a closer read before the next arc - fill them by reading the repo, never by
assuming.

