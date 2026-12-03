//! Microphone capture, WAV encoding and feedback tones.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Instant;

/// Sample rate sent to the API. 16 kHz mono is what speech models use
/// internally and keeps uploads small (about 1.9 MB per minute).
const TARGET_RATE: u32 = 16_000;

pub struct Recording {
    stop: Arc<AtomicBool>,
    samples: Arc<Mutex<Vec<f32>>>,
    /// Current input level (RMS, 0..1) stored as f32 bits.
    pub level: Arc<AtomicU32>,
    rate: u32,
    thread: Option<JoinHandle<()>>,
    #[allow(dead_code)]
    pub started: Instant,
}

pub struct Captured {
    pub samples: Vec<f32>,
    pub rate: u32,
}

impl Captured {
    pub fn seconds(&self) -> f32 {
        self.samples.len() as f32 / self.rate as f32
    }
}

pub fn input_device_names() -> Vec<String> {
    let host = cpal::default_host();
    let mut names = Vec::new();
    if let Ok(devices) = host.input_devices() {
        for d in devices {
            if let Ok(desc) = d.description() {
                names.push(desc.name().to_string());
            }
        }
    }
    names.dedup();
    names
}

fn find_input_device(name: Option<&str>) -> Result<cpal::Device, String> {
    let host = cpal::default_host();
    if let Some(wanted) = name.filter(|n| !n.is_empty()) {
        if let Ok(devices) = host.input_devices() {
            for d in devices {
                if d.description().map(|x| x.name() == wanted).unwrap_or(false) {
                    return Ok(d);
                }
            }
        }
        // Fall back to the default device if the chosen mic is unplugged.
    }
    host.default_input_device()
        .ok_or_else(|| "No microphone found. Check your sound settings.".to_string())
}

impl Recording {
    pub fn start(device_name: Option<&str>) -> Result<Recording, String> {
        let stop = Arc::new(AtomicBool::new(false));
        let samples: Arc<Mutex<Vec<f32>>> = Arc::new(Mutex::new(Vec::with_capacity(48_000 * 60)));
        let level = Arc::new(AtomicU32::new(0));
        let (ready_tx, ready_rx) = mpsc::channel::<Result<u32, String>>();

        let device_name = device_name.map(|s| s.to_string());
        let (stop2, samples2, level2) = (stop.clone(), samples.clone(), level.clone());

        // cpal streams are not Send on every platform, so the stream lives on
        // its own thread for its whole life.
        let thread = std::thread::spawn(move || {
            let result = (|| -> Result<(cpal::Stream, u32), String> {
                let device = find_input_device(device_name.as_deref())?;
                let config = device
                    .default_input_config()
                    .map_err(|e| format!("Microphone unavailable: {e}"))?;
                let rate = config.sample_rate();
                let channels = config.channels() as usize;
                let format = config.sample_format();
                let stream_config: cpal::StreamConfig = config.into();
                let err_fn = |e| eprintln!("audio stream error: {e}");

                macro_rules! build {
                    ($t:ty) => {{
                        let samples = samples2.clone();
                        let level = level2.clone();
                        device.build_input_stream(
                            stream_config.clone(),
                            move |data: &[$t], _: &_| push_frames(data, channels, &samples, &level),
                            err_fn,
                            None,
                        )
                    }};
                }
                let stream = match format {
                    SampleFormat::F32 => build!(f32),
                    SampleFormat::I16 => build!(i16),
                    SampleFormat::U16 => build!(u16),
                    SampleFormat::I32 => build!(i32),
                    SampleFormat::I8 => build!(i8),
                    SampleFormat::U8 => build!(u8),
                    SampleFormat::F64 => build!(f64),
                    other => return Err(format!("Unsupported microphone format {other}")),
                }
                .map_err(|e| format!("Could not open microphone: {e}"))?;
                stream
                    .play()
                    .map_err(|e| format!("Could not start microphone: {e}"))?;
                Ok((stream, rate))
            })();

            match result {
                Ok((stream, rate)) => {
                    let _ = ready_tx.send(Ok(rate));
                    while !stop2.load(Ordering::Relaxed) {
                        std::thread::sleep(std::time::Duration::from_millis(15));
                    }
                    drop(stream);
                }
                Err(e) => {
                    let _ = ready_tx.send(Err(e));
                }
            }
        });

        let rate = ready_rx
            .recv()
            .map_err(|_| "Microphone thread stopped unexpectedly".to_string())??;

        Ok(Recording {
            stop,
            samples,
            level,
            rate,
            thread: Some(thread),
            started: Instant::now(),
        })
    }

    #[allow(dead_code)]
    pub fn level(&self) -> f32 {
        f32::from_bits(self.level.load(Ordering::Relaxed))
    }

    pub fn finish(mut self) -> Captured {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        let samples = std::mem::take(&mut *self.samples.lock().unwrap());
        Captured { samples, rate: self.rate }
    }
}

impl Drop for Recording {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

fn push_frames<T>(data: &[T], channels: usize, out: &Mutex<Vec<f32>>, level: &AtomicU32)
where
    T: Sample,
    f32: FromSample<T>,
{
    let channels = channels.max(1);
    let mut sum_sq = 0.0f32;
    let mut frames = 0usize;
    if let Ok(mut buf) = out.lock() {
        for frame in data.chunks(channels) {
            let mono = frame.iter().map(|s| f32::from_sample(*s)).sum::<f32>() / frame.len() as f32;
            sum_sq += mono * mono;
            frames += 1;
            buf.push(mono);
        }
    }
    if frames > 0 {
        let rms = (sum_sq / frames as f32).sqrt();
        level.store(rms.to_bits(), Ordering::Relaxed);
    }
}

/// Peak absolute amplitude, used to skip silent recordings.
pub fn peak(samples: &[f32]) -> f32 {
    samples.iter().fold(0.0f32, |m, s| m.max(s.abs()))
}

/// Resample to 16 kHz mono and encode as a 16-bit PCM WAV.
pub fn encode_wav(c: &Captured) -> Result<Vec<u8>, String> {
    let resampled = resample_linear(&c.samples, c.rate, TARGET_RATE);
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: TARGET_RATE,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut cursor = std::io::Cursor::new(Vec::with_capacity(resampled.len() * 2 + 44));
    {
        let mut w = hound::WavWriter::new(&mut cursor, spec).map_err(|e| e.to_string())?;
        for s in resampled {
            let v = (s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
            w.write_sample(v).map_err(|e| e.to_string())?;
        }
        w.finalize().map_err(|e| e.to_string())?;
    }
    Ok(cursor.into_inner())
}

fn resample_linear(input: &[f32], from: u32, to: u32) -> Vec<f32> {
    if from == to || input.is_empty() {
        return input.to_vec();
    }
    // Simple box filter before decimating to limit aliasing.
    let filtered: Vec<f32> = if from > to {
        let width = (from as f32 / to as f32).round().max(1.0) as usize;
        if width > 1 {
            let mut acc = 0.0f32;
            let mut out = Vec::with_capacity(input.len());
            for i in 0..input.len() {
                acc += input[i];
                if i >= width {
                    acc -= input[i - width];
                }
                out.push(acc / width.min(i + 1) as f32);
            }
            out
        } else {
            input.to_vec()
        }
    } else {
        input.to_vec()
    };
    let ratio = from as f64 / to as f64;
    let out_len = ((filtered.len() as f64) / ratio).floor() as usize;
    let mut out = Vec::with_capacity(out_len);
    for i in 0..out_len {
        let pos = i as f64 * ratio;
        let idx = pos.floor() as usize;
        let frac = (pos - idx as f64) as f32;
        let a = filtered[idx];
        let b = *filtered.get(idx + 1).unwrap_or(&a);
        out.push(a + (b - a) * frac);
    }
    out
}

/// Play a short sequence of tones on the default output device without
/// blocking the caller. Each item is (frequency Hz, duration ms).
pub fn play_tones(tones: &'static [(f32, u32)]) {
    std::thread::spawn(move || {
        let _ = (|| -> Result<(), String> {
            let host = cpal::default_host();
            let device = host.default_output_device().ok_or("no output")?;
            let config = device.default_output_config().map_err(|e| e.to_string())?;
            let rate = config.sample_rate() as f32;
            let channels = config.channels() as usize;
            let format = config.sample_format();
            let stream_config: cpal::StreamConfig = config.into();

            // Precompute the waveform with a short fade in/out on each tone.
            let mut wave: Vec<f32> = Vec::new();
            for &(freq, ms) in tones {
                let n = (rate * ms as f32 / 1000.0) as usize;
                let fade = (rate * 0.008) as usize;
                for i in 0..n {
                    let env = (i.min(n - i) as f32 / fade.max(1) as f32).min(1.0);
                    let t = i as f32 / rate;
                    wave.push((t * freq * std::f32::consts::TAU).sin() * 0.18 * env);
                }
            }
            let total = wave.len();
            let wave = Arc::new(wave);
            let pos = Arc::new(Mutex::new(0usize));

            macro_rules! build {
                ($t:ty) => {{
                    let wave = wave.clone();
                    let pos = pos.clone();
                    device.build_output_stream(
                        stream_config.clone(),
                        move |out: &mut [$t], _: &_| {
                            let mut p = pos.lock().unwrap();
                            for frame in out.chunks_mut(channels) {
                                let v = wave.get(*p).copied().unwrap_or(0.0);
                                *p += 1;
                                for s in frame.iter_mut() {
                                    *s = <$t>::from_sample(v);
                                }
                            }
                        },
                        |e| eprintln!("tone error: {e}"),
                        None,
                    )
                }};
            }
            let stream = match format {
                SampleFormat::F32 => build!(f32),
                SampleFormat::I16 => build!(i16),
                SampleFormat::U16 => build!(u16),
                SampleFormat::I32 => build!(i32),
                _ => return Err("unsupported output format".into()),
            }
            .map_err(|e| e.to_string())?;
            stream.play().map_err(|e| e.to_string())?;
            let ms = (total as f32 / rate * 1000.0) as u64 + 120;
            std::thread::sleep(std::time::Duration::from_millis(ms));
            drop(stream);
            Ok(())
        })();
    });
}

pub const START_TONES: &[(f32, u32)] = &[(660.0, 70), (880.0, 90)];
pub const STOP_TONES: &[(f32, u32)] = &[(880.0, 70), (660.0, 90)];
pub const ERROR_TONES: &[(f32, u32)] = &[(300.0, 160), (220.0, 200)];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resample_length() {
        let input = vec![0.0f32; 48_000];
        let out = resample_linear(&input, 48_000, 16_000);
        assert_eq!(out.len(), 16_000);
    }

    #[test]
    fn wav_header() {
        let c = Captured { samples: vec![0.1; 44_100], rate: 44_100 };
        let wav = encode_wav(&c).unwrap();
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(wav.len(), 44 + 16_000 * 2);
    }
}
