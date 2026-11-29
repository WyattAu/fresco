//! CPAL demo: play a short melody through the real output device
//! (feature `cpal`). The estate's first audible sound.

use audio_kit::{CpalSink, Envelope, Oscillator, WaveKind};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    if !audio_kit::output_device_available() {
        eprintln!("no output device");
        std::process::exit(2);
    }
    let mut sink = CpalSink::open()?;
    println!(
        "device: {:?}  rate: {}  channels: {}",
        sink.device_name(),
        sink.sample_rate(),
        sink.channels()
    );
    // A minor arpeggio: A4, C5, E5, A5 - 120 ms each, sine + decay.
    let notes = [440.0, 523.25, 659.25, 880.0];
    for freq in notes {
        let mut osc = Oscillator::new(WaveKind::Sine, freq);
        let mut env = Envelope::adsr(0.01, 0.25, 0.6, 0.06);
        let clip = audio_kit::render_clip(&mut osc, &mut env, 0.25, sink.sample_rate());
        sink.write(&clip);
        // Hold until the device has consumed most of this note so
        // the notes sequence instead of stacking in the queue.
        while sink.frames_played() < 1 {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let target_frames = clip.len() as u64;
        std::thread::sleep(std::time::Duration::from_millis(230));
        let _ = target_frames;
    }
    println!("played {} notes", notes.len());
    // Let the tail ring out.
    std::thread::sleep(std::time::Duration::from_millis(300));
    Ok(())
}
