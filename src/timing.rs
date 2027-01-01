use std::collections::VecDeque;

use crate::dsp::Segment;
use crate::morse::decode_symbol;

const DEFAULT_DOT_MS: f32 = 60.0; // 20 WPM
const MIN_GLITCH_MS: f32 = 15.0;
const RECENT_ON_CAP: usize = 30;
const RECENT_OFF_CAP: usize = 40;

/// Result of decoding a complete audio file's tone/silence segments.
#[derive(Debug, Clone)]
pub struct DecodeResult {
    pub text: String,
    pub morse: String,
    pub estimated_wpm: f32,
    pub dot_ms: f32,
}

#[derive(Debug, Clone, Copy)]
struct TimingParams {
    unit_ms: f32,
    dot_dash_cutoff: f32,
    inter_char_cutoff: f32,
    word_space_cutoff: f32,
}

/// Runs 1D 2-means clustering on durations.
/// Returns `(low_center, high_center)`.
fn two_means(values: &[f32]) -> (f32, f32) {
    let mut min_v = f32::INFINITY;
    let mut max_v = f32::NEG_INFINITY;
    for &v in values {
        if v < min_v {
            min_v = v;
        }
        if v > max_v {
            max_v = v;
        }
    }

    let mut c1 = min_v;
    let mut c2 = max_v;

    for _ in 0..20 {
        let mut sum1 = 0.0_f32;
        let mut cnt1 = 0_usize;
        let mut sum2 = 0.0_f32;
        let mut cnt2 = 0_usize;
        for &v in values {
            if (v - c1).abs() <= (v - c2).abs() {
                sum1 += v;
                cnt1 += 1;
            } else {
                sum2 += v;
                cnt2 += 1;
            }
        }
        if cnt1 > 0 {
            c1 = sum1 / cnt1 as f32;
        }
        if cnt2 > 0 {
            c2 = sum2 / cnt2 as f32;
        }
    }

    if c1 <= c2 {
        (c1, c2)
    } else {
        (c2, c1)
    }
}

/// Estimates the intra-character silence duration (`OFF_intra`) from gaps near `low_on`.
fn estimate_intra_off(off_durations: &[f32], low_on: f32) -> Option<f32> {
    let mut candidates: Vec<f32> = off_durations
        .iter()
        .copied()
        .filter(|&d| d >= 10.0 && d <= low_on * 1.5)
        .collect();
    if candidates.is_empty() {
        return None;
    }
    candidates.sort_by(|a, b| a.total_cmp(b));
    let idx = ((candidates.len() - 1) as f32 * 0.25).round() as usize;
    Some(candidates[idx.min(candidates.len() - 1)])
}

/// Estimates unit duration (`T`) and pulse-stretch bias (`Δ`) from ON/OFF clusters.
/// Only infers positive pulse stretching when actual intra-character OFF gaps are
/// meaningfully shorter than `low_on`, preventing shorter (~2×) dashes from collapsing `T`.
fn compute_unit_and_bias(low_on: f32, high_on: f32, off_durations: &[f32]) -> (f32, f32) {
    if let Some(off_low) = estimate_intra_off(off_durations, low_on) {
        if off_low < low_on * 0.85 {
            let unit_ms = ((low_on + off_low) * 0.5).clamp(15.0, 500.0);
            let bias_ms = ((low_on - off_low) * 0.5).clamp(0.0, 0.65 * unit_ms);
            return (unit_ms, bias_ms);
        }
    }

    let unit_ms = if high_on / low_on >= 2.5 {
        (low_on * 0.7 + (high_on / 3.0) * 0.3).clamp(15.0, 500.0)
    } else {
        low_on.clamp(15.0, 500.0)
    };
    (unit_ms, 0.0)
}

/// Refines the inter-character silence cutoff by clustering intra-char vs inter-char OFF gaps.
fn refine_inter_char_cutoff(off_durations: &[f32], unit_ms: f32, default_cutoff: f32) -> f32 {
    let short_offs: Vec<f32> = off_durations
        .iter()
        .copied()
        .filter(|&d| d > 0.0 && d < 4.2 * unit_ms)
        .collect();
    if short_offs.len() < 4 {
        return default_cutoff;
    }

    let (off_low, off_high) = two_means(&short_offs);
    if off_low > 0.0
        && off_high / off_low >= 1.7
        && (off_high - off_low) >= 20.0
        && off_low <= 1.6 * unit_ms
    {
        ((off_low + off_high) * 0.5).clamp(0.85 * unit_ms, 2.5 * unit_ms)
    } else {
        default_cutoff
    }
}

fn estimate_timing(
    on_durations: &[f32],
    off_durations: &[f32],
    fixed_wpm: Option<f32>,
) -> TimingParams {
    if let Some(wpm) = fixed_wpm {
        let unit_ms = 1200.0 / wpm.max(1.0);
        return TimingParams {
            unit_ms,
            dot_dash_cutoff: 2.0 * unit_ms,
            inter_char_cutoff: 2.0 * unit_ms,
            word_space_cutoff: 5.0 * unit_ms,
        };
    }

    if on_durations.is_empty() {
        return TimingParams {
            unit_ms: DEFAULT_DOT_MS,
            dot_dash_cutoff: 2.0 * DEFAULT_DOT_MS,
            inter_char_cutoff: 2.0 * DEFAULT_DOT_MS,
            word_space_cutoff: 5.0 * DEFAULT_DOT_MS,
        };
    }

    let (low_center, high_center) = two_means(on_durations);
    if low_center > 0.0 && high_center / low_center >= 1.65 && (high_center - low_center) >= 20.0 {
        let (unit_ms, bias_ms) = compute_unit_and_bias(low_center, high_center, off_durations);
        let dot_dash_cutoff = (low_center + high_center) * 0.5;
        let default_inter = (2.0 * unit_ms - bias_ms).clamp(0.85 * unit_ms, 2.5 * unit_ms);
        let inter_char_cutoff = refine_inter_char_cutoff(off_durations, unit_ms, default_inter);
        let word_space_cutoff = (5.0 * unit_ms - bias_ms).clamp(3.2 * unit_ms, 6.0 * unit_ms);

        return TimingParams {
            unit_ms,
            dot_dash_cutoff,
            inter_char_cutoff,
            word_space_cutoff,
        };
    }

    // Single-symbol case (e.g., all dots "EEE" or all dashes "OOO"/"TTT").
    let mean_on: f32 = on_durations.iter().sum::<f32>() / on_durations.len() as f32;
    let min_off = off_durations
        .iter()
        .copied()
        .min_by(|a, b| a.total_cmp(b));

    let unit_ms = match min_off {
        Some(gap) if gap > 0.0 => {
            if mean_on <= 1.8 * gap {
                mean_on
            } else {
                mean_on / 3.0
            }
        }
        _ => mean_on,
    };

    TimingParams {
        unit_ms,
        dot_dash_cutoff: 2.0 * unit_ms,
        inter_char_cutoff: 2.0 * unit_ms,
        word_space_cutoff: 5.0 * unit_ms,
    }
}

/// Estimates the duration of one Morse dot (`T`) in milliseconds.
pub fn estimate_dot_ms(on_durations: &[f32], off_durations: &[f32], fixed_wpm: Option<f32>) -> f32 {
    estimate_timing(on_durations, off_durations, fixed_wpm).unit_ms
}

/// Decodes a sequence of tone/silence segments into plain text and Morse notation.
pub fn decode_segments(segments: &[Segment], fixed_wpm: Option<f32>) -> DecodeResult {
    let on_durations: Vec<f32> = segments
        .iter()
        .filter(|s| s.is_tone)
        .map(|s| s.duration_ms)
        .collect();
    let off_durations: Vec<f32> = segments
        .iter()
        .filter(|s| !s.is_tone)
        .map(|s| s.duration_ms)
        .collect();

    if on_durations.is_empty() {
        return DecodeResult {
            text: String::new(),
            morse: String::new(),
            estimated_wpm: fixed_wpm.unwrap_or(1200.0 / DEFAULT_DOT_MS),
            dot_ms: fixed_wpm.map_or(DEFAULT_DOT_MS, |w| 1200.0 / w.max(1.0)),
        };
    }

    let timing = estimate_timing(&on_durations, &off_durations, fixed_wpm);

    let mut current_symbol = String::new();
    let mut text = String::new();
    let mut morse_words: Vec<Vec<String>> = vec![Vec::new()];

    let flush_symbol =
        |sym: &mut String, out_text: &mut String, words: &mut Vec<Vec<String>>| {
            if sym.is_empty() {
                return;
            }
            out_text.push(decode_symbol(sym));
            if let Some(w) = words.last_mut() {
                w.push(sym.clone());
            }
            sym.clear();
        };

    for seg in segments {
        if seg.is_tone {
            if seg.duration_ms < timing.dot_dash_cutoff {
                current_symbol.push('.');
            } else {
                current_symbol.push('-');
            }
        } else if seg.duration_ms >= timing.word_space_cutoff {
            flush_symbol(&mut current_symbol, &mut text, &mut morse_words);
            if !text.ends_with(' ') && !text.is_empty() {
                text.push(' ');
            }
            if morse_words.last().is_some_and(|w| !w.is_empty()) {
                morse_words.push(Vec::new());
            }
        } else if seg.duration_ms >= timing.inter_char_cutoff {
            flush_symbol(&mut current_symbol, &mut text, &mut morse_words);
        }
    }

    flush_symbol(&mut current_symbol, &mut text, &mut morse_words);

    let morse = morse_words
        .into_iter()
        .filter(|w| !w.is_empty())
        .map(|w| w.join(" "))
        .collect::<Vec<_>>()
        .join(" / ");

    DecodeResult {
        text: text.trim().to_string(),
        morse,
        estimated_wpm: 1200.0 / timing.unit_ms.max(1.0),
        dot_ms: timing.unit_ms,
    }
}

/// Events emitted by [`LiveTimingDecoder`] during real-time streaming.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LiveEvent {
    Symbol(char),
    Letter(char),
    WordSpace,
}

/// Streaming Morse timing decoder for live audio input.
pub struct LiveTimingDecoder {
    hop_ms: f32,
    unit_ms: f32,
    bias_ms: f32,
    dot_dash_cutoff_ms: f32,
    inter_char_cutoff_ms: f32,
    adaptive: bool,
    speed_locked: bool,
    recent_on_ms: VecDeque<f32>,
    recent_off_ms: VecDeque<f32>,
    in_tone: bool,
    state_ms: f32,
    pending_opposite_ms: f32,
    current_symbol: String,
    current_durations: Vec<f32>,
    word_space_emitted: bool,
    emitted_any: bool,
}

impl LiveTimingDecoder {
    pub fn new(hop_ms: f32, initial_wpm: f32, adaptive: bool) -> Self {
        let unit_ms = 1200.0 / initial_wpm.max(1.0);
        Self {
            hop_ms,
            unit_ms,
            bias_ms: 0.0,
            dot_dash_cutoff_ms: 2.0 * unit_ms,
            inter_char_cutoff_ms: 2.0 * unit_ms,
            adaptive,
            speed_locked: !adaptive,
            recent_on_ms: VecDeque::with_capacity(RECENT_ON_CAP),
            recent_off_ms: VecDeque::with_capacity(RECENT_OFF_CAP),
            in_tone: false,
            state_ms: 0.0,
            pending_opposite_ms: 0.0,
            current_symbol: String::new(),
            current_durations: Vec::new(),
            word_space_emitted: true,
            emitted_any: false,
        }
    }

    pub fn current_wpm(&self) -> f32 {
        1200.0 / self.unit_ms.max(1.0)
    }

    pub fn debounced_in_tone(&self) -> bool {
        self.in_tone
    }

    pub fn debounce_frames(&self) -> u64 {
        (self.debounce_ms() / self.hop_ms.max(0.1)).round() as u64
    }

    pub fn state_frames(&self) -> u64 {
        (self.state_ms / self.hop_ms.max(0.1)).round() as u64
    }

    fn dot_dash_cutoff(&self) -> f32 {
        self.dot_dash_cutoff_ms
    }

    fn word_space_cutoff(&self) -> f32 {
        (5.0 * self.unit_ms - self.bias_ms).clamp(3.2 * self.unit_ms, 6.0 * self.unit_ms)
    }

    fn debounce_ms(&self) -> f32 {
        (0.45 * self.unit_ms).clamp(10.0, MIN_GLITCH_MS)
    }

    fn refresh_inter_char_cutoff(&mut self) {
        let default_inter =
            (2.0 * self.unit_ms - self.bias_ms).clamp(0.85 * self.unit_ms, 2.5 * self.unit_ms);
        let offs: Vec<f32> = self.recent_off_ms.iter().copied().collect();
        self.inter_char_cutoff_ms = refine_inter_char_cutoff(&offs, self.unit_ms, default_inter);
    }

    fn recompute_speed_from_history(&mut self, allow_snap: bool) {
        if !self.adaptive || self.recent_on_ms.len() < 3 {
            return;
        }

        let vals: Vec<f32> = self.recent_on_ms.iter().copied().collect();
        let (low_center, high_center) = two_means(&vals);
        if low_center > 0.0 && high_center / low_center >= 1.65 && (high_center - low_center) >= 20.0
        {
            let offs: Vec<f32> = self.recent_off_ms.iter().copied().collect();
            let (est_unit, est_bias) = compute_unit_and_bias(low_center, high_center, &offs);
            let est_unit = est_unit.clamp(20.0, 400.0);
            let est_dot_dash = (low_center + high_center) * 0.5;
            if allow_snap && !self.speed_locked {
                // Snap immediately on the first clear dot+dash pair so fast Morse locks right away.
                self.unit_ms = est_unit;
                self.bias_ms = est_bias;
                self.dot_dash_cutoff_ms = est_dot_dash;
                self.speed_locked = true;
                // Reclassify the still-buffered current letter using the locked cutoff.
                let cutoff = self.dot_dash_cutoff();
                self.current_symbol.clear();
                for &d in &self.current_durations {
                    self.current_symbol
                        .push(if d < cutoff { '.' } else { '-' });
                }
            } else if self.speed_locked {
                self.unit_ms = self.unit_ms * 0.7 + est_unit * 0.3;
                self.bias_ms = self.bias_ms * 0.7 + est_bias * 0.3;
                self.dot_dash_cutoff_ms = self.dot_dash_cutoff_ms * 0.7 + est_dot_dash * 0.3;
            }
            self.refresh_inter_char_cutoff();
        }
    }

    fn update_dot_estimate(&mut self, duration_ms: f32) {
        if self.recent_on_ms.len() >= RECENT_ON_CAP {
            self.recent_on_ms.pop_front();
        }
        self.recent_on_ms.push_back(duration_ms);
        self.recompute_speed_from_history(true);
    }

    fn update_gap_estimate(&mut self, off_ms: f32) {
        if !self.adaptive || !(10.0..=2000.0).contains(&off_ms) {
            return;
        }
        if self.recent_off_ms.len() >= RECENT_OFF_CAP {
            self.recent_off_ms.pop_front();
        }
        self.recent_off_ms.push_back(off_ms);
        self.recompute_speed_from_history(false);
        self.refresh_inter_char_cutoff();
    }

    /// Processes a single tone-on/off frame decision and returns any decoded events.
    pub fn push_frame(&mut self, tone_on: bool) -> Vec<LiveEvent> {
        let mut events = Vec::new();
        let debounce = self.debounce_ms();

        if tone_on == self.in_tone {
            // Absorb any brief glitch that did not persist for debounce duration.
            if self.pending_opposite_ms > 0.0 {
                self.state_ms += self.pending_opposite_ms;
                self.pending_opposite_ms = 0.0;
            }
            self.state_ms += self.hop_ms;
            if !self.in_tone {
                if !self.current_symbol.is_empty() && self.state_ms >= self.inter_char_cutoff_ms {
                    let ch = decode_symbol(&self.current_symbol);
                    self.current_symbol.clear();
                    self.current_durations.clear();
                    self.emitted_any = true;
                    self.word_space_emitted = false;
                    events.push(LiveEvent::Letter(ch));
                }
                if self.emitted_any
                    && !self.word_space_emitted
                    && self.state_ms >= self.word_space_cutoff()
                {
                    self.word_space_emitted = true;
                    events.push(LiveEvent::WordSpace);
                }
            }
            return events;
        }

        // Require an opposite state to persist for debounce duration before confirming transition.
        self.pending_opposite_ms += self.hop_ms;
        if self.pending_opposite_ms < debounce {
            return events;
        }

        let prev_duration = self.state_ms;
        if self.in_tone {
            // Tone -> silence: classify dot vs dash.
            if prev_duration >= debounce {
                let sym = if prev_duration < self.dot_dash_cutoff() {
                    '.'
                } else {
                    '-'
                };
                self.current_symbol.push(sym);
                self.current_durations.push(prev_duration);
                self.update_dot_estimate(prev_duration);
                let emitted_sym = self.current_symbol.chars().last().unwrap_or(sym);
                events.push(LiveEvent::Symbol(emitted_sym));
            }
        } else {
            // Before speed locks, detect an early word space relative to the shortest pulse seen.
            if !self.speed_locked
                && self.emitted_any
                && !self.word_space_emitted
                && !self.recent_on_ms.is_empty()
            {
                let min_on = self
                    .recent_on_ms
                    .iter()
                    .copied()
                    .fold(f32::INFINITY, f32::min);
                if min_on > 0.0 && prev_duration >= 4.0 * min_on {
                    self.word_space_emitted = true;
                    events.push(LiveEvent::WordSpace);
                }
            }
            // Silence -> tone: refine OFF-gap clustering.
            self.update_gap_estimate(prev_duration);
        }

        self.in_tone = tone_on;
        self.state_ms = self.pending_opposite_ms;
        self.pending_opposite_ms = 0.0;
        events
    }

    /// Flushes any pending tone or buffered Morse symbol at the end of a stream.
    pub fn flush(&mut self) -> Vec<LiveEvent> {
        let mut events = Vec::new();
        let debounce = self.debounce_ms();
        if self.in_tone && self.state_ms >= debounce {
            let sym = if self.state_ms < self.dot_dash_cutoff() {
                '.'
            } else {
                '-'
            };
            self.current_symbol.push(sym);
            events.push(LiveEvent::Symbol(sym));
            self.in_tone = false;
            self.state_ms = 0.0;
            self.pending_opposite_ms = 0.0;
        }
        if !self.current_symbol.is_empty() {
            let ch = decode_symbol(&self.current_symbol);
            self.current_symbol.clear();
            self.current_durations.clear();
            self.emitted_any = true;
            events.push(LiveEvent::Letter(ch));
        }
        events
    }
}
