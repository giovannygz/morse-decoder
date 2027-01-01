use std::f32::consts::PI;

use anyhow::{bail, Result};

/// Frame step size in milliseconds.
pub const HOP_MS: f32 = 5.0;
/// Analysis window size in milliseconds.
pub const WINDOW_MS: f32 = 15.0;
/// Default frequency scan range (Hz) for Morse tones.
pub const SCAN_MIN_HZ: f32 = 300.0;
pub const SCAN_MAX_HZ: f32 = 1200.0;
pub const SCAN_STEP_HZ: f32 = 25.0;
/// Minimum segment duration to reject clicks and short glitches.
const MIN_GLITCH_MS: f32 = 15.0;
/// Default fallback tone frequency (Hz).
const DEFAULT_FREQ_HZ: f32 = 700.0;
/// Maximum number of frames used when auto-detecting frequency from a file.
const MAX_SCAN_FRAMES: usize = 600;
/// How many tonal frames before locking onto the dominant tone frequency.
const LIVE_LOCK_FRAMES: usize = 4;
/// How many consecutive tonal frames a new frequency must win before switching after lock.
const LIVE_SWITCH_STREAK: usize = 8;

/// Computes a Hann window of length `len`.
pub fn hann_window(len: usize) -> Vec<f32> {
    if len <= 1 {
        return vec![1.0; len];
    }
    let denom = (len - 1) as f32;
    (0..len)
        .map(|i| 0.5 * (1.0 - (2.0 * PI * i as f32 / denom).cos()))
        .collect()
}

/// Computes the Hann-windowed Goertzel tone magnitude normalized by `2.0 / window_sum`.
/// For a full-scale sine wave of amplitude `A` at `target_freq`, the returned magnitude is ≈ `A`.
pub fn goertzel_magnitude(
    samples: &[f32],
    window: &[f32],
    window_sum: f64,
    sample_rate: f32,
    target_freq: f32,
) -> f32 {
    if samples.is_empty() || window.is_empty() || window_sum <= f64::EPSILON {
        return 0.0;
    }
    let len = samples.len().min(window.len());
    let omega = 2.0_f64 * std::f64::consts::PI * (target_freq as f64) / (sample_rate as f64);
    let coeff = 2.0_f64 * omega.cos();

    let mut s_prev = 0.0_f64;
    let mut s_prev2 = 0.0_f64;
    for i in 0..len {
        let x = (samples[i] * window[i]) as f64;
        let s = x + coeff * s_prev - s_prev2;
        s_prev2 = s_prev;
        s_prev = s;
    }

    let power = (s_prev * s_prev + s_prev2 * s_prev2 - coeff * s_prev * s_prev2).max(0.0);
    let mag = 2.0_f64 * power.sqrt() / window_sum;
    mag as f32
}

fn frame_rms(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum_sq: f64 = samples.iter().map(|&s| (s as f64) * (s as f64)).sum();
    (sum_sq / samples.len() as f64).sqrt() as f32
}

fn candidate_frequencies() -> Vec<f32> {
    let mut freqs = Vec::new();
    let mut f = SCAN_MIN_HZ;
    while f <= SCAN_MAX_HZ + 0.01 {
        freqs.push(f);
        f += SCAN_STEP_HZ;
    }
    freqs
}

fn percentile(sorted: &[f32], p: f32) -> f32 {
    if sorted.is_empty() {
        return 0.0;
    }
    let idx = ((sorted.len() - 1) as f32 * p.clamp(0.0, 1.0)).round() as usize;
    sorted[idx.min(sorted.len() - 1)]
}

/// Scans `SCAN_MIN_HZ..=SCAN_MAX_HZ` across sampled active frames and returns the dominant tone frequency.
pub fn detect_dominant_frequency(samples: &[f32], sample_rate: u32) -> Option<f32> {
    let sr = sample_rate as f32;
    let window_len = ((sr * WINDOW_MS / 1000.0).round() as usize).max(16);
    let hop_len = ((sr * HOP_MS / 1000.0).round() as usize).max(1);
    if samples.len() < window_len {
        return None;
    }

    let total_frames = (samples.len() - window_len) / hop_len + 1;
    let stride = (total_frames / MAX_SCAN_FRAMES).max(1);

    let mut frame_starts = Vec::new();
    let mut frame_energies = Vec::new();
    let mut idx = 0;
    while idx < total_frames {
        let start = idx * hop_len;
        let rms = frame_rms(&samples[start..start + window_len]);
        frame_starts.push(start);
        frame_energies.push(rms);
        idx += stride;
    }

    let mut sorted_rms = frame_energies.clone();
    sorted_rms.sort_by(|a, b| a.total_cmp(b));
    let max_rms = *sorted_rms.last().unwrap_or(&0.0);
    if max_rms < 1e-4 {
        return None;
    }

    // Ignore near-silent frames so noise floor doesn't drown out short Morse dits.
    let active_cutoff = (max_rms * 0.25).max(percentile(&sorted_rms, 0.50));
    let active_starts: Vec<usize> = frame_starts
        .into_iter()
        .zip(frame_energies)
        .filter(|&(_, rms)| rms >= active_cutoff)
        .map(|(start, _)| start)
        .collect();

    if active_starts.is_empty() {
        return None;
    }

    let window = hann_window(window_len);
    let window_sum: f64 = window.iter().map(|&w| w as f64).sum();
    let freqs = candidate_frequencies();

    let mut freq_scores = Vec::with_capacity(freqs.len());
    let mut mags_buf = Vec::with_capacity(active_starts.len());

    for &freq in &freqs {
        mags_buf.clear();
        for &start in &active_starts {
            let m = goertzel_magnitude(
                &samples[start..start + window_len],
                &window,
                window_sum,
                sr,
                freq,
            );
            mags_buf.push(m);
        }
        mags_buf.sort_by(|a, b| a.total_cmp(b));
        let score = percentile(&mags_buf, 0.90);
        freq_scores.push((freq, score));
    }

    let mut score_vals: Vec<f32> = freq_scores.iter().map(|&(_, s)| s).collect();
    score_vals.sort_by(|a, b| a.total_cmp(b));
    let median_bg = percentile(&score_vals, 0.50).max(1e-6);

    let (best_freq, best_score) = freq_scores
        .into_iter()
        .max_by(|a, b| a.1.total_cmp(&b.1))?;

    if best_score / median_bg < 1.5 && best_score < 0.01 {
        return None;
    }
    Some(best_freq)
}

/// Time-aligned Goertzel magnitude envelope for an audio buffer.
pub struct FrameEnvelope {
    pub hop_ms: f32,
    pub magnitudes: Vec<f32>,
    pub detected_freq: f32,
}

/// Extracts the tone magnitude envelope from mono audio samples.
pub fn extract_envelope(
    samples: &[f32],
    sample_rate: u32,
    freq: Option<f32>,
) -> Result<FrameEnvelope> {
    if sample_rate == 0 {
        bail!("Sample rate must be greater than 0");
    }
    let sr = sample_rate as f32;
    let window_len = ((sr * WINDOW_MS / 1000.0).round() as usize).max(16);
    let hop_len = ((sr * HOP_MS / 1000.0).round() as usize).max(1);
    if samples.len() < window_len {
        bail!(
            "Audio is too short ({} samples) for analysis window ({} samples)",
            samples.len(),
            window_len
        );
    }

    let detected_freq = match freq {
        Some(f) => f,
        None => detect_dominant_frequency(samples, sample_rate).unwrap_or(DEFAULT_FREQ_HZ),
    };

    let window = hann_window(window_len);
    let window_sum: f64 = window.iter().map(|&w| w as f64).sum();
    let total_frames = (samples.len() - window_len) / hop_len + 1;
    let mut magnitudes = Vec::with_capacity(total_frames);

    for i in 0..total_frames {
        let start = i * hop_len;
        let mag = goertzel_magnitude(
            &samples[start..start + window_len],
            &window,
            window_sum,
            sr,
            detected_freq,
        );
        magnitudes.push(mag);
    }

    let hop_ms = (hop_len as f32) * 1000.0 / sr;
    Ok(FrameEnvelope {
        hop_ms,
        magnitudes,
        detected_freq,
    })
}

/// A contiguous tone-on or silence segment measured in milliseconds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Segment {
    pub is_tone: bool,
    pub duration_ms: f32,
}

/// Converts a Goertzel magnitude envelope into clean tone/silence segments using hysteresis.
pub fn envelope_to_segments(
    envelope: &FrameEnvelope,
    manual_threshold: Option<f32>,
) -> Vec<Segment> {
    if envelope.magnitudes.is_empty() {
        return Vec::new();
    }

    let (high_thresh, low_thresh) = match manual_threshold {
        Some(t) => (t, t * 0.7),
        None => {
            let mut sorted = envelope.magnitudes.clone();
            sorted.sort_by(|a, b| a.total_cmp(b));
            let noise_floor = percentile(&sorted, 0.15);
            let peak = percentile(&sorted, 0.95);
            if peak < 0.005 || peak < noise_floor * 1.8 {
                return Vec::new();
            }
            let high = noise_floor + 0.45 * (peak - noise_floor);
            let low = noise_floor + 0.25 * (peak - noise_floor);
            (high, low)
        }
    };

    // Schmitt-trigger hysteresis
    let mut raw: Vec<Segment> = Vec::new();
    let mut in_tone = false;
    for &mag in &envelope.magnitudes {
        if !in_tone && mag >= high_thresh {
            in_tone = true;
        } else if in_tone && mag < low_thresh {
            in_tone = false;
        }
        if let Some(last) = raw.last_mut() {
            if last.is_tone == in_tone {
                last.duration_ms += envelope.hop_ms;
                continue;
            }
        }
        raw.push(Segment {
            is_tone: in_tone,
            duration_ms: envelope.hop_ms,
        });
    }

    // Filter out short glitches and merge neighboring identical states.
    let mut cleaned: Vec<Segment> = Vec::new();
    for seg in raw {
        if seg.duration_ms < MIN_GLITCH_MS {
            if let Some(last) = cleaned.last_mut() {
                last.duration_ms += seg.duration_ms;
            }
            continue;
        }
        if let Some(last) = cleaned.last_mut() {
            if last.is_tone == seg.is_tone {
                last.duration_ms += seg.duration_ms;
                continue;
            }
        }
        cleaned.push(seg);
    }

    // Trim leading and trailing silence.
    while cleaned.first().is_some_and(|s| !s.is_tone) {
        cleaned.remove(0);
    }
    while cleaned.last().is_some_and(|s| !s.is_tone) {
        cleaned.pop();
    }

    cleaned
}

/// Per-hop diagnostic telemetry emitted by [`ToneTracker::push_samples_detailed`].
#[derive(Debug, Clone, Copy)]
pub struct FrameTelemetry {
    pub wave_min: f32,
    pub wave_max: f32,
    pub tone_mag: f32,
    pub high_thresh: f32,
    pub low_thresh: f32,
    pub tone_on: bool,
}

/// Real-time frame-by-frame tone detector for live microphone streaming.
pub struct ToneTracker {
    sample_rate: f32,
    window_len: usize,
    hop_len: usize,
    hop_ms: f32,
    hann: Vec<f32>,
    hann_sum: f64,
    fixed_freq: Option<f32>,
    locked_freq: f32,
    noise_floor: f32,
    peak_level: f32,
    min_amplitude: f32,
    manual_threshold: Option<f32>,
    in_tone: bool,
    pending_samples: Vec<f32>,
    candidates: Vec<f32>,
    scan_scores: Vec<f32>,
    freq_locked: bool,
    tonal_frames_seen: usize,
    switch_candidate_idx: Option<usize>,
    switch_streak: usize,
    last_mag: f32,
}

impl ToneTracker {
    pub fn new(
        sample_rate: u32,
        fixed_freq: Option<f32>,
        manual_threshold: Option<f32>,
        min_amplitude: f32,
    ) -> Self {
        let sr = sample_rate.max(1) as f32;
        let window_len = ((sr * WINDOW_MS / 1000.0).round() as usize).max(16);
        let hop_len = ((sr * HOP_MS / 1000.0).round() as usize).max(1);
        let hop_ms = (hop_len as f32) * 1000.0 / sr;
        let hann = hann_window(window_len);
        let hann_sum: f64 = hann.iter().map(|&w| w as f64).sum();
        let candidates = candidate_frequencies();
        let scan_scores = vec![0.0; candidates.len()];

        Self {
            sample_rate: sr,
            window_len,
            hop_len,
            hop_ms,
            hann,
            hann_sum,
            fixed_freq,
            locked_freq: fixed_freq.unwrap_or(DEFAULT_FREQ_HZ),
            noise_floor: 0.0,
            peak_level: min_amplitude * 2.0,
            min_amplitude: min_amplitude.max(0.001),
            manual_threshold,
            in_tone: false,
            pending_samples: Vec::with_capacity(window_len * 2),
            candidates,
            scan_scores,
            freq_locked: fixed_freq.is_some(),
            tonal_frames_seen: 0,
            switch_candidate_idx: None,
            switch_streak: 0,
            last_mag: 0.0,
        }
    }

    pub fn hop_ms(&self) -> f32 {
        self.hop_ms
    }

    pub fn locked_freq(&self) -> f32 {
        self.locked_freq
    }

    pub fn current_mag(&self) -> f32 {
        self.last_mag
    }

    pub fn noise_floor(&self) -> f32 {
        self.noise_floor
    }

    pub fn in_tone(&self) -> bool {
        self.in_tone
    }

    /// Feeds new mono audio samples and returns one tone-on/off flag per completed hop frame.
    pub fn push_samples(&mut self, samples: &[f32]) -> Vec<bool> {
        self.push_samples_detailed(samples)
            .into_iter()
            .map(|t| t.tone_on)
            .collect()
    }

    /// Feeds new mono audio samples and returns waveform and detection telemetry per completed hop frame.
    pub fn push_samples_detailed(&mut self, samples: &[f32]) -> Vec<FrameTelemetry> {
        self.pending_samples.extend_from_slice(samples);
        let mut results = Vec::new();
        let mut offset = 0;
        let mut frame_mags = vec![0.0_f32; self.candidates.len()];
        let mut sorted_mags = vec![0.0_f32; self.candidates.len()];

        while self.pending_samples.len().saturating_sub(offset) >= self.window_len {
            let frame = &self.pending_samples[offset..offset + self.window_len];
            let rms = frame_rms(frame);

            let hop_end = (offset + self.hop_len).min(self.pending_samples.len());
            let mut wave_min = f32::INFINITY;
            let mut wave_max = f32::NEG_INFINITY;
            for &s in &self.pending_samples[offset..hop_end] {
                if s < wave_min {
                    wave_min = s;
                }
                if s > wave_max {
                    wave_max = s;
                }
            }
            if !wave_min.is_finite() {
                wave_min = 0.0;
                wave_max = 0.0;
            }

            // Auto-lock onto a prominent tonal peak when no fixed frequency is provided.
            if self.fixed_freq.is_none() && rms >= self.min_amplitude {
                let mut frame_best_idx = 0usize;
                let mut frame_best_mag = 0.0_f32;
                for (i, &freq) in self.candidates.iter().enumerate() {
                    let m = goertzel_magnitude(
                        frame,
                        &self.hann,
                        self.hann_sum,
                        self.sample_rate,
                        freq,
                    );
                    frame_mags[i] = m;
                    sorted_mags[i] = m;
                    if m > frame_best_mag {
                        frame_best_mag = m;
                        frame_best_idx = i;
                    }
                }
                sorted_mags.sort_by(|a, b| a.total_cmp(b));
                let frame_median_mag = percentile(&sorted_mags, 0.50);
                let is_tonal = frame_best_mag >= self.min_amplitude
                    && frame_best_mag >= frame_median_mag * 3.0;

                if is_tonal {
                    let alpha = if self.freq_locked { 0.2 } else { 0.5 };
                    for (i, &m) in frame_mags.iter().enumerate() {
                        self.scan_scores[i] = self.scan_scores[i] * (1.0 - alpha) + m * alpha;
                    }
                    self.tonal_frames_seen += 1;

                    if !self.freq_locked {
                        // Track immediately on frame 1 so the first dot/dash is not lost.
                        self.locked_freq = self.candidates[frame_best_idx];
                        if self.tonal_frames_seen >= LIVE_LOCK_FRAMES {
                            if let Some((best_idx, _)) = self
                                .scan_scores
                                .iter()
                                .enumerate()
                                .max_by(|a, b| a.1.total_cmp(b.1))
                            {
                                self.locked_freq = self.candidates[best_idx];
                            }
                            self.freq_locked = true;
                        }
                    } else if let Some((best_idx, &best_score)) = self
                        .scan_scores
                        .iter()
                        .enumerate()
                        .max_by(|a, b| a.1.total_cmp(b.1))
                    {
                        let locked_idx = self
                            .candidates
                            .iter()
                            .position(|&f| (f - self.locked_freq).abs() < 1e-3)
                            .unwrap_or(best_idx);
                        let locked_score = self.scan_scores[locked_idx];
                        if best_idx != locked_idx && best_score > locked_score * 1.2 {
                            if self.switch_candidate_idx == Some(best_idx) {
                                self.switch_streak += 1;
                            } else {
                                self.switch_candidate_idx = Some(best_idx);
                                self.switch_streak = 1;
                            }
                            if self.switch_streak >= LIVE_SWITCH_STREAK {
                                self.locked_freq = self.candidates[best_idx];
                                self.switch_candidate_idx = None;
                                self.switch_streak = 0;
                            }
                        } else {
                            self.switch_candidate_idx = None;
                            self.switch_streak = 0;
                        }
                    }
                }
            }

            let mag = goertzel_magnitude(
                frame,
                &self.hann,
                self.hann_sum,
                self.sample_rate,
                self.locked_freq,
            );
            self.last_mag = mag;

            // Update adaptive noise floor only downward or when not in a tone,
            // so long dashes do not raise the noise floor.
            if self.noise_floor == 0.0 || mag < self.noise_floor {
                self.noise_floor = self.noise_floor * 0.85 + mag * 0.15;
            } else if !self.in_tone {
                self.noise_floor = self.noise_floor * 0.995 + mag * 0.005;
            }

            if mag > self.peak_level {
                self.peak_level = self.peak_level * 0.5 + mag * 0.5;
            } else {
                self.peak_level = (self.peak_level * 0.995).max(self.min_amplitude * 2.0);
            }

            let (high_thresh, low_thresh) = match self.manual_threshold {
                Some(t) => (t, t * 0.6),
                None => {
                    let floor = self.noise_floor;
                    let peak = self.peak_level.max(self.min_amplitude * 2.0);
                    let high = (floor + 0.30 * (peak - floor))
                        .max(self.min_amplitude)
                        .max(floor * 3.0);
                    let low = (floor + 0.12 * (peak - floor))
                        .max(self.min_amplitude * 0.5)
                        .max(floor * 1.8)
                        .min(high * 0.85);
                    (high, low)
                }
            };

            if !self.in_tone && mag >= high_thresh {
                self.in_tone = true;
            } else if self.in_tone && mag < low_thresh {
                self.in_tone = false;
            }

            results.push(FrameTelemetry {
                wave_min,
                wave_max,
                tone_mag: mag,
                high_thresh,
                low_thresh,
                tone_on: self.in_tone,
            });
            offset += self.hop_len;
        }

        if offset > 0 {
            self.pending_samples.drain(0..offset);
        }

        results
    }
}
