use std::f32::consts::PI;
use std::io::{Cursor, ErrorKind};
#[cfg(not(target_arch = "wasm32"))]
use std::path::Path;

use anyhow::{bail, Context, Result};
use hound::{SampleFormat, WavSpec, WavWriter};
use symphonia::core::audio::sample::Sample;
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;

use crate::morse::{encode_char, normalize_char};

/// Maximum audio input size (100 MB) to guard against OOM on huge or malformed files.
pub const MAX_AUDIO_BYTES: usize = 100 * 1024 * 1024;

/// Decoded mono audio data loaded from a file or in-memory byte buffer.
pub struct AudioData {
    pub samples: Vec<f32>,
    pub sample_rate: u32,
    pub channels: usize,
    pub duration_secs: f32,
}

fn decode_media_stream(
    mss: MediaSourceStream<'_>,
    ext_hint: Option<&str>,
    label: &str,
) -> Result<AudioData> {
    let mut hint = Hint::new();
    if let Some(ext) = ext_hint {
        hint.with_extension(ext);
    }

    let mut format = symphonia::default::get_probe()
        .probe(
            &hint,
            mss,
            FormatOptions::default(),
            MetadataOptions::default(),
        )
        .with_context(|| format!("Unsupported or invalid audio format: '{label}'"))?;

    let track = format
        .default_track(TrackType::Audio)
        .or_else(|| {
            format
                .tracks()
                .iter()
                .find(|t| t.codec_params.as_ref().and_then(|cp| cp.audio()).is_some())
        })
        .with_context(|| format!("No decodable audio track found in '{label}'"))?;

    let track_id = track.id;
    let audio_params = track
        .codec_params
        .as_ref()
        .and_then(|cp| cp.audio())
        .with_context(|| format!("Track {track_id} in '{label}' has no audio codec parameters"))?;

    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(audio_params, &AudioDecoderOptions::default())
        .with_context(|| "Failed to initialize audio codec decoder")?;

    let mut sample_rate = audio_params.sample_rate.unwrap_or(0);
    let mut channels = audio_params
        .channels
        .as_ref()
        .map(|c| c.count())
        .unwrap_or(0);
    let mut mono_samples: Vec<f32> = Vec::new();
    let mut interleaved: Vec<f32> = Vec::new();

    loop {
        let packet = match format.next_packet() {
            Ok(Some(p)) => p,
            Ok(None) => break,
            Err(SymphoniaError::IoError(ref err)) if err.kind() == ErrorKind::UnexpectedEof => {
                break;
            }
            Err(SymphoniaError::ResetRequired) => {
                decoder.reset();
                continue;
            }
            Err(err) => {
                return Err(err).context("Error reading audio packet");
            }
        };

        if packet.track_id != track_id {
            continue;
        }

        let decoded = match decoder.decode(&packet) {
            Ok(buf) => buf,
            Err(SymphoniaError::DecodeError(_)) => continue,
            Err(SymphoniaError::IoError(ref err)) if err.kind() == ErrorKind::UnexpectedEof => {
                break;
            }
            Err(err) => {
                return Err(err).context("Error decoding audio packet");
            }
        };

        let spec = decoded.spec();
        if sample_rate == 0 {
            sample_rate = spec.rate();
        }
        let ch_count = spec.channels().count().max(1);
        if channels == 0 {
            channels = ch_count;
        }

        interleaved.resize(decoded.samples_interleaved(), f32::MID);
        decoded.copy_to_slice_interleaved(&mut interleaved);

        for frame in interleaved.chunks(ch_count) {
            let sum: f32 = frame.iter().copied().sum();
            mono_samples.push(sum / frame.len() as f32);
        }
    }

    if mono_samples.is_empty() {
        bail!("Decoded 0 audio samples from '{label}'");
    }
    if sample_rate == 0 {
        bail!("Could not determine sample rate for '{label}'");
    }

    let duration_secs = mono_samples.len() as f32 / sample_rate as f32;
    Ok(AudioData {
        samples: mono_samples,
        sample_rate,
        channels: channels.max(1),
        duration_secs,
    })
}

/// Loads an audio buffer (MP3, WAV, OGG, FLAC, M4A/AAC, etc.) from memory and downmixes to mono `f32`.
pub fn load_audio_bytes(bytes: Vec<u8>, ext_hint: Option<&str>) -> Result<AudioData> {
    if bytes.len() > MAX_AUDIO_BYTES {
        bail!(
            "Audio file exceeds maximum allowed size ({} MB)",
            MAX_AUDIO_BYTES / (1024 * 1024)
        );
    }
    let cursor = Cursor::new(bytes);
    let mss = MediaSourceStream::new(Box::new(cursor), Default::default());
    decode_media_stream(mss, ext_hint, "memory buffer")
}

/// Loads an audio file (MP3, WAV, OGG, FLAC, M4A/AAC, etc.) from disk and downmixes to mono `f32`.
#[cfg(not(target_arch = "wasm32"))]
pub fn load_audio_file(path: &Path) -> Result<AudioData> {
    let meta = std::fs::metadata(path)
        .with_context(|| format!("Failed to stat audio file '{}'", path.display()))?;
    if meta.len() > MAX_AUDIO_BYTES as u64 {
        bail!(
            "Audio file '{}' exceeds maximum allowed size ({} MB)",
            path.display(),
            MAX_AUDIO_BYTES / (1024 * 1024)
        );
    }
    let file = std::fs::File::open(path)
        .with_context(|| format!("Failed to open audio file '{}'", path.display()))?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let ext = path.extension().and_then(|e| e.to_str());
    decode_media_stream(mss, ext, &path.display().to_string())
}

/// Simple deterministic LCG pseudo-random generator returning values in `[-1.0, 1.0]`.
struct Lcg(u64);

impl Lcg {
    fn next_signed(&mut self) -> f32 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let top = (self.0 >> 40) as u32;
        (top as f32 / ((1_u32 << 24) as f32)) * 2.0 - 1.0
    }
}

/// Timing metadata for a single dot or dash tone within synthesized Morse audio.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub struct TimedTone {
    pub start_secs: f32,
    pub end_secs: f32,
    pub symbol: char,
    pub letter_index: usize,
}

/// Timing metadata for a single encoded character within synthesized Morse audio.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub struct TimedLetter {
    pub ch: char,
    pub code: &'static str,
    pub start_secs: f32,
    pub end_secs: f32,
    pub word_break_before: bool,
}

/// Synthesized Morse audio samples together with sample-accurate letter and tone timings.
#[derive(Debug, Clone)]
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub struct SynthesizedMorse {
    pub samples: Vec<f32>,
    pub sample_rate: u32,
    pub morse: String,
    pub duration_secs: f32,
    pub letters: Vec<TimedLetter>,
    pub tones: Vec<TimedTone>,
}

/// Synthesizes mono `f32` Morse code audio samples for `text` with sample-accurate timing metadata.
pub fn synthesize_morse_timed(
    text: &str,
    wpm: f32,
    freq_hz: f32,
    sample_rate: u32,
    noise_amp: f32,
) -> Result<SynthesizedMorse> {
    if wpm <= 0.0 {
        bail!("WPM must be greater than 0");
    }
    if freq_hz <= 0.0 {
        bail!("Frequency must be greater than 0");
    }
    if sample_rate == 0 {
        bail!("Sample rate must be greater than 0");
    }

    let sr_f = sample_rate as f32;
    let unit_secs = 1.2 / wpm;
    let unit_samples = (unit_secs * sr_f).round() as usize;
    let lead_trail_samples = (0.200 * sr_f).round() as usize;
    let ramp_samples = (0.003 * sr_f).round() as usize;
    let tone_amp = 0.7_f32;
    let noise_amp = noise_amp.clamp(0.0, 1.0);

    let mut samples: Vec<f32> = Vec::new();
    samples.resize(lead_trail_samples, 0.0);

    let push_tone = |buf: &mut Vec<f32>, units: usize| {
        let count = units * unit_samples;
        let ramp = ramp_samples.min(count / 2);
        for i in 0..count {
            let env = if ramp > 0 && i < ramp {
                0.5 * (1.0 - (PI * i as f32 / ramp as f32).cos())
            } else if ramp > 0 && i >= count - ramp {
                let rem = count - 1 - i;
                0.5 * (1.0 - (PI * rem as f32 / ramp as f32).cos())
            } else {
                1.0
            };
            let t = i as f32 / sr_f;
            buf.push(tone_amp * env * (2.0 * PI * freq_hz * t).sin());
        }
    };

    let push_silence = |buf: &mut Vec<f32>, units: usize| {
        let count = units * unit_samples;
        buf.resize(buf.len() + count, 0.0);
    };

    let mut encoded_words: Vec<Vec<(char, &'static str)>> = Vec::new();
    for word in text.split_whitespace() {
        let encoded_letters: Vec<(char, &'static str)> = word
            .chars()
            .filter_map(|ch| encode_char(ch).map(|code| (normalize_char(ch), code)))
            .collect();
        if !encoded_letters.is_empty() {
            encoded_words.push(encoded_letters);
        }
    }

    let mut morse_words: Vec<String> = Vec::with_capacity(encoded_words.len());
    let mut letters: Vec<TimedLetter> = Vec::new();
    let mut tones: Vec<TimedTone> = Vec::new();

    for (w_idx, encoded_letters) in encoded_words.iter().enumerate() {
        morse_words.push(
            encoded_letters
                .iter()
                .map(|(_, code)| *code)
                .collect::<Vec<_>>()
                .join(" "),
        );

        for (l_idx, &(ch, code)) in encoded_letters.iter().enumerate() {
            let letter_index = letters.len();
            let letter_start_secs = samples.len() as f32 / sr_f;

            for (s_idx, sym) in code.chars().enumerate() {
                let units = match sym {
                    '.' => 1,
                    '-' => 3,
                    _ => continue,
                };
                let tone_start_secs = samples.len() as f32 / sr_f;
                push_tone(&mut samples, units);
                let tone_end_secs = samples.len() as f32 / sr_f;
                tones.push(TimedTone {
                    start_secs: tone_start_secs,
                    end_secs: tone_end_secs,
                    symbol: sym,
                    letter_index,
                });
                if s_idx + 1 < code.len() {
                    push_silence(&mut samples, 1);
                }
            }

            let letter_end_secs = samples.len() as f32 / sr_f;
            letters.push(TimedLetter {
                ch,
                code,
                start_secs: letter_start_secs,
                end_secs: letter_end_secs,
                word_break_before: w_idx > 0 && l_idx == 0,
            });

            if l_idx + 1 < encoded_letters.len() {
                push_silence(&mut samples, 3);
            }
        }
        if w_idx + 1 < encoded_words.len() {
            push_silence(&mut samples, 7);
        }
    }

    samples.resize(samples.len() + lead_trail_samples, 0.0);

    if noise_amp > 0.0 {
        let mut rng = Lcg(0xDEADBEEF_CAFEBABE);
        for s in &mut samples {
            *s = (*s + rng.next_signed() * noise_amp).clamp(-1.0, 1.0);
        }
    }

    let duration_secs = samples.len() as f32 / sr_f;
    Ok(SynthesizedMorse {
        samples,
        sample_rate,
        morse: morse_words.join(" / "),
        duration_secs,
        letters,
        tones,
    })
}

/// Synthesizes mono `f32` Morse code audio samples for `text`.
/// Returns `(samples, morse_string)`.
pub fn synthesize_morse_samples(
    text: &str,
    wpm: f32,
    freq_hz: f32,
    sample_rate: u32,
    noise_amp: f32,
) -> Result<(Vec<f32>, String)> {
    let synth = synthesize_morse_timed(text, wpm, freq_hz, sample_rate, noise_amp)?;
    Ok((synth.samples, synth.morse))
}

/// Encodes Morse code audio for `text` into an in-memory 16-bit mono PCM WAV buffer.
pub fn encode_morse_wav_bytes(
    text: &str,
    wpm: f32,
    freq_hz: f32,
    sample_rate: u32,
    noise_amp: f32,
) -> Result<(Vec<u8>, String)> {
    let (samples, morse) = synthesize_morse_samples(text, wpm, freq_hz, sample_rate, noise_amp)?;

    let spec = WavSpec {
        channels: 1,
        sample_rate,
        bits_per_sample: 16,
        sample_format: SampleFormat::Int,
    };
    let mut cursor = Cursor::new(Vec::new());
    {
        let mut writer =
            WavWriter::new(&mut cursor, spec).context("Failed to initialize WAV writer")?;
        for s in samples {
            let pcm = (s.clamp(-1.0, 1.0) * i16::MAX as f32).round() as i16;
            writer.write_sample(pcm)?;
        }
        writer.finalize()?;
    }

    Ok((cursor.into_inner(), morse))
}

/// Encodes Morse code audio for `text` into an in-memory MP3 buffer using pure safe Rust (`sori-mp3-enc`).
/// Works identically on native desktop and WebAssembly (WASM).
pub fn encode_morse_mp3_bytes(
    text: &str,
    wpm: f32,
    freq_hz: f32,
    sample_rate: u32,
    noise_amp: f32,
) -> Result<(Vec<u8>, String)> {
    use sori_mp3_enc::{encode, Quality, Settings};

    if !matches!(sample_rate, 32000 | 44100 | 48000) {
        bail!("Unsupported MP3 sample rate {sample_rate} Hz (use 32000, 44100, or 48000 Hz)");
    }

    let (samples, morse) = synthesize_morse_samples(text, wpm, freq_hz, sample_rate, noise_amp)?;
    let settings = Settings::new(sample_rate, 1, Quality::Standard);
    let mp3_bytes =
        encode(&settings, &samples).map_err(|e| anyhow::anyhow!("MP3 encoding error: {e:?}"))?;

    Ok((mp3_bytes, morse))
}

/// Generates a 16-bit mono PCM WAV file containing Morse code audio for `text`.
/// Returns the encoded Morse string.
#[cfg(not(target_arch = "wasm32"))]
pub fn generate_morse_wav(
    path: &Path,
    text: &str,
    wpm: f32,
    freq_hz: f32,
    sample_rate: u32,
    noise_amp: f32,
) -> Result<String> {
    let (bytes, morse) = encode_morse_wav_bytes(text, wpm, freq_hz, sample_rate, noise_amp)?;
    std::fs::write(path, &bytes)
        .with_context(|| format!("Failed to write WAV file '{}'", path.display()))?;
    Ok(morse)
}

/// Generates an MP3 file containing Morse code audio for `text`.
/// Supports MPEG-1 sample rates: 32000, 44100, and 48000 Hz.
/// Returns the encoded Morse string.
#[cfg(not(target_arch = "wasm32"))]
pub fn generate_morse_mp3(
    path: &Path,
    text: &str,
    wpm: f32,
    freq_hz: f32,
    sample_rate: u32,
    noise_amp: f32,
) -> Result<String> {
    let (bytes, morse) = encode_morse_mp3_bytes(text, wpm, freq_hz, sample_rate, noise_amp)?;
    std::fs::write(path, &bytes)
        .with_context(|| format!("Failed to write MP3 file '{}'", path.display()))?;
    Ok(morse)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn synthesize_morse_timed_tracks_letters_and_tones() {
        let synth = synthesize_morse_timed("SOS HI", 20.0, 700.0, 44100, 0.0)
            .expect("synthesis should succeed");

        assert_eq!(synth.morse, "... --- ... / .... ..");
        assert_eq!(synth.letters.len(), 5);
        assert_eq!(synth.tones.len(), 15);

        let chars: Vec<char> = synth.letters.iter().map(|l| l.ch).collect();
        assert_eq!(chars, vec!['S', 'O', 'S', 'H', 'I']);
        assert!(!synth.letters[0].word_break_before);
        assert!(!synth.letters[1].word_break_before);
        assert!(!synth.letters[2].word_break_before);
        assert!(synth.letters[3].word_break_before);
        assert!(!synth.letters[4].word_break_before);

        let mut prev_letter_end = 0.0_f32;
        for letter in &synth.letters {
            assert!(letter.start_secs >= prev_letter_end);
            assert!(letter.end_secs > letter.start_secs);
            assert!(letter.end_secs <= synth.duration_secs);
            prev_letter_end = letter.end_secs;
        }

        let mut prev_tone_end = 0.0_f32;
        for tone in &synth.tones {
            assert!(tone.start_secs >= prev_tone_end);
            assert!(tone.end_secs > tone.start_secs);
            assert!(tone.end_secs <= synth.duration_secs);
            let owner = synth.letters[tone.letter_index];
            assert!(tone.start_secs >= owner.start_secs);
            assert!(tone.end_secs <= owner.end_secs);
            prev_tone_end = tone.end_secs;
        }
    }
}
