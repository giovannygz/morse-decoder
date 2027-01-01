use std::io::{self, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, Stream, StreamConfig};

use crate::dsp::ToneTracker;
use crate::timing::{LiveEvent, LiveTimingDecoder};

#[cfg(windows)]
fn enable_virtual_terminal() {
    const STD_OUTPUT_HANDLE: u32 = -11i32 as u32;
    const ENABLE_VIRTUAL_TERMINAL_PROCESSING: u32 = 0x0004;
    const INVALID_HANDLE_VALUE: isize = -1;

    #[link(name = "kernel32")]
    extern "system" {
        fn GetStdHandle(n_std_handle: u32) -> isize;
        fn GetConsoleMode(h_console_handle: isize, lp_mode: *mut u32) -> i32;
        fn SetConsoleMode(h_console_handle: isize, dw_mode: u32) -> i32;
    }

    unsafe {
        let handle = GetStdHandle(STD_OUTPUT_HANDLE);
        if handle == 0 || handle == INVALID_HANDLE_VALUE {
            return;
        }
        let mut mode: u32 = 0;
        if GetConsoleMode(handle, &mut mode) != 0 {
            let _ = SetConsoleMode(handle, mode | ENABLE_VIRTUAL_TERMINAL_PROCESSING);
        }
    }
}

#[cfg(not(windows))]
fn enable_virtual_terminal() {}

/// Lists the names of available audio input devices.
pub fn list_input_devices() -> Result<Vec<String>> {
    let host = cpal::default_host();
    let devices = host
        .input_devices()
        .context("Failed to enumerate audio input devices")?;
    let mut names = Vec::new();
    for dev in devices {
        let name = dev
            .description()
            .map(|d| d.name().to_string())
            .unwrap_or_else(|_| "Unknown device".to_string());
        names.push(name);
    }
    Ok(names)
}

/// Configuration options for real-time microphone decoding.
pub struct LiveConfig {
    pub device_name: Option<String>,
    pub freq: Option<f32>,
    pub wpm: f32,
    pub fixed_wpm: bool,
    pub threshold: Option<f32>,
    pub min_amplitude: f32,
    pub show_morse: bool,
    pub meter: bool,
    pub verbose: bool,
}

/// Two-line live display rendering Morse symbols on line 1 and decoded text on line 2.
pub struct TwoLineDisplay {
    morse_line: String,
    text_line: String,
    has_drawn: bool,
    drawn_lines: usize,
    meter_line: Option<String>,
}

impl Default for TwoLineDisplay {
    fn default() -> Self {
        Self::new()
    }
}

impl TwoLineDisplay {
    pub fn new() -> Self {
        Self {
            morse_line: String::new(),
            text_line: String::new(),
            has_drawn: false,
            drawn_lines: 0,
            meter_line: None,
        }
    }

    pub fn morse_line(&self) -> &str {
        &self.morse_line
    }

    pub fn text_line(&self) -> &str {
        &self.text_line
    }

    pub fn set_meter_line(&mut self, line: Option<String>) {
        self.meter_line = line;
    }

    /// Appends a decoded live event to the current two-line block.
    pub fn push_event(&mut self, ev: LiveEvent) {
        match ev {
            LiveEvent::Symbol(sym) => {
                self.morse_line.push(sym);
            }
            LiveEvent::Letter(ch) => {
                self.morse_line.push(' ');
                self.text_line.push(ch);
            }
            LiveEvent::WordSpace => {
                self.morse_line.push_str("/ ");
                self.text_line.push(' ');
            }
        }
    }

    /// Returns true if the block should wrap to a new two-line pair after `ev`.
    pub fn should_commit_block(&self, ev: LiveEvent) -> bool {
        (ev == LiveEvent::WordSpace && self.morse_line.len() >= 56)
            || (matches!(ev, LiveEvent::Letter(_)) && self.morse_line.len() >= 72)
    }

    /// Redraws the active 2-line (or 3-line with meter) block in place.
    pub fn render<W: Write>(&mut self, out: &mut W) -> io::Result<()> {
        if self.has_drawn && self.drawn_lines > 1 {
            write!(out, "\x1b[{}A\r", self.drawn_lines - 1)?;
        } else if self.has_drawn {
            write!(out, "\r")?;
        }

        if self.has_drawn {
            write!(out, "\x1b[2K")?;
        }
        write!(out, "Morse: {}\r\n", self.morse_line.trim_end())?;

        if self.has_drawn {
            write!(out, "\x1b[2K")?;
        }
        write!(out, "Texto: {}", self.text_line.trim_end())?;
        let mut lines = 2usize;

        if let Some(meter) = &self.meter_line {
            write!(out, "\r\n")?;
            if self.has_drawn {
                write!(out, "\x1b[2K")?;
            }
            write!(out, "{meter}")?;
            lines = 3;
        }

        self.has_drawn = true;
        self.drawn_lines = lines;
        out.flush()
    }

    /// Commits the current block and resets buffers so the next events start on a fresh block.
    pub fn commit_block<W: Write>(&mut self, out: &mut W) -> io::Result<()> {
        if self.has_drawn && self.meter_line.is_some() {
            // Erase the meter line before committing the clean 2-line block.
            write!(out, "\r\x1b[2K\x1b[1A\r\n\r\n")?;
        } else {
            write!(out, "\r\n\r\n")?;
        }
        self.morse_line.clear();
        self.text_line.clear();
        self.has_drawn = false;
        self.drawn_lines = 0;
        out.flush()
    }

    /// Leaves the terminal cursor cleanly below the last rendered block.
    pub fn finish<W: Write>(&mut self, out: &mut W) -> io::Result<()> {
        if self.has_drawn {
            write!(out, "\r\n")?;
            self.has_drawn = false;
            self.drawn_lines = 0;
            out.flush()?;
        }
        Ok(())
    }
}

fn format_meter(tracker: &ToneTracker, decoder: &LiveTimingDecoder) -> String {
    let badge = if tracker.in_tone() {
        "[TONO]"
    } else {
        "[    ]"
    };
    format!(
        "{badge} freq: {:>4.0} Hz | nivel: {:.3} | ruido: {:.3} | WPM: {:.1}",
        tracker.locked_freq(),
        tracker.current_mag(),
        tracker.noise_floor(),
        decoder.current_wpm()
    )
}

fn build_input_stream<T, F>(
    device: &cpal::Device,
    config: &StreamConfig,
    channels: usize,
    tx: mpsc::Sender<Vec<f32>>,
    to_f32: F,
) -> Result<Stream>
where
    T: cpal::SizedSample,
    F: Fn(T) -> f32 + Send + 'static,
{
    let err_fn = |err| eprintln!("Audio input stream error: {err}");
    let stream = device
        .build_input_stream(
            *config,
            move |data: &[T], _: &cpal::InputCallbackInfo| {
                let mut mono = Vec::with_capacity(data.len() / channels.max(1));
                for frame in data.chunks(channels.max(1)) {
                    let sum: f32 = frame.iter().map(|&s| to_f32(s)).sum();
                    mono.push(sum / frame.len() as f32);
                }
                let _ = tx.send(mono);
            },
            err_fn,
            None,
        )
        .context("Failed to build audio input stream")?;
    Ok(stream)
}

/// Active microphone capture handle delivering mono `f32` audio chunks over a channel.
pub struct LiveCapture {
    _stream: Stream,
    pub rx: mpsc::Receiver<Vec<f32>>,
    pub sample_rate: u32,
    pub channels: usize,
    pub device_name: String,
}

/// Starts capturing mono `f32` audio from the specified (or default) input device.
pub fn start_input_capture(device_name: Option<&str>) -> Result<LiveCapture> {
    let host = cpal::default_host();
    let device = match device_name {
        Some(target) => {
            let lower = target.to_lowercase();
            let mut found = None;
            for dev in host
                .input_devices()
                .context("Failed to enumerate input devices")?
            {
                let name = dev
                    .description()
                    .map(|d| d.name().to_string())
                    .unwrap_or_default();
                if name.to_lowercase().contains(&lower) {
                    found = Some(dev);
                    break;
                }
            }
            match found {
                Some(d) => d,
                None => bail!(
                    "No input device matching '{target}' found. Use `devices` to list available inputs."
                ),
            }
        }
        None => host
            .default_input_device()
            .context("No default audio input device found")?,
    };

    let dev_name = device
        .description()
        .map(|d| d.name().to_string())
        .unwrap_or_else(|_| "Unknown".to_string());
    let supported_cfg = device
        .default_input_config()
        .context("Failed to get default input stream configuration")?;
    let sample_format = supported_cfg.sample_format();
    let stream_cfg: StreamConfig = supported_cfg.into();
    let sample_rate = stream_cfg.sample_rate;
    let channels = stream_cfg.channels as usize;

    let (tx, rx) = mpsc::channel::<Vec<f32>>();
    let stream = match sample_format {
        SampleFormat::F32 => {
            build_input_stream::<f32, _>(&device, &stream_cfg, channels, tx, |s| s)?
        }
        SampleFormat::I16 => {
            build_input_stream::<i16, _>(&device, &stream_cfg, channels, tx, |s| {
                s as f32 / i16::MAX as f32
            })?
        }
        SampleFormat::U16 => {
            build_input_stream::<u16, _>(&device, &stream_cfg, channels, tx, |s| {
                (s as f32 / u16::MAX as f32) * 2.0 - 1.0
            })?
        }
        SampleFormat::I32 => {
            build_input_stream::<i32, _>(&device, &stream_cfg, channels, tx, |s| {
                s as f32 / i32::MAX as f32
            })?
        }
        SampleFormat::U8 => build_input_stream::<u8, _>(&device, &stream_cfg, channels, tx, |s| {
            (s as f32 / u8::MAX as f32) * 2.0 - 1.0
        })?,
        other => bail!("Unsupported sample format: {other:?}"),
    };

    stream
        .play()
        .context("Failed to start audio input stream")?;

    Ok(LiveCapture {
        _stream: stream,
        rx,
        sample_rate,
        channels,
        device_name: dev_name,
    })
}

/// Active native audio playback handle using `cpal` default output device.
pub struct NativeAudioPlayer {
    _stream: Stream,
    started_at: Instant,
    offset_secs: f32,
    duration_secs: f32,
    finished: Arc<AtomicBool>,
}

fn build_output_stream<T>(
    device: &cpal::Device,
    cfg: &StreamConfig,
    samples: Arc<Vec<f32>>,
    in_sr: f64,
    out_sr: f64,
    out_channels: usize,
    finished: Arc<AtomicBool>,
) -> Result<Stream>
where
    T: cpal::SizedSample + cpal::FromSample<f32>,
{
    let mut pos = 0.0_f64;
    let step = in_sr / out_sr.max(1.0);
    let len = samples.len();

    let stream = device
        .build_output_stream(
            *cfg,
            move |data: &mut [T], _| {
                let ch = out_channels.max(1);
                for frame in data.chunks_mut(ch) {
                    let sample_f32 = if len == 0 || pos >= len as f64 {
                        finished.store(true, Ordering::Relaxed);
                        0.0
                    } else {
                        let idx = pos as usize;
                        let frac = (pos - idx as f64) as f32;
                        let s0 = samples[idx];
                        let s1 = if idx + 1 < len { samples[idx + 1] } else { s0 };
                        pos += step;
                        s0 + (s1 - s0) * frac
                    };
                    let converted = T::from_sample(sample_f32.clamp(-1.0, 1.0));
                    for out in frame.iter_mut() {
                        *out = converted;
                    }
                }
            },
            move |err| {
                eprintln!("[audio output error] {err}");
            },
            None,
        )
        .context("Failed to build audio output stream")?;
    Ok(stream)
}

impl NativeAudioPlayer {
    pub fn play_samples_from(
        samples: &[f32],
        sample_rate: u32,
        start_offset_secs: f32,
    ) -> Result<Self> {
        if samples.is_empty() {
            bail!("No audio samples to play");
        }
        if sample_rate == 0 {
            bail!("Invalid sample rate (0 Hz)");
        }

        let total_duration_secs = samples.len() as f32 / sample_rate as f32;
        let clamped_offset = start_offset_secs.clamp(0.0, total_duration_secs);
        let start_sample = ((clamped_offset * sample_rate as f32).round() as usize)
            .min(samples.len().saturating_sub(1));
        let slice = Arc::new(samples[start_sample..].to_vec());
        let actual_offset_secs = start_sample as f32 / sample_rate as f32;

        let host = cpal::default_host();
        let device = host
            .default_output_device()
            .context("No default audio output device found")?;
        let supported_cfg = device
            .default_output_config()
            .context("Failed to get default output stream configuration")?;
        let sample_format = supported_cfg.sample_format();
        let stream_cfg: StreamConfig = supported_cfg.into();
        let out_sr = stream_cfg.sample_rate as f64;
        let out_channels = stream_cfg.channels as usize;
        let finished = Arc::new(AtomicBool::new(false));
        let in_sr = sample_rate as f64;

        let stream = match sample_format {
            SampleFormat::F32 => build_output_stream::<f32>(
                &device,
                &stream_cfg,
                slice,
                in_sr,
                out_sr,
                out_channels,
                Arc::clone(&finished),
            )?,
            SampleFormat::I16 => build_output_stream::<i16>(
                &device,
                &stream_cfg,
                slice,
                in_sr,
                out_sr,
                out_channels,
                Arc::clone(&finished),
            )?,
            SampleFormat::U16 => build_output_stream::<u16>(
                &device,
                &stream_cfg,
                slice,
                in_sr,
                out_sr,
                out_channels,
                Arc::clone(&finished),
            )?,
            SampleFormat::I32 => build_output_stream::<i32>(
                &device,
                &stream_cfg,
                slice,
                in_sr,
                out_sr,
                out_channels,
                Arc::clone(&finished),
            )?,
            SampleFormat::U8 => build_output_stream::<u8>(
                &device,
                &stream_cfg,
                slice,
                in_sr,
                out_sr,
                out_channels,
                Arc::clone(&finished),
            )?,
            other => bail!("Unsupported output sample format: {other:?}"),
        };

        stream
            .play()
            .context("Failed to start audio output stream")?;

        Ok(Self {
            _stream: stream,
            started_at: Instant::now(),
            offset_secs: actual_offset_secs,
            duration_secs: total_duration_secs,
            finished,
        })
    }

    pub fn is_finished(&self) -> bool {
        self.finished.load(Ordering::Relaxed)
    }

    pub fn elapsed_secs(&self) -> f32 {
        (self.offset_secs + self.started_at.elapsed().as_secs_f32()).min(self.duration_secs)
    }

    pub fn duration_secs(&self) -> f32 {
        self.duration_secs
    }
}

/// Runs the real-time microphone Morse code decoder until Ctrl+C is pressed.
pub fn run_live_decoder(cfg: LiveConfig) -> Result<()> {
    if cfg.show_morse || cfg.meter {
        enable_virtual_terminal();
    }

    let capture = start_input_capture(cfg.device_name.as_deref())?;
    let dev_name = capture.device_name.clone();
    let sample_rate = capture.sample_rate;
    let channels = capture.channels;

    let running = Arc::new(AtomicBool::new(true));
    let running_flag = Arc::clone(&running);
    let _ = ctrlc::set_handler(move || {
        running_flag.store(false, Ordering::SeqCst);
    });

    eprintln!(
        "Escuchando en '{}' ({} Hz, {} ch). Pulsa Ctrl+C para detener.",
        dev_name, sample_rate, channels
    );
    if cfg.verbose {
        eprintln!(
            "Configuración: freq={:?} Hz, wpm={} ({}), min_amplitude={}",
            cfg.freq,
            cfg.wpm,
            if cfg.fixed_wpm { "fijo" } else { "adaptativo" },
            cfg.min_amplitude
        );
    }

    let mut tracker = ToneTracker::new(sample_rate, cfg.freq, cfg.threshold, cfg.min_amplitude);
    let mut decoder = LiveTimingDecoder::new(tracker.hop_ms(), cfg.wpm, !cfg.fixed_wpm);
    let mut stdout = io::stdout();
    let mut display = TwoLineDisplay::new();
    let mut last_meter_update = Instant::now() - Duration::from_millis(200);

    let process_events = |events: Vec<LiveEvent>,
                          out: &mut io::Stdout,
                          disp: &mut TwoLineDisplay,
                          show_morse: bool| {
        if events.is_empty() {
            return;
        }
        if show_morse {
            for ev in events {
                disp.push_event(ev);
                if disp.should_commit_block(ev) {
                    let _ = disp.render(out);
                    let _ = disp.commit_block(out);
                }
            }
            if !disp.morse_line().is_empty() || !disp.text_line().is_empty() {
                let _ = disp.render(out);
            }
        } else {
            for ev in events {
                match ev {
                    LiveEvent::Letter(ch) => {
                        print!("{ch}");
                        let _ = out.flush();
                    }
                    LiveEvent::WordSpace => {
                        print!(" ");
                        let _ = out.flush();
                    }
                    LiveEvent::Symbol(_) => {}
                }
            }
        }
    };

    while running.load(Ordering::SeqCst) {
        match capture.rx.recv_timeout(Duration::from_millis(50)) {
            Ok(chunk) => {
                let frames = tracker.push_samples(&chunk);
                for tone_on in frames {
                    let events = decoder.push_frame(tone_on);
                    process_events(events, &mut stdout, &mut display, cfg.show_morse);
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }

        if cfg.meter && last_meter_update.elapsed() >= Duration::from_millis(100) {
            let meter_str = format_meter(&tracker, &decoder);
            if cfg.show_morse {
                display.set_meter_line(Some(meter_str));
                let _ = display.render(&mut stdout);
            } else {
                eprint!("\r\x1b[2K{meter_str}");
                let _ = io::stderr().flush();
            }
            last_meter_update = Instant::now();
        }
    }

    let tail = decoder.flush();
    if cfg.show_morse {
        display.set_meter_line(None);
        process_events(tail, &mut stdout, &mut display, true);
        let _ = display.finish(&mut stdout);
    } else {
        process_events(tail, &mut stdout, &mut display, false);
        if cfg.meter {
            eprintln!();
        }
        println!();
    }

    eprintln!(
        "Detenido. Frecuencia detectada: {:.0} Hz | Velocidad estimada: {:.1} WPM",
        tracker.locked_freq(),
        decoder.current_wpm()
    );

    drop(capture);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_line_display_formats_sos_hola() {
        let mut display = TwoLineDisplay::new();
        let events = [
            // S: ...
            LiveEvent::Symbol('.'),
            LiveEvent::Symbol('.'),
            LiveEvent::Symbol('.'),
            LiveEvent::Letter('S'),
            // O: ---
            LiveEvent::Symbol('-'),
            LiveEvent::Symbol('-'),
            LiveEvent::Symbol('-'),
            LiveEvent::Letter('O'),
            // S: ...
            LiveEvent::Symbol('.'),
            LiveEvent::Symbol('.'),
            LiveEvent::Symbol('.'),
            LiveEvent::Letter('S'),
            LiveEvent::WordSpace,
            // H: ....
            LiveEvent::Symbol('.'),
            LiveEvent::Symbol('.'),
            LiveEvent::Symbol('.'),
            LiveEvent::Symbol('.'),
            LiveEvent::Letter('H'),
            // O: ---
            LiveEvent::Symbol('-'),
            LiveEvent::Symbol('-'),
            LiveEvent::Symbol('-'),
            LiveEvent::Letter('O'),
            // L: .-..
            LiveEvent::Symbol('.'),
            LiveEvent::Symbol('-'),
            LiveEvent::Symbol('.'),
            LiveEvent::Symbol('.'),
            LiveEvent::Letter('L'),
            // A: .-
            LiveEvent::Symbol('.'),
            LiveEvent::Symbol('-'),
            LiveEvent::Letter('A'),
        ];

        for ev in events {
            display.push_event(ev);
        }

        let mut buf = Vec::new();
        display.render(&mut buf).expect("render");
        let output = String::from_utf8(buf).expect("utf8");
        assert_eq!(
            output,
            "Morse: ... --- ... / .... --- .-.. .-\r\nTexto: SOS HOLA"
        );
    }

    #[test]
    fn two_line_display_finish_without_draw_is_empty() {
        let mut display = TwoLineDisplay::new();
        let mut buf = Vec::new();
        display.finish(&mut buf).expect("finish");
        assert!(buf.is_empty());
    }
}
