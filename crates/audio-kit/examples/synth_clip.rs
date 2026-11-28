//! EC-3 example: synthesize a clip through the audio-kit core and
//! write it as a WAV into examples-out/audio-kit/.

use audio_kit::{Envelope, Oscillator, WaveKind, write_wav};

fn out_dir() -> std::path::PathBuf {
    std::env::current_dir()
        .unwrap_or_default()
        .join("examples-out/audio-kit")
}

fn main() -> std::io::Result<()> {
    let dir = out_dir();
    std::fs::create_dir_all(&dir)?;
    let mut osc = Oscillator::new(WaveKind::Sine, 440.0);
    let mut env = Envelope::adsr(0.01, 0.2, 0.8, 0.1);
    let clip = audio_kit::render_clip(&mut osc, &mut env, 1.0, 44_100);
    let path = dir.join("synth_clip.wav");
    let bytes = write_wav(&path, &clip, 44_100)?;
    println!(
        "wrote {} ({} bytes, {} samples)",
        path.display(),
        bytes,
        clip.len()
    );
    Ok(())
}
