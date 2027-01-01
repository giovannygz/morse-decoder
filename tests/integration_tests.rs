use std::fs;
use std::path::PathBuf;

use morse_decoder::audio_file::{generate_morse_wav, load_audio_file};
use morse_decoder::dsp::{envelope_to_segments, extract_envelope, ToneTracker};
use morse_decoder::timing::{decode_segments, LiveEvent, LiveTimingDecoder};

fn temp_wav_path(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "morse_decoder_test_{name}_{}.wav",
        std::process::id()
    ))
}

fn decode_generated(name: &str, text: &str, wpm: f32, freq: f32, noise: f32) -> String {
    decode_generated_with_wpm(name, text, wpm, freq, noise, None)
}

fn decode_generated_with_wpm(
    name: &str,
    text: &str,
    wpm: f32,
    freq: f32,
    noise: f32,
    fixed_wpm: Option<f32>,
) -> String {
    let path = temp_wav_path(name);
    generate_morse_wav(&path, text, wpm, freq, 44100, noise).expect("generate wav");
    let audio = load_audio_file(&path).expect("load wav");
    let _ = fs::remove_file(&path);

    let envelope = extract_envelope(&audio.samples, audio.sample_rate, None).expect("envelope");
    let segments = envelope_to_segments(&envelope, None);
    decode_segments(&segments, fixed_wpm).text
}

#[test]
fn decodes_sos_20wpm_700hz() {
    let decoded = decode_generated("sos", "SOS", 20.0, 700.0, 0.0);
    assert_eq!(decoded, "SOS");
}

#[test]
fn decodes_hello_world_123_15wpm_550hz() {
    let decoded = decode_generated("hello_world", "HELLO WORLD 123", 15.0, 550.0, 0.0);
    assert_eq!(decoded, "HELLO WORLD 123");
}

#[test]
fn decodes_rust_morse_decoder_30wpm_900hz() {
    let decoded = decode_generated("fast", "RUST MORSE DECODER", 30.0, 900.0, 0.0);
    assert_eq!(decoded, "RUST MORSE DECODER");
}

#[test]
fn decodes_sos_with_noise() {
    let decoded = decode_generated("noisy_sos", "SOS", 20.0, 700.0, 0.08);
    assert_eq!(decoded, "SOS");
}

#[test]
fn decodes_all_dots_and_all_dashes() {
    assert_eq!(decode_generated("all_e", "EEE", 20.0, 700.0, 0.0), "EEE");
    assert_eq!(decode_generated("all_o", "OOO", 20.0, 700.0, 0.0), "OOO");
    assert_eq!(
        decode_generated_with_wpm("all_t", "TTT", 20.0, 700.0, 0.0, Some(20.0)),
        "TTT"
    );
}

#[test]
fn live_decoder_streams_hello_world_123() {
    let path = temp_wav_path("live_stream");
    generate_morse_wav(&path, "HELLO WORLD 123", 20.0, 700.0, 44100, 0.0).expect("generate wav");
    let audio = load_audio_file(&path).expect("load wav");
    let _ = fs::remove_file(&path);

    let mut tracker = ToneTracker::new(audio.sample_rate, None, None, 0.02);
    let mut decoder = LiveTimingDecoder::new(tracker.hop_ms(), 20.0, true);
    let mut output = String::new();

    for chunk in audio.samples.chunks(512) {
        let frames = tracker.push_samples(chunk);
        for tone_on in frames {
            for ev in decoder.push_frame(tone_on) {
                match ev {
                    LiveEvent::Letter(ch) => output.push(ch),
                    LiveEvent::WordSpace => output.push(' '),
                    LiveEvent::Symbol(_) => {}
                }
            }
        }
    }

    for ev in decoder.flush() {
        match ev {
            LiveEvent::Letter(ch) => output.push(ch),
            LiveEvent::WordSpace => output.push(' '),
            LiveEvent::Symbol(_) => {}
        }
    }

    assert_eq!(output.trim(), "HELLO WORLD 123");
}

#[test]
fn live_decoder_handles_dash_dropout_and_agc_sag() {
    let path = temp_wav_path("live_agc_dropout");
    let sr = 44100;
    generate_morse_wav(&path, "SOS", 18.0, 625.0, sr, 0.0).expect("generate wav");
    let mut audio = load_audio_file(&path).expect("load wav");
    let _ = fs::remove_file(&path);

    // Find tone runs longer than 120 ms (the dashes of 'O'), attenuate the second half
    // to 22% amplitude (simulating Windows mic AGC), and insert a 10 ms zero dropout.
    let min_dash_samples = (sr as f32 * 0.120) as usize;
    let dropout_samples = (sr as f32 * 0.010) as usize;
    let mut i = 0;
    while i < audio.samples.len() {
        if audio.samples[i].abs() > 0.01 {
            let start = i;
            while i < audio.samples.len() && audio.samples[i].abs() > 0.01 {
                i += 1;
            }
            let len = i - start;
            if len >= min_dash_samples {
                let mid = start + len / 2;
                for s in &mut audio.samples[mid..i] {
                    *s *= 0.22;
                }
                let drop_start = mid.saturating_sub(dropout_samples / 2);
                let drop_end = (drop_start + dropout_samples).min(i);
                for s in &mut audio.samples[drop_start..drop_end] {
                    *s = 0.0;
                }
            }
        } else {
            i += 1;
        }
    }

    let mut tracker = ToneTracker::new(audio.sample_rate, None, None, 0.02);
    let mut decoder = LiveTimingDecoder::new(tracker.hop_ms(), 15.0, true);
    let mut output = String::new();

    for chunk in audio.samples.chunks(512) {
        let frames = tracker.push_samples(chunk);
        for tone_on in frames {
            for ev in decoder.push_frame(tone_on) {
                match ev {
                    LiveEvent::Letter(ch) => output.push(ch),
                    LiveEvent::WordSpace => output.push(' '),
                    LiveEvent::Symbol(_) => {}
                }
            }
        }
    }
    for ev in decoder.flush() {
        match ev {
            LiveEvent::Letter(ch) => output.push(ch),
            LiveEvent::WordSpace => output.push(' '),
            LiveEvent::Symbol(_) => {}
        }
    }

    assert_eq!(output.trim(), "SOS");
}

#[test]
fn live_decoder_locks_onto_non_default_freq_quickly() {
    let path = temp_wav_path("live_550hz");
    generate_morse_wav(&path, "SOS", 20.0, 550.0, 44100, 0.0).expect("generate wav");
    let audio = load_audio_file(&path).expect("load wav");
    let _ = fs::remove_file(&path);

    let mut tracker = ToneTracker::new(audio.sample_rate, None, None, 0.02);
    let mut decoder = LiveTimingDecoder::new(tracker.hop_ms(), 15.0, true);
    let mut output = String::new();

    for chunk in audio.samples.chunks(512) {
        let frames = tracker.push_samples(chunk);
        for tone_on in frames {
            for ev in decoder.push_frame(tone_on) {
                match ev {
                    LiveEvent::Letter(ch) => output.push(ch),
                    LiveEvent::WordSpace => output.push(' '),
                    LiveEvent::Symbol(_) => {}
                }
            }
        }
    }
    for ev in decoder.flush() {
        match ev {
            LiveEvent::Letter(ch) => output.push(ch),
            LiveEvent::WordSpace => output.push(' '),
            LiveEvent::Symbol(_) => {}
        }
    }

    assert_eq!(output.trim(), "SOS");
}

#[test]
fn live_decoder_decodes_fast_u571_from_15wpm_start() {
    let path = temp_wav_path("live_u571_32wpm");
    let text = "I AM U571 DESTROY ME";
    generate_morse_wav(&path, text, 32.0, 800.0, 44100, 0.0).expect("generate wav");
    let audio = load_audio_file(&path).expect("load wav");
    let _ = fs::remove_file(&path);

    let mut tracker = ToneTracker::new(audio.sample_rate, None, None, 0.02);
    let mut decoder = LiveTimingDecoder::new(tracker.hop_ms(), 15.0, true);
    let mut output = String::new();

    for chunk in audio.samples.chunks(512) {
        let frames = tracker.push_samples(chunk);
        for tone_on in frames {
            for ev in decoder.push_frame(tone_on) {
                match ev {
                    LiveEvent::Letter(ch) => output.push(ch),
                    LiveEvent::WordSpace => output.push(' '),
                    LiveEvent::Symbol(_) => {}
                }
            }
        }
    }
    for ev in decoder.flush() {
        match ev {
            LiveEvent::Letter(ch) => output.push(ch),
            LiveEvent::WordSpace => output.push(' '),
            LiveEvent::Symbol(_) => {}
        }
    }

    assert_eq!(output.trim(), text);
}

#[test]
fn decodes_u571_with_acoustic_pulse_stretch_bias() {
    use morse_decoder::dsp::Segment;
    use morse_decoder::morse::encode_char;

    let text = "I AM U571 DESTROY ME";
    let unit_ms = 37.0_f32;
    let bias_ms = 16.0_f32;

    let mut segments = Vec::new();
    let words: Vec<&str> = text.split_whitespace().collect();
    for (wi, word) in words.iter().enumerate() {
        let letters: Vec<&'static str> = word.chars().filter_map(encode_char).collect();
        for (li, code) in letters.iter().enumerate() {
            for (si, sym) in code.chars().enumerate() {
                let units = if sym == '.' { 1.0 } else { 3.0 };
                segments.push(Segment {
                    is_tone: true,
                    duration_ms: units * unit_ms + bias_ms,
                });
                if si + 1 < code.len() {
                    segments.push(Segment {
                        is_tone: false,
                        duration_ms: 1.0 * unit_ms - bias_ms,
                    });
                }
            }
            if li + 1 < letters.len() {
                segments.push(Segment {
                    is_tone: false,
                    duration_ms: 3.0 * unit_ms - bias_ms,
                });
            }
        }
        if wi + 1 < words.len() {
            segments.push(Segment {
                is_tone: false,
                duration_ms: 7.0 * unit_ms - bias_ms,
            });
        }
    }

    // Batch (`file`) decoder must cancel pulse-stretch bias cleanly.
    let batch = decode_segments(&segments, None);
    assert_eq!(batch.text, text);

    // Streaming (`live`) decoder starting at default 15 WPM must also decode cleanly.
    let hop_ms = 5.0_f32;
    let mut decoder = LiveTimingDecoder::new(hop_ms, 15.0, true);
    let mut live_out = String::new();
    for seg in &segments {
        let frames = (seg.duration_ms / hop_ms).round().max(1.0) as usize;
        for _ in 0..frames {
            for ev in decoder.push_frame(seg.is_tone) {
                match ev {
                    LiveEvent::Letter(ch) => live_out.push(ch),
                    LiveEvent::WordSpace => live_out.push(' '),
                    LiveEvent::Symbol(_) => {}
                }
            }
        }
    }
    for ev in decoder.flush() {
        match ev {
            LiveEvent::Letter(ch) => live_out.push(ch),
            LiveEvent::WordSpace => live_out.push(' '),
            LiveEvent::Symbol(_) => {}
        }
    }

    assert_eq!(live_out.trim(), text);
}

#[test]
fn generates_and_decodes_mp3_round_trip() {
    use morse_decoder::audio_file::generate_morse_mp3;

    let path = std::env::temp_dir().join(format!(
        "morse_decoder_mp3_round_trip_{}.mp3",
        std::process::id()
    ));
    let text = "HOLA MUNDO SOS";
    generate_morse_mp3(&path, text, 20.0, 700.0, 44100, 0.0).expect("generate mp3");

    let audio = load_audio_file(&path).expect("load mp3");
    let _ = fs::remove_file(&path);

    let envelope = extract_envelope(&audio.samples, audio.sample_rate, None).expect("envelope");
    let segments = envelope_to_segments(&envelope, None);
    let result = decode_segments(&segments, None);

    assert_eq!(result.text, text);
}

#[test]
fn decodes_sos_with_short_dashes_2x_ratio() {
    use morse_decoder::dsp::Segment;
    use morse_decoder::morse::encode_char;

    let text = "SOS SOS";
    let dot_ms = 110.0_f32;
    let dash_ms = 235.0_f32; // ~2.14x dot instead of ideal 3.0x
    let intra_off = 110.0_f32;
    let inter_off = 330.0_f32;
    let word_off = 770.0_f32;

    let mut segments = Vec::new();
    let words: Vec<&str> = text.split_whitespace().collect();
    for (wi, word) in words.iter().enumerate() {
        let letters: Vec<&'static str> = word.chars().filter_map(encode_char).collect();
        for (li, code) in letters.iter().enumerate() {
            for (si, sym) in code.chars().enumerate() {
                segments.push(Segment {
                    is_tone: true,
                    duration_ms: if sym == '.' { dot_ms } else { dash_ms },
                });
                if si + 1 < code.len() {
                    segments.push(Segment {
                        is_tone: false,
                        duration_ms: intra_off,
                    });
                }
            }
            if li + 1 < letters.len() {
                segments.push(Segment {
                    is_tone: false,
                    duration_ms: inter_off,
                });
            }
        }
        if wi + 1 < words.len() {
            segments.push(Segment {
                is_tone: false,
                duration_ms: word_off,
            });
        }
    }

    // Batch (`file`) decoder must NOT collapse to "EEE TTT EEE".
    let batch = decode_segments(&segments, None);
    assert_eq!(batch.text, text);

    // Streaming (`live`) decoder starting at default 15 WPM must also decode "SOS SOS".
    let hop_ms = 5.0_f32;
    let mut decoder = LiveTimingDecoder::new(hop_ms, 15.0, true);
    let mut live_out = String::new();
    for seg in &segments {
        let frames = (seg.duration_ms / hop_ms).round().max(1.0) as usize;
        for _ in 0..frames {
            for ev in decoder.push_frame(seg.is_tone) {
                match ev {
                    LiveEvent::Letter(ch) => live_out.push(ch),
                    LiveEvent::WordSpace => live_out.push(' '),
                    LiveEvent::Symbol(_) => {}
                }
            }
        }
    }
    for ev in decoder.flush() {
        match ev {
            LiveEvent::Letter(ch) => live_out.push(ch),
            LiveEvent::WordSpace => live_out.push(' '),
            LiveEvent::Symbol(_) => {}
        }
    }

    assert_eq!(live_out.trim(), text);
}
