#[cfg(target_arch = "wasm32")]
use std::cell::RefCell;
use std::collections::VecDeque;
#[cfg(not(target_arch = "wasm32"))]
use std::path::PathBuf;
#[cfg(target_arch = "wasm32")]
use std::rc::Rc;
#[cfg(not(target_arch = "wasm32"))]
use std::time::Duration;

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, FontId, Frame, Layout, Margin, Pos2, Rect,
    RichText, ScrollArea, Sense, Stroke, StrokeKind, TextEdit, Vec2,
};

#[cfg(target_arch = "wasm32")]
use crate::audio_file::{
    encode_morse_mp3_bytes, encode_morse_wav_bytes, synthesize_morse_timed, SynthesizedMorse,
};
#[cfg(not(target_arch = "wasm32"))]
use crate::audio_file::{generate_morse_mp3, generate_morse_wav, load_audio_file};
use crate::audio_file::{load_audio_bytes, AudioData, MAX_AUDIO_BYTES};
use crate::dsp::{envelope_to_segments, extract_envelope, ToneTracker};
#[cfg(not(target_arch = "wasm32"))]
use crate::live::{list_input_devices, start_input_capture, LiveCapture, NativeAudioPlayer};
use crate::morse::encode_text;
use crate::timing::{decode_segments, LiveEvent, LiveTimingDecoder};
#[cfg(target_arch = "wasm32")]
use crate::web_platform::{
    request_audio_devices, start_web_capture, storage_get, storage_set, trigger_file_download,
    trigger_file_open, WebAudioPlayer, WebCaptureHandle, WebCaptureSlot, WebDevicesSlot,
    WebFileSlot, STORAGE_KEY_DEVICE_ID, STORAGE_KEY_DEVICE_LABEL, STORAGE_KEY_LANG,
    STORAGE_KEY_THEME,
};

const MAX_HISTORY_SECONDS: f32 = 60.0;
const MIN_WINDOW_SECONDS: f32 = 5.0;
const DEFAULT_WINDOW_SECONDS: f32 = 30.0;
const GEN_DEBOUNCE_SECS: f64 = 0.45;
const MOBILE_BREAKPOINT: f32 = 760.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
enum Language {
    Es,
    En,
}

#[derive(Clone, Copy)]
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
struct Strings {
    tab_live: &'static str,
    tab_generate: &'static str,
    tab_generate_short: &'static str,
    tab_file: &'static str,
    tab_file_short: &'static str,
    status_live: &'static str,
    status_idle: &'static str,
    theme_to_light: &'static str,
    theme_to_dark: &'static str,
    theme_short_light: &'static str,
    theme_short_dark: &'static str,

    audio_input: &'static str,
    no_devices: &'static str,
    refresh: &'static str,
    start_live: &'static str,
    stop: &'static str,
    clear: &'static str,
    auto_freq: &'static str,
    adaptive_wpm: &'static str,
    sensitivity: &'static str,
    manual_threshold: &'static str,
    chip_freq: &'static str,
    chip_vel: &'static str,
    chip_level: &'static str,
    chip_noise: &'static str,
    chip_state: &'static str,
    state_tone: &'static str,
    state_silence: &'static str,

    graph_title_prefix: &'static str,
    scale_label: &'static str,
    legend_wave: &'static str,
    legend_envelope: &'static str,
    legend_pulse: &'static str,
    legend_symbols: &'static str,
    band_wave: &'static str,
    band_pulse: &'static str,
    band_morse: &'static str,
    waiting_audio: &'static str,

    translation_title: &'static str,
    copy_morse: &'static str,
    copy_text: &'static str,
    label_morse: &'static str,
    label_text: &'static str,

    gen_title: &'static str,
    gen_subtitle: &'static str,
    gen_input_label: &'static str,
    gen_input_hint: &'static str,
    gen_preview_label: &'static str,
    gen_updating: &'static str,
    gen_duration_prefix: &'static str,
    gen_no_symbols: &'static str,
    gen_params_label: &'static str,
    gen_wpm_label: &'static str,
    gen_freq_label: &'static str,
    gen_sr_label: &'static str,
    gen_noise_label: &'static str,
    gen_play: &'static str,
    gen_stop_play: &'static str,
    gen_save_mp3: &'static str,
    gen_save_wav: &'static str,
    gen_copied_morse: &'static str,

    file_open_btn: &'static str,
    file_none: &'static str,
    file_auto_wpm: &'static str,
    file_redecode: &'static str,
    file_empty_hint: &'static str,
    file_chip_name: &'static str,
    file_chip_dur: &'static str,
    file_chip_audio: &'static str,
    file_chip_tone: &'static str,
    file_play: &'static str,
    file_pause: &'static str,
    file_drop_title: &'static str,
    file_drop_subtitle: &'static str,

    msg_capture_stopped: &'static str,
    msg_mic_disconnected: &'static str,
    msg_file_decoded: &'static str,
    #[cfg(target_arch = "wasm32")]
    msg_searching_devices: &'static str,
    #[cfg(target_arch = "wasm32")]
    msg_requesting_mic: &'static str,
    #[cfg(target_arch = "wasm32")]
    msg_select_file: &'static str,
    #[cfg(target_arch = "wasm32")]
    tone_dot: &'static str,
    #[cfg(target_arch = "wasm32")]
    tone_dash: &'static str,
    #[cfg(target_arch = "wasm32")]
    tone_pause: &'static str,
    #[cfg(target_arch = "wasm32")]
    gen_follow_playback: &'static str,
}

impl Strings {
    fn for_lang(lang: Language) -> &'static Self {
        match lang {
            Language::Es => &STRINGS_ES,
            Language::En => &STRINGS_EN,
        }
    }
}

const STRINGS_ES: Strings = Strings {
    tab_live: "En Vivo",
    tab_generate: "Texto a Morse (MP3)",
    tab_generate_short: "Texto a Morse",
    tab_file: "Archivo de Audio",
    tab_file_short: "Archivo",
    status_live: "● EN VIVO",
    status_idle: "○ INACTIVO",
    theme_to_light: "Tema: Claro",
    theme_to_dark: "Tema: Oscuro",
    theme_short_light: "Claro",
    theme_short_dark: "Oscuro",

    audio_input: "Entrada de audio:",
    no_devices: "Sin dispositivos",
    refresh: "Actualizar",
    start_live: "▶ Iniciar en Vivo",
    stop: "■ Detener",
    clear: "Limpiar",
    auto_freq: "Freq. auto",
    adaptive_wpm: "WPM adaptativo",
    sensitivity: "Sensibilidad:",
    manual_threshold: "Umbral manual",
    chip_freq: "FREC",
    chip_vel: "VEL",
    chip_level: "NIVEL",
    chip_noise: "RUIDO",
    chip_state: "ESTADO",
    state_tone: "TONO ACTIVO",
    state_silence: "SILENCIO",

    graph_title_prefix: "Gráfica en tiempo real — últimos",
    scale_label: "Escala:",
    legend_wave: "Onda",
    legend_envelope: "Envolvente Goertzel",
    legend_pulse: "Pulso ON/OFF",
    legend_symbols: "Puntos / Rayas",
    band_wave: "ONDA + GOERTZEL",
    band_pulse: "PULSO DETECTADO (ON/OFF)",
    band_morse: "PUNTOS / RAYAS / LETRAS",
    waiting_audio: "Esperando audio...",

    translation_title: "Traducción (2 líneas)",
    copy_morse: "Copiar Morse",
    copy_text: "Copiar Texto",
    label_morse: "Morse:",
    label_text: "Texto:",

    gen_title: "Convertir texto a código Morse y guardar audio (MP3 / WAV)",
    gen_subtitle: "Escribe tu mensaje abajo. La conversión a MP3 se realiza en Rust puro y seguro sin dependencias externas.",
    gen_input_label: "Texto de entrada",
    gen_input_hint: "Escribe el mensaje a convertir en Morse...",
    gen_preview_label: "Vista previa en Morse",
    gen_updating: "Actualizando...",
    gen_duration_prefix: "Duración aprox.:",
    gen_no_symbols: "(sin símbolos)",
    gen_params_label: "Parámetros de audio",
    gen_wpm_label: "Velocidad (WPM):",
    gen_freq_label: "Frecuencia del tono:",
    gen_sr_label: "Frecuencia de muestreo:",
    gen_noise_label: "Ruido de fondo:",
    gen_play: "▶ Reproducir",
    gen_stop_play: "■ Detener",
    gen_save_mp3: "Guardar como MP3...",
    gen_save_wav: "Guardar como WAV...",
    gen_copied_morse: "Código Morse copiado al portapapeles.",

    file_open_btn: "Abrir archivo de audio...",
    file_none: "Ningún archivo seleccionado",
    file_auto_wpm: "WPM auto",
    file_redecode: "Re-decodificar",
    file_empty_hint: "Abre o arrastra y suelta aquí un archivo MP3, WAV, OGG, FLAC o M4A para analizar su señal y decodificar el código Morse.",
    file_chip_name: "ARCHIVO",
    file_chip_dur: "DUR",
    file_chip_audio: "AUDIO",
    file_chip_tone: "TONO",
    file_play: "▶ Reproducir",
    file_pause: "⏸ Pausar",
    file_drop_title: "Suelta el archivo de audio aquí",
    file_drop_subtitle: "Formatos compatibles: MP3, WAV, OGG, FLAC, M4A, AAC",

    msg_capture_stopped: "Captura detenida.",
    msg_mic_disconnected: "Se perdió la conexión con el dispositivo de audio.",
    msg_file_decoded: "Archivo decodificado correctamente.",
    #[cfg(target_arch = "wasm32")]
    msg_searching_devices: "Buscando dispositivos de audio...",
    #[cfg(target_arch = "wasm32")]
    msg_requesting_mic: "Solicitando permiso de micrófono...",
    #[cfg(target_arch = "wasm32")]
    msg_select_file: "Selecciona un archivo de audio...",
    #[cfg(target_arch = "wasm32")]
    tone_dot: "PUNTO (.)",
    #[cfg(target_arch = "wasm32")]
    tone_dash: "RAYA (-)",
    #[cfg(target_arch = "wasm32")]
    tone_pause: "PAUSA",
    #[cfg(target_arch = "wasm32")]
    gen_follow_playback: "Seguir reproducción",
};

const STRINGS_EN: Strings = Strings {
    tab_live: "Live",
    tab_generate: "Text to Morse (MP3)",
    tab_generate_short: "Text to Morse",
    tab_file: "Audio File",
    tab_file_short: "Audio File",
    status_live: "● LIVE",
    status_idle: "○ IDLE",
    theme_to_light: "Theme: Light",
    theme_to_dark: "Theme: Dark",
    theme_short_light: "Light",
    theme_short_dark: "Dark",

    audio_input: "Audio input:",
    no_devices: "No devices",
    refresh: "Refresh",
    start_live: "▶ Start Live",
    stop: "■ Stop",
    clear: "Clear",
    auto_freq: "Auto freq",
    adaptive_wpm: "Adaptive WPM",
    sensitivity: "Sensitivity:",
    manual_threshold: "Manual threshold",
    chip_freq: "FREQ",
    chip_vel: "SPEED",
    chip_level: "LEVEL",
    chip_noise: "NOISE",
    chip_state: "STATE",
    state_tone: "TONE ACTIVE",
    state_silence: "SILENCE",

    graph_title_prefix: "Real-time graph — last",
    scale_label: "Scale:",
    legend_wave: "Wave",
    legend_envelope: "Goertzel envelope",
    legend_pulse: "ON/OFF pulse",
    legend_symbols: "Dots / Dashes",
    band_wave: "WAVE + GOERTZEL",
    band_pulse: "DETECTED PULSE (ON/OFF)",
    band_morse: "DOTS / DASHES / LETTERS",
    waiting_audio: "Waiting for audio...",

    translation_title: "Translation (2 lines)",
    copy_morse: "Copy Morse",
    copy_text: "Copy Text",
    label_morse: "Morse:",
    label_text: "Text:",

    gen_title: "Convert text to Morse code and save audio (MP3 / WAV)",
    gen_subtitle: "Type your message below. MP3 encoding runs in pure safe Rust with no external dependencies.",
    gen_input_label: "Input text",
    gen_input_hint: "Type the message to convert to Morse...",
    gen_preview_label: "Morse preview",
    gen_updating: "Updating...",
    gen_duration_prefix: "Est. duration:",
    gen_no_symbols: "(no symbols)",
    gen_params_label: "Audio parameters",
    gen_wpm_label: "Speed (WPM):",
    gen_freq_label: "Tone frequency:",
    gen_sr_label: "Sample rate:",
    gen_noise_label: "Background noise:",
    gen_play: "▶ Play",
    gen_stop_play: "■ Stop",
    gen_save_mp3: "Save as MP3...",
    gen_save_wav: "Save as WAV...",
    gen_copied_morse: "Morse code copied to clipboard.",

    file_open_btn: "Open audio file...",
    file_none: "No file selected",
    file_auto_wpm: "Auto WPM",
    file_redecode: "Re-decode",
    file_empty_hint: "Open or drag and drop an MP3, WAV, OGG, FLAC, or M4A file here to analyze its signal and decode Morse code.",
    file_chip_name: "FILE",
    file_chip_dur: "DUR",
    file_chip_audio: "AUDIO",
    file_chip_tone: "TONE",
    file_play: "▶ Play",
    file_pause: "⏸ Pause",
    file_drop_title: "Drop audio file here",
    file_drop_subtitle: "Supported formats: MP3, WAV, OGG, FLAC, M4A, AAC",

    msg_capture_stopped: "Capture stopped.",
    msg_mic_disconnected: "Connection to the audio device was lost.",
    msg_file_decoded: "Audio file decoded successfully.",
    #[cfg(target_arch = "wasm32")]
    msg_searching_devices: "Scanning audio devices...",
    #[cfg(target_arch = "wasm32")]
    msg_requesting_mic: "Requesting microphone permission...",
    #[cfg(target_arch = "wasm32")]
    msg_select_file: "Select an audio file...",
    #[cfg(target_arch = "wasm32")]
    tone_dot: "DOT (.)",
    #[cfg(target_arch = "wasm32")]
    tone_dash: "DASH (-)",
    #[cfg(target_arch = "wasm32")]
    tone_pause: "PAUSE",
    #[cfg(target_arch = "wasm32")]
    gen_follow_playback: "Follow playback",
};

#[derive(Clone, Copy)]
struct UiPalette {
    is_dark: bool,
    bg: Color32,
    panel_bg: Color32,
    card_bg: Color32,
    input_bg: Color32,
    plot_bg: Color32,
    hover_bg: Color32,
    active_bg: Color32,
    selection_bg: Color32,
    border: Color32,
    grid: Color32,
    wave_center: Color32,
    text_primary: Color32,
    text_muted: Color32,
    accent_cyan: Color32,
    accent_cyan_soft: Color32,
    accent_green: Color32,
    accent_green_soft: Color32,
    accent_amber: Color32,
    accent_red: Color32,
    accent_indigo: Color32,
    on_accent_text: Color32,
    pulse_off_line: Color32,
    live_pill_bg: Color32,
    stop_btn_bg: Color32,
    status_ok_bg: Color32,
    status_ok_fg: Color32,
    status_err_bg: Color32,
    status_err_fg: Color32,
    high_thresh_line: Color32,
    low_thresh_line: Color32,
}

impl UiPalette {
    fn dark() -> Self {
        Self {
            is_dark: true,
            bg: Color32::from_rgb(13, 16, 22),
            panel_bg: Color32::from_rgb(21, 25, 34),
            card_bg: Color32::from_rgb(26, 31, 43),
            input_bg: Color32::from_rgb(31, 38, 52),
            plot_bg: Color32::from_rgb(13, 16, 22),
            hover_bg: Color32::from_rgb(41, 51, 70),
            active_bg: Color32::from_rgb(51, 65, 89),
            selection_bg: Color32::from_rgb(30, 82, 118),
            border: Color32::from_rgb(47, 57, 77),
            grid: Color32::from_rgb(36, 44, 60),
            wave_center: Color32::from_rgb(32, 39, 53),
            text_primary: Color32::from_rgb(233, 238, 246),
            text_muted: Color32::from_rgb(142, 156, 178),
            accent_cyan: Color32::from_rgb(56, 189, 248),
            accent_cyan_soft: Color32::from_rgba_premultiplied(20, 66, 92, 120),
            accent_green: Color32::from_rgb(52, 211, 153),
            accent_green_soft: Color32::from_rgba_premultiplied(16, 78, 56, 110),
            accent_amber: Color32::from_rgb(251, 191, 36),
            accent_red: Color32::from_rgb(248, 113, 113),
            accent_indigo: Color32::from_rgb(129, 140, 248),
            on_accent_text: Color32::from_rgb(12, 18, 28),
            pulse_off_line: Color32::from_rgb(56, 74, 70),
            live_pill_bg: Color32::from_rgb(16, 48, 38),
            stop_btn_bg: Color32::from_rgb(185, 56, 56),
            status_ok_bg: Color32::from_rgb(16, 46, 38),
            status_ok_fg: Color32::from_rgb(167, 243, 208),
            status_err_bg: Color32::from_rgb(56, 22, 26),
            status_err_fg: Color32::from_rgb(254, 202, 202),
            high_thresh_line: Color32::from_rgba_unmultiplied(251, 191, 36, 150),
            low_thresh_line: Color32::from_rgba_unmultiplied(148, 163, 184, 90),
        }
    }

    #[cfg(target_arch = "wasm32")]
    fn light() -> Self {
        Self {
            is_dark: false,
            bg: Color32::from_rgb(241, 245, 249),
            panel_bg: Color32::from_rgb(255, 255, 255),
            card_bg: Color32::from_rgb(255, 255, 255),
            input_bg: Color32::from_rgb(248, 250, 252),
            plot_bg: Color32::from_rgb(248, 250, 252),
            hover_bg: Color32::from_rgb(226, 232, 240),
            active_bg: Color32::from_rgb(203, 213, 225),
            selection_bg: Color32::from_rgb(186, 230, 253),
            border: Color32::from_rgb(203, 213, 225),
            grid: Color32::from_rgb(226, 232, 240),
            wave_center: Color32::from_rgb(214, 221, 232),
            text_primary: Color32::from_rgb(15, 23, 42),
            text_muted: Color32::from_rgb(71, 85, 105),
            accent_cyan: Color32::from_rgb(2, 132, 199),
            accent_cyan_soft: Color32::from_rgba_unmultiplied(14, 165, 233, 85),
            accent_green: Color32::from_rgb(5, 150, 105),
            accent_green_soft: Color32::from_rgba_unmultiplied(16, 185, 129, 75),
            accent_amber: Color32::from_rgb(217, 119, 6),
            accent_red: Color32::from_rgb(220, 38, 38),
            accent_indigo: Color32::from_rgb(79, 70, 229),
            on_accent_text: Color32::WHITE,
            pulse_off_line: Color32::from_rgb(148, 163, 184),
            live_pill_bg: Color32::from_rgb(209, 250, 229),
            stop_btn_bg: Color32::from_rgb(220, 38, 38),
            status_ok_bg: Color32::from_rgb(236, 253, 245),
            status_ok_fg: Color32::from_rgb(6, 95, 70),
            status_err_bg: Color32::from_rgb(254, 242, 242),
            status_err_fg: Color32::from_rgb(153, 27, 27),
            high_thresh_line: Color32::from_rgba_unmultiplied(217, 119, 6, 165),
            low_thresh_line: Color32::from_rgba_unmultiplied(100, 116, 139, 115),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActiveTab {
    Live,
    Generate,
    File,
}

#[derive(Debug, Clone, Copy)]
struct ScopeFrame {
    index: u64,
    wave_min: f32,
    wave_max: f32,
    tone_mag: f32,
    high_thresh: f32,
    low_thresh: f32,
    pulse_on: bool,
}

#[derive(Debug, Clone, Copy)]
struct MorseMark {
    start_frame: u64,
    end_frame: u64,
    symbol: char, // '.' or '-'
}

#[derive(Debug, Clone, Copy)]
struct LetterMark {
    start_frame: u64,
    end_frame: u64,
    ch: char,
}

#[derive(Default)]
struct ScopeBuffer {
    hop_ms: f32,
    max_frames: usize,
    total_frames: u64,
    frames: VecDeque<ScopeFrame>,
    morse_marks: VecDeque<MorseMark>,
    letter_marks: VecDeque<LetterMark>,
    current_pulse_start: Option<u64>,
    current_letter_start: Option<u64>,
    current_letter_end: Option<u64>,
}

impl ScopeBuffer {
    fn new(hop_ms: f32, window_secs: f32) -> Self {
        let safe_hop = hop_ms.max(1.0);
        let max_frames = ((window_secs * 1000.0) / safe_hop).ceil() as usize;
        Self {
            hop_ms: safe_hop,
            max_frames: max_frames.max(100),
            total_frames: 0,
            frames: VecDeque::with_capacity(max_frames.max(100)),
            morse_marks: VecDeque::new(),
            letter_marks: VecDeque::new(),
            current_pulse_start: None,
            current_letter_start: None,
            current_letter_end: None,
        }
    }

    fn clear(&mut self) {
        self.total_frames = 0;
        self.frames.clear();
        self.morse_marks.clear();
        self.letter_marks.clear();
        self.current_pulse_start = None;
        self.current_letter_start = None;
        self.current_letter_end = None;
    }

    fn push_frame(
        &mut self,
        wave_min: f32,
        wave_max: f32,
        tone_mag: f32,
        high_thresh: f32,
        low_thresh: f32,
        pulse_on: bool,
    ) -> u64 {
        let idx = self.total_frames;
        self.total_frames += 1;

        if self.frames.len() >= self.max_frames {
            self.frames.pop_front();
        }
        self.frames.push_back(ScopeFrame {
            index: idx,
            wave_min,
            wave_max,
            tone_mag,
            high_thresh,
            low_thresh,
            pulse_on,
        });

        let min_visible = self.total_frames.saturating_sub(self.max_frames as u64);
        while self
            .morse_marks
            .front()
            .is_some_and(|m| m.end_frame < min_visible)
        {
            self.morse_marks.pop_front();
        }
        while self
            .letter_marks
            .front()
            .is_some_and(|m| m.end_frame < min_visible)
        {
            self.letter_marks.pop_front();
        }

        idx
    }

    fn record_event(&mut self, ev: LiveEvent, frame_idx: u64, decoder: &LiveTimingDecoder) {
        match ev {
            LiveEvent::Symbol(sym) => {
                let end_frame = frame_idx.saturating_sub(decoder.debounce_frames());
                let start_frame = self
                    .current_pulse_start
                    .take()
                    .unwrap_or_else(|| end_frame.saturating_sub(decoder.state_frames().max(2)));
                let safe_end = end_frame.max(start_frame + 1);

                self.morse_marks.push_back(MorseMark {
                    start_frame,
                    end_frame: safe_end,
                    symbol: sym,
                });

                if self.current_letter_start.is_none() {
                    self.current_letter_start = Some(start_frame);
                }
                self.current_letter_end = Some(safe_end);
            }
            LiveEvent::Letter(ch) => {
                let start_frame = self
                    .current_letter_start
                    .take()
                    .unwrap_or_else(|| frame_idx.saturating_sub(10));
                let end_frame = self.current_letter_end.take().unwrap_or(frame_idx);
                self.letter_marks.push_back(LetterMark {
                    start_frame,
                    end_frame: end_frame.max(start_frame + 1),
                    ch,
                });
            }
            LiveEvent::WordSpace => {
                self.current_letter_start = None;
                self.current_letter_end = None;
            }
        }
    }

    fn track_pulse_edge(&mut self, prev_on: bool, curr_on: bool, frame_idx: u64) {
        if !prev_on && curr_on {
            self.current_pulse_start = Some(frame_idx);
        }
    }
}

struct FileDecodeView {
    file_name: String,
    duration_secs: f32,
    sample_rate: u32,
    channels: usize,
    detected_freq: f32,
    estimated_wpm: f32,
    dot_ms: f32,
    morse: String,
    text: String,
    scope: ScopeBuffer,
    samples: Vec<f32>,
}

pub struct MorseGuiApp {
    tab: ActiveTab,
    dark_mode: bool,
    lang: Language,

    // Live audio state
    devices: Vec<String>,
    #[cfg(target_arch = "wasm32")]
    web_device_ids: Vec<String>,
    selected_device_idx: Option<usize>,
    #[cfg(not(target_arch = "wasm32"))]
    capture: Option<LiveCapture>,
    #[cfg(target_arch = "wasm32")]
    web_capture: Option<WebCaptureHandle>,
    #[cfg(target_arch = "wasm32")]
    web_sample_queue: Rc<RefCell<VecDeque<Vec<f32>>>>,
    #[cfg(target_arch = "wasm32")]
    web_devices_slot: WebDevicesSlot,
    #[cfg(target_arch = "wasm32")]
    web_capture_slot: WebCaptureSlot,
    #[cfg(target_arch = "wasm32")]
    web_file_slot: WebFileSlot,
    tracker: Option<ToneTracker>,
    decoder: Option<LiveTimingDecoder>,
    scope: ScopeBuffer,
    live_window_secs: f32,
    live_morse: String,
    live_text: String,
    live_auto_freq: bool,
    live_manual_freq: f32,
    live_adaptive_wpm: bool,
    live_wpm: f32,
    live_min_amplitude: f32,
    live_use_manual_thresh: bool,
    live_manual_thresh: f32,
    live_status: Option<(String, bool)>,
    prev_debounced_on: bool,

    // Text-to-Morse generator state (with 450ms debounce)
    gen_text: String,
    gen_wpm: f32,
    gen_freq: f32,
    gen_sample_rate: u32,
    gen_noise: f32,
    gen_cached_morse: String,
    gen_cached_duration_secs: f32,
    #[cfg(target_arch = "wasm32")]
    gen_cached_audio: Option<SynthesizedMorse>,
    #[cfg(target_arch = "wasm32")]
    web_player: Option<WebAudioPlayer>,
    #[cfg(target_arch = "wasm32")]
    gen_follow_playback: bool,
    #[cfg(target_arch = "wasm32")]
    gen_show_spotlight: bool,
    #[cfg(target_arch = "wasm32")]
    gen_last_elapsed_secs: f32,
    gen_dirty: bool,
    gen_last_edit_time: f64,
    gen_status: Option<(String, bool)>,

    // File decoder state
    #[cfg(not(target_arch = "wasm32"))]
    file_path: Option<PathBuf>,
    #[cfg(target_arch = "wasm32")]
    web_file_data: Option<(String, Vec<u8>)>,
    file_display_name: Option<String>,
    file_auto_freq: bool,
    file_manual_freq: f32,
    file_auto_wpm: bool,
    file_manual_wpm: f32,
    file_result: Option<FileDecodeView>,
    file_status: Option<(String, bool)>,
    #[cfg(target_arch = "wasm32")]
    file_player: Option<WebAudioPlayer>,
    #[cfg(not(target_arch = "wasm32"))]
    file_player: Option<NativeAudioPlayer>,
    file_playhead_secs: f32,
    file_was_playing_before_drag: bool,
}

impl MorseGuiApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        #[cfg(target_arch = "wasm32")]
        let dark_mode = storage_get(STORAGE_KEY_THEME)
            .map(|v| v != "light")
            .unwrap_or(true);
        #[cfg(not(target_arch = "wasm32"))]
        let dark_mode = true;

        #[cfg(target_arch = "wasm32")]
        let lang = storage_get(STORAGE_KEY_LANG)
            .map(|v| {
                if v == "es" {
                    Language::Es
                } else {
                    Language::En
                }
            })
            .unwrap_or(Language::En);
        #[cfg(not(target_arch = "wasm32"))]
        let lang = Language::Es;

        let palette = palette_for(dark_mode);
        apply_theme(&cc.egui_ctx, &palette);

        #[cfg(not(target_arch = "wasm32"))]
        let devices = list_input_devices().unwrap_or_default();
        #[cfg(target_arch = "wasm32")]
        let devices: Vec<String> = Vec::new();
        let selected_device_idx = if devices.is_empty() { None } else { Some(0) };

        #[cfg(target_arch = "wasm32")]
        let web_devices_slot = Rc::new(RefCell::new(None));
        #[cfg(target_arch = "wasm32")]
        request_audio_devices(Rc::clone(&web_devices_slot), lang == Language::Es);

        let initial_text = if lang == Language::En {
            "HELLO WORLD SOS"
        } else {
            "HOLA MUNDO SOS"
        }
        .to_string();
        let initial_wpm = 20.0_f32;
        let initial_morse = encode_text(&initial_text);
        let initial_dur = estimate_morse_duration_secs(&initial_morse, initial_wpm);

        Self {
            tab: ActiveTab::Live,
            dark_mode,
            lang,
            devices,
            #[cfg(target_arch = "wasm32")]
            web_device_ids: Vec::new(),
            selected_device_idx,
            #[cfg(not(target_arch = "wasm32"))]
            capture: None,
            #[cfg(target_arch = "wasm32")]
            web_capture: None,
            #[cfg(target_arch = "wasm32")]
            web_sample_queue: Rc::new(RefCell::new(VecDeque::new())),
            #[cfg(target_arch = "wasm32")]
            web_devices_slot,
            #[cfg(target_arch = "wasm32")]
            web_capture_slot: Rc::new(RefCell::new(None)),
            #[cfg(target_arch = "wasm32")]
            web_file_slot: Rc::new(RefCell::new(None)),
            tracker: None,
            decoder: None,
            scope: ScopeBuffer::new(5.0, MAX_HISTORY_SECONDS),
            live_window_secs: DEFAULT_WINDOW_SECONDS,
            live_morse: String::new(),
            live_text: String::new(),
            live_auto_freq: true,
            live_manual_freq: 700.0,
            live_adaptive_wpm: true,
            live_wpm: 15.0,
            live_min_amplitude: 0.012,
            live_use_manual_thresh: false,
            live_manual_thresh: 0.08,
            live_status: None,
            prev_debounced_on: false,

            gen_text: initial_text,
            gen_wpm: initial_wpm,
            gen_freq: 700.0,
            gen_sample_rate: 44100,
            gen_noise: 0.0,
            gen_cached_morse: initial_morse,
            gen_cached_duration_secs: initial_dur,
            #[cfg(target_arch = "wasm32")]
            gen_cached_audio: None,
            #[cfg(target_arch = "wasm32")]
            web_player: None,
            #[cfg(target_arch = "wasm32")]
            gen_follow_playback: true,
            #[cfg(target_arch = "wasm32")]
            gen_show_spotlight: false,
            #[cfg(target_arch = "wasm32")]
            gen_last_elapsed_secs: 0.0,
            gen_dirty: false,
            gen_last_edit_time: 0.0,
            gen_status: None,

            #[cfg(not(target_arch = "wasm32"))]
            file_path: None,
            #[cfg(target_arch = "wasm32")]
            web_file_data: None,
            file_display_name: None,
            file_auto_freq: true,
            file_manual_freq: 700.0,
            file_auto_wpm: true,
            file_manual_wpm: 20.0,
            file_result: None,
            file_status: None,
            file_player: None,
            file_playhead_secs: 0.0,
            file_was_playing_before_drag: false,
        }
    }

    fn palette(&self) -> UiPalette {
        palette_for(self.dark_mode)
    }

    fn strings(&self) -> &'static Strings {
        Strings::for_lang(self.lang)
    }

    fn flush_gen_debounce(&mut self) {
        self.gen_cached_morse = encode_text(&self.gen_text);
        self.gen_cached_duration_secs =
            estimate_morse_duration_secs(&self.gen_cached_morse, self.gen_wpm);
        #[cfg(target_arch = "wasm32")]
        {
            if self.gen_cached_morse.is_empty() {
                self.gen_cached_audio = None;
            } else {
                match synthesize_morse_timed(
                    &self.gen_text,
                    self.gen_wpm,
                    self.gen_freq,
                    self.gen_sample_rate,
                    self.gen_noise,
                ) {
                    Ok(synth) => {
                        self.gen_cached_duration_secs = synth.duration_secs;
                        self.gen_cached_audio = Some(synth);
                    }
                    Err(err) => {
                        self.gen_cached_audio = None;
                        self.gen_status = Some((format!("{err}"), true));
                    }
                }
            }
        }
        self.gen_dirty = false;
    }

    #[cfg(target_arch = "wasm32")]
    fn save_selected_web_device(&self) {
        if let Some(idx) = self.selected_device_idx {
            if let Some(id) = self.web_device_ids.get(idx) {
                storage_set(STORAGE_KEY_DEVICE_ID, id);
            }
            if let Some(label) = self.devices.get(idx) {
                storage_set(STORAGE_KEY_DEVICE_LABEL, label);
            }
        }
    }

    fn is_capturing(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.capture.is_some()
        }
        #[cfg(target_arch = "wasm32")]
        {
            self.web_capture.is_some()
        }
    }

    fn init_live_pipeline(&mut self, sample_rate: u32, device_label: &str, channels: usize) {
        let fixed_freq = if self.live_auto_freq {
            None
        } else {
            Some(self.live_manual_freq)
        };
        let manual_thresh = if self.live_use_manual_thresh {
            Some(self.live_manual_thresh)
        } else {
            None
        };
        let tracker = ToneTracker::new(
            sample_rate,
            fixed_freq,
            manual_thresh,
            self.live_min_amplitude,
        );
        let hop_ms = tracker.hop_ms();
        let decoder = LiveTimingDecoder::new(hop_ms, self.live_wpm, self.live_adaptive_wpm);
        self.scope = ScopeBuffer::new(hop_ms, MAX_HISTORY_SECONDS);
        self.prev_debounced_on = false;
        let msg = match self.lang {
            Language::Es => {
                format!("Escuchando en '{device_label}' ({sample_rate} Hz, {channels} ch)")
            }
            Language::En => {
                format!("Listening on '{device_label}' ({sample_rate} Hz, {channels} ch)")
            }
        };
        self.live_status = Some((msg, false));
        self.tracker = Some(tracker);
        self.decoder = Some(decoder);
    }

    fn refresh_devices(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        match list_input_devices() {
            Ok(list) => {
                let prev_name = self
                    .selected_device_idx
                    .and_then(|i| self.devices.get(i))
                    .cloned();
                self.devices = list;
                self.selected_device_idx = prev_name
                    .and_then(|name| self.devices.iter().position(|d| d == &name))
                    .or(if self.devices.is_empty() {
                        None
                    } else {
                        Some(0)
                    });
                let msg = match self.lang {
                    Language::Es => format!("{} dispositivo(s) detectado(s).", self.devices.len()),
                    Language::En => format!("{} device(s) detected.", self.devices.len()),
                };
                self.live_status = Some((msg, false));
            }
            Err(err) => {
                self.live_status = Some((format!("{err}"), true));
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            self.live_status = Some((self.strings().msg_searching_devices.to_string(), false));
            request_audio_devices(Rc::clone(&self.web_devices_slot), self.lang == Language::Es);
        }
    }

    fn start_live(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let dev_name = self
                .selected_device_idx
                .and_then(|i| self.devices.get(i))
                .cloned();
            match start_input_capture(dev_name.as_deref()) {
                Ok(capture) => {
                    let sr = capture.sample_rate;
                    let ch = capture.channels;
                    let label = capture.device_name.clone();
                    self.init_live_pipeline(sr, &label, ch);
                    self.capture = Some(capture);
                }
                Err(err) => {
                    self.live_status = Some((format!("{err}"), true));
                }
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            self.save_selected_web_device();
            let dev_id = self
                .selected_device_idx
                .and_then(|i| self.web_device_ids.get(i))
                .cloned();
            let dev_label = self
                .selected_device_idx
                .and_then(|i| self.devices.get(i))
                .cloned()
                .unwrap_or_else(|| match self.lang {
                    Language::Es => "Micrófono predeterminado".to_string(),
                    Language::En => "Default microphone".to_string(),
                });
            self.web_sample_queue.borrow_mut().clear();
            self.live_status = Some((self.strings().msg_requesting_mic.to_string(), false));
            start_web_capture(
                dev_id,
                dev_label,
                Rc::clone(&self.web_sample_queue),
                Rc::clone(&self.web_capture_slot),
            );
        }
    }

    fn stop_live(&mut self) {
        let mut flushed = Vec::new();
        if let Some(decoder) = self.decoder.as_mut() {
            let tail = decoder.flush();
            let last_idx = self.scope.total_frames;
            for ev in tail {
                self.scope.record_event(ev, last_idx, decoder);
                flushed.push(ev);
            }
        }
        for ev in flushed {
            self.apply_live_event(ev);
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.capture = None;
        }
        #[cfg(target_arch = "wasm32")]
        {
            self.web_capture = None;
            self.web_sample_queue.borrow_mut().clear();
        }
        self.live_status = Some((self.strings().msg_capture_stopped.to_string(), false));
    }

    fn clear_live(&mut self) {
        self.scope.clear();
        self.live_morse.clear();
        self.live_text.clear();
        self.prev_debounced_on = false;
    }

    fn apply_live_event(&mut self, ev: LiveEvent) {
        match ev {
            LiveEvent::Symbol(sym) => self.live_morse.push(sym),
            LiveEvent::Letter(ch) => {
                self.live_morse.push(' ');
                self.live_text.push(ch);
            }
            LiveEvent::WordSpace => {
                self.live_morse.push_str("/ ");
                self.live_text.push(' ');
            }
        }
    }

    fn process_audio_chunk(
        chunk: &[f32],
        tracker: &mut ToneTracker,
        decoder: &mut LiveTimingDecoder,
        scope: &mut ScopeBuffer,
        prev_debounced_on: &mut bool,
        pending_events: &mut Vec<LiveEvent>,
    ) {
        let frames = tracker.push_samples_detailed(chunk);
        for tel in frames {
            let events = decoder.push_frame(tel.tone_on);
            let debounced_on = decoder.debounced_in_tone();
            let frame_idx = scope.push_frame(
                tel.wave_min,
                tel.wave_max,
                tel.tone_mag,
                tel.high_thresh,
                tel.low_thresh,
                debounced_on,
            );
            scope.track_pulse_edge(*prev_debounced_on, debounced_on, frame_idx);
            *prev_debounced_on = debounced_on;
            for ev in events {
                scope.record_event(ev, frame_idx, decoder);
                pending_events.push(ev);
            }
        }
    }

    fn drain_live_audio(&mut self) {
        #[cfg_attr(target_arch = "wasm32", allow(unused_mut))]
        let mut disconnected = false;
        let mut pending_events: Vec<LiveEvent> = Vec::new();

        #[cfg(not(target_arch = "wasm32"))]
        if let (Some(capture), Some(tracker), Some(decoder)) = (
            self.capture.as_ref(),
            self.tracker.as_mut(),
            self.decoder.as_mut(),
        ) {
            loop {
                match capture.rx.try_recv() {
                    Ok(chunk) => {
                        Self::process_audio_chunk(
                            &chunk,
                            tracker,
                            decoder,
                            &mut self.scope,
                            &mut self.prev_debounced_on,
                            &mut pending_events,
                        );
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => break,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        disconnected = true;
                        break;
                    }
                }
            }
        }

        #[cfg(target_arch = "wasm32")]
        if let (Some(_capture), Some(tracker), Some(decoder)) = (
            self.web_capture.as_ref(),
            self.tracker.as_mut(),
            self.decoder.as_mut(),
        ) {
            let mut q = self.web_sample_queue.borrow_mut();
            while let Some(chunk) = q.pop_front() {
                Self::process_audio_chunk(
                    &chunk,
                    tracker,
                    decoder,
                    &mut self.scope,
                    &mut self.prev_debounced_on,
                    &mut pending_events,
                );
            }
        }

        for ev in pending_events {
            self.apply_live_event(ev);
        }

        if disconnected {
            self.stop_live();
            self.live_status = Some((self.strings().msg_mic_disconnected.to_string(), true));
        }
    }

    #[cfg(target_arch = "wasm32")]
    fn poll_web_async_slots(&mut self) {
        let devices_res = self.web_devices_slot.borrow_mut().take();
        if let Some(res) = devices_res {
            match res {
                Ok(list) => {
                    let prev_id = self
                        .selected_device_idx
                        .and_then(|i| self.web_device_ids.get(i))
                        .cloned();
                    let saved_id = storage_get(STORAGE_KEY_DEVICE_ID).filter(|s| !s.is_empty());
                    let saved_label =
                        storage_get(STORAGE_KEY_DEVICE_LABEL).filter(|s| !s.is_empty());

                    self.devices = list.iter().map(|d| d.label.clone()).collect();
                    self.web_device_ids = list.iter().map(|d| d.id.clone()).collect();

                    self.selected_device_idx = prev_id
                        .and_then(|id| self.web_device_ids.iter().position(|x| x == &id))
                        .or_else(|| {
                            saved_id
                                .as_deref()
                                .and_then(|id| self.web_device_ids.iter().position(|x| x == id))
                        })
                        .or_else(|| {
                            saved_label
                                .as_deref()
                                .and_then(|lbl| self.devices.iter().position(|x| x == lbl))
                        })
                        .or(if self.devices.is_empty() {
                            None
                        } else {
                            Some(0)
                        });

                    if self.web_capture.is_none() {
                        let msg = match self.lang {
                            Language::Es => {
                                format!("{} dispositivo(s) detectado(s).", self.devices.len())
                            }
                            Language::En => format!("{} device(s) detected.", self.devices.len()),
                        };
                        self.live_status = Some((msg, false));
                    }
                }
                Err(err) => {
                    self.live_status = Some((err, true));
                }
            }
        }

        let capture_res = self.web_capture_slot.borrow_mut().take();
        if let Some(res) = capture_res {
            match res {
                Ok(handle) => {
                    let sr = handle.sample_rate;
                    let label = handle.device_label.clone();
                    self.init_live_pipeline(sr, &label, 1);
                    self.web_capture = Some(handle);
                    request_audio_devices(
                        Rc::clone(&self.web_devices_slot),
                        self.lang == Language::Es,
                    );
                }
                Err(err) => {
                    self.live_status = Some((err, true));
                }
            }
        }

        let file_res = self.web_file_slot.borrow_mut().take();
        if let Some(res) = file_res {
            match res {
                Ok((name, bytes)) => {
                    self.file_display_name = Some(name.clone());
                    self.web_file_data = Some((name, bytes));
                    self.decode_selected_file();
                }
                Err(err) => {
                    self.file_status = Some((err, true));
                }
            }
        }
    }

    fn process_loaded_audio(&mut self, file_name: String, audio: AudioData) {
        let freq = if self.file_auto_freq {
            None
        } else {
            Some(self.file_manual_freq)
        };
        let wpm = if self.file_auto_wpm {
            None
        } else {
            Some(self.file_manual_wpm)
        };
        match extract_envelope(&audio.samples, audio.sample_rate, freq) {
            Ok(envelope) => {
                let segments = envelope_to_segments(&envelope, None);
                let result = decode_segments(&segments, wpm);

                let mut tracker =
                    ToneTracker::new(audio.sample_rate, Some(envelope.detected_freq), None, 0.012);
                let hop_ms = tracker.hop_ms();
                let preview_secs = audio.duration_secs.max(0.5);
                let mut scope = ScopeBuffer::new(hop_ms, preview_secs.min(MAX_HISTORY_SECONDS));
                let mut decoder =
                    LiveTimingDecoder::new(hop_ms, result.estimated_wpm.max(5.0), false);
                let mut prev_on = false;
                for chunk in audio.samples.chunks(1024) {
                    for tel in tracker.push_samples_detailed(chunk) {
                        let events = decoder.push_frame(tel.tone_on);
                        let on = decoder.debounced_in_tone();
                        let idx = scope.push_frame(
                            tel.wave_min,
                            tel.wave_max,
                            tel.tone_mag,
                            tel.high_thresh,
                            tel.low_thresh,
                            on,
                        );
                        scope.track_pulse_edge(prev_on, on, idx);
                        prev_on = on;
                        for ev in events {
                            scope.record_event(ev, idx, &decoder);
                        }
                    }
                }
                let tail = decoder.flush();
                let last = scope.total_frames;
                for ev in tail {
                    scope.record_event(ev, last, &decoder);
                }

                self.file_player = None;
                self.file_playhead_secs = 0.0;
                self.file_was_playing_before_drag = false;
                self.file_result = Some(FileDecodeView {
                    file_name,
                    duration_secs: audio.duration_secs,
                    sample_rate: audio.sample_rate,
                    channels: audio.channels,
                    detected_freq: envelope.detected_freq,
                    estimated_wpm: result.estimated_wpm,
                    dot_ms: result.dot_ms,
                    morse: result.morse,
                    text: result.text,
                    scope,
                    samples: audio.samples,
                });
                self.file_status = Some((self.strings().msg_file_decoded.to_string(), false));
            }
            Err(err) => {
                self.file_status = Some((err.to_string(), true));
            }
        }
    }

    fn decode_selected_file(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(path) = self.file_path.clone() else {
                return;
            };
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("audio")
                .to_string();
            match load_audio_file(&path) {
                Ok(audio) => self.process_loaded_audio(name, audio),
                Err(err) => {
                    self.file_status = Some((format!("{err}"), true));
                }
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            let Some((name, bytes)) = self.web_file_data.clone() else {
                return;
            };
            let ext = name.rsplit('.').next();
            match load_audio_bytes(bytes, ext) {
                Ok(audio) => self.process_loaded_audio(name, audio),
                Err(err) => {
                    self.file_status = Some((format!("{err}"), true));
                }
            }
        }
    }

    fn render_top_bar(&mut self, ui: &mut egui::Ui, p: &UiPalette, s: &Strings, is_mobile: bool) {
        if is_mobile {
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;
                    ui.label(
                        RichText::new("MORSE DECODER")
                            .size(15.5)
                            .strong()
                            .color(p.text_primary),
                    );
                    ui.label(
                        RichText::new("STUDIO")
                            .size(9.5)
                            .strong()
                            .color(p.accent_cyan),
                    );

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        let is_live = self.is_capturing();
                        let (label, color) = if is_live {
                            (s.status_live, p.accent_green)
                        } else {
                            (s.status_idle, p.text_muted)
                        };
                        Frame::new()
                            .fill(if is_live { p.live_pill_bg } else { p.card_bg })
                            .stroke(Stroke::new(
                                1.0_f32,
                                if is_live { p.accent_green } else { p.border },
                            ))
                            .corner_radius(CornerRadius::same(10))
                            .inner_margin(Margin::symmetric(6, 3))
                            .show(ui, |ui| {
                                ui.label(RichText::new(label).size(10.0).strong().color(color));
                            });

                        #[cfg(target_arch = "wasm32")]
                        {
                            let toggle_lbl = if self.dark_mode {
                                s.theme_short_light
                            } else {
                                s.theme_short_dark
                            };
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new(toggle_lbl).size(10.5).color(p.text_primary),
                                    )
                                    .min_size(Vec2::new(44.0, 24.0)),
                                )
                                .clicked()
                            {
                                self.dark_mode = !self.dark_mode;
                                storage_set(
                                    STORAGE_KEY_THEME,
                                    if self.dark_mode { "dark" } else { "light" },
                                );
                                let new_palette = self.palette();
                                apply_theme(ui.ctx(), &new_palette);
                            }

                            let en_selected = self.lang == Language::En;
                            let es_selected = self.lang == Language::Es;
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("EN").size(10.5).strong().color(
                                            if en_selected {
                                                p.on_accent_text
                                            } else {
                                                p.text_primary
                                            },
                                        ),
                                    )
                                    .fill(if en_selected {
                                        p.accent_cyan
                                    } else {
                                        p.input_bg
                                    })
                                    .min_size(Vec2::new(28.0, 24.0)),
                                )
                                .clicked()
                            {
                                self.lang = Language::En;
                                storage_set(STORAGE_KEY_LANG, "en");
                            }
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("ES").size(10.5).strong().color(
                                            if es_selected {
                                                p.on_accent_text
                                            } else {
                                                p.text_primary
                                            },
                                        ),
                                    )
                                    .fill(if es_selected {
                                        p.accent_cyan
                                    } else {
                                        p.input_bg
                                    })
                                    .min_size(Vec2::new(28.0, 24.0)),
                                )
                                .clicked()
                            {
                                self.lang = Language::Es;
                                storage_set(STORAGE_KEY_LANG, "es");
                            }
                        }
                    });
                });

                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let tab_w = ((ui.available_width() - 12.0) / 3.0).max(80.0);
                    let tab_size = Vec2::new(tab_w, 32.0);
                    tab_button_sized(ui, &mut self.tab, ActiveTab::Live, s.tab_live, p, tab_size);
                    tab_button_sized(
                        ui,
                        &mut self.tab,
                        ActiveTab::Generate,
                        s.tab_generate_short,
                        p,
                        tab_size,
                    );
                    tab_button_sized(
                        ui,
                        &mut self.tab,
                        ActiveTab::File,
                        s.tab_file_short,
                        p,
                        tab_size,
                    );
                });
            });
            return;
        }

        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new("MORSE DECODER")
                    .size(19.0)
                    .strong()
                    .color(p.text_primary),
            );
            ui.label(
                RichText::new("STUDIO")
                    .size(11.0)
                    .strong()
                    .color(p.accent_cyan),
            );
            ui.add_space(16.0);

            tab_button(ui, &mut self.tab, ActiveTab::Live, s.tab_live, p);
            tab_button(ui, &mut self.tab, ActiveTab::Generate, s.tab_generate, p);
            tab_button(ui, &mut self.tab, ActiveTab::File, s.tab_file, p);

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let is_live = self.is_capturing();
                let (label, color) = if is_live {
                    (s.status_live, p.accent_green)
                } else {
                    (s.status_idle, p.text_muted)
                };
                Frame::new()
                    .fill(if is_live { p.live_pill_bg } else { p.card_bg })
                    .stroke(Stroke::new(
                        1.0_f32,
                        if is_live { p.accent_green } else { p.border },
                    ))
                    .corner_radius(CornerRadius::same(12))
                    .inner_margin(Margin::symmetric(10, 4))
                    .show(ui, |ui| {
                        ui.label(RichText::new(label).size(11.5).strong().color(color));
                    });

                #[cfg(target_arch = "wasm32")]
                {
                    ui.add_space(8.0);
                    let toggle_lbl = if self.dark_mode {
                        s.theme_to_light
                    } else {
                        s.theme_to_dark
                    };
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(toggle_lbl).size(11.5).color(p.text_primary),
                            )
                            .min_size(Vec2::new(98.0, 24.0)),
                        )
                        .clicked()
                    {
                        self.dark_mode = !self.dark_mode;
                        storage_set(
                            STORAGE_KEY_THEME,
                            if self.dark_mode { "dark" } else { "light" },
                        );
                        let new_palette = self.palette();
                        apply_theme(ui.ctx(), &new_palette);
                    }

                    ui.add_space(6.0);
                    let en_selected = self.lang == Language::En;
                    let es_selected = self.lang == Language::Es;
                    if ui
                        .add(
                            egui::Button::new(RichText::new("EN").size(11.0).strong().color(
                                if en_selected {
                                    p.on_accent_text
                                } else {
                                    p.text_primary
                                },
                            ))
                            .fill(if en_selected {
                                p.accent_cyan
                            } else {
                                p.input_bg
                            })
                            .min_size(Vec2::new(34.0, 24.0)),
                        )
                        .clicked()
                    {
                        self.lang = Language::En;
                        storage_set(STORAGE_KEY_LANG, "en");
                    }
                    if ui
                        .add(
                            egui::Button::new(RichText::new("ES").size(11.0).strong().color(
                                if es_selected {
                                    p.on_accent_text
                                } else {
                                    p.text_primary
                                },
                            ))
                            .fill(if es_selected {
                                p.accent_cyan
                            } else {
                                p.input_bg
                            })
                            .min_size(Vec2::new(34.0, 24.0)),
                        )
                        .clicked()
                    {
                        self.lang = Language::Es;
                        storage_set(STORAGE_KEY_LANG, "es");
                    }
                }
            });
        });
    }

    fn render_live_tab(&mut self, ui: &mut egui::Ui, p: &UiPalette, s: &Strings, is_mobile: bool) {
        // Device & playback controls card
        card_frame(p).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            let selected_label = self
                .selected_device_idx
                .and_then(|i| self.devices.get(i))
                .cloned()
                .unwrap_or_else(|| s.no_devices.to_string());
            let is_live = self.is_capturing();
            let prev_idx = self.selected_device_idx;

            if is_mobile {
                let card_w = ui.available_width();
                ui.set_max_width(card_w);
                ui.label(RichText::new(s.audio_input).color(p.text_muted).strong());
                ui.horizontal(|ui| {
                    let combo_w = (ui.available_width() - 88.0).clamp(120.0, 280.0);
                    let display_label = if selected_label.chars().count() > 26 {
                        let mut truncated: String = selected_label.chars().take(23).collect();
                        truncated.push_str("...");
                        truncated
                    } else {
                        selected_label.clone()
                    };
                    ui.add_enabled_ui(!is_live, |ui| {
                        ui.allocate_ui_with_layout(
                            Vec2::new(combo_w, 28.0),
                            Layout::left_to_right(Align::Center),
                            |ui| {
                                ui.set_max_width(combo_w);
                                egui::ComboBox::from_id_salt("live_device_combo")
                                    .width(combo_w)
                                    .truncate()
                                    .selected_text(&display_label)
                                    .show_ui(ui, |ui| {
                                        for (i, name) in self.devices.iter().enumerate() {
                                            ui.selectable_value(
                                                &mut self.selected_device_idx,
                                                Some(i),
                                                name,
                                            );
                                        }
                                    });
                            },
                        );
                        if ui
                            .add(egui::Button::new(s.refresh).min_size(Vec2::new(72.0, 28.0)))
                            .clicked()
                        {
                            self.refresh_devices();
                        }
                    });
                });
                #[cfg(target_arch = "wasm32")]
                if self.selected_device_idx != prev_idx {
                    self.save_selected_web_device();
                }
                #[cfg(not(target_arch = "wasm32"))]
                let _ = prev_idx;

                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if is_live {
                        let stop_btn =
                            egui::Button::new(RichText::new(s.stop).strong().color(Color32::WHITE))
                                .fill(p.stop_btn_bg)
                                .min_size(Vec2::new(132.0, 34.0));
                        if ui.add(stop_btn).clicked() {
                            self.stop_live();
                        }
                    } else {
                        let start_btn = egui::Button::new(
                            RichText::new(s.start_live).strong().color(p.on_accent_text),
                        )
                        .fill(p.accent_green)
                        .min_size(Vec2::new(132.0, 34.0));
                        if ui
                            .add_enabled(!self.devices.is_empty(), start_btn)
                            .clicked()
                        {
                            self.start_live();
                        }
                    }
                    if ui
                        .add(egui::Button::new(s.clear).min_size(Vec2::new(74.0, 34.0)))
                        .clicked()
                    {
                        self.clear_live();
                    }
                });

                ui.add_space(6.0);
                ui.add_enabled_ui(!is_live, |ui| {
                    ui.spacing_mut().slider_width =
                        (ui.available_width() * 0.44).clamp(90.0, 160.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.checkbox(&mut self.live_auto_freq, s.auto_freq);
                        if !self.live_auto_freq {
                            ui.add(
                                egui::DragValue::new(&mut self.live_manual_freq)
                                    .range(300.0..=1200.0)
                                    .speed(5.0)
                                    .suffix(" Hz"),
                            );
                        }
                        ui.add_space(6.0);
                        ui.checkbox(&mut self.live_adaptive_wpm, s.adaptive_wpm);
                        ui.add(
                            egui::DragValue::new(&mut self.live_wpm)
                                .range(5.0..=45.0)
                                .speed(0.5)
                                .suffix(" WPM"),
                        );
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(s.sensitivity).color(p.text_muted));
                        ui.add(
                            egui::Slider::new(&mut self.live_min_amplitude, 0.003..=0.20)
                                .fixed_decimals(3),
                        );
                        ui.checkbox(&mut self.live_use_manual_thresh, s.manual_threshold);
                        if self.live_use_manual_thresh {
                            ui.add(
                                egui::DragValue::new(&mut self.live_manual_thresh)
                                    .range(0.005..=0.80)
                                    .speed(0.005),
                            );
                        }
                    });
                });
            } else {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(s.audio_input).color(p.text_muted).strong());

                    ui.add_enabled_ui(!is_live, |ui| {
                        egui::ComboBox::from_id_salt("live_device_combo")
                            .width(300.0)
                            .selected_text(&selected_label)
                            .show_ui(ui, |ui| {
                                for (i, name) in self.devices.iter().enumerate() {
                                    ui.selectable_value(
                                        &mut self.selected_device_idx,
                                        Some(i),
                                        name,
                                    );
                                }
                            });
                        if ui.button(s.refresh).clicked() {
                            self.refresh_devices();
                        }
                    });
                    #[cfg(target_arch = "wasm32")]
                    if self.selected_device_idx != prev_idx {
                        self.save_selected_web_device();
                    }
                    #[cfg(not(target_arch = "wasm32"))]
                    let _ = prev_idx;

                    ui.add_space(10.0);
                    if is_live {
                        let stop_btn =
                            egui::Button::new(RichText::new(s.stop).strong().color(Color32::WHITE))
                                .fill(p.stop_btn_bg)
                                .min_size(Vec2::new(108.0, 28.0));
                        if ui.add(stop_btn).clicked() {
                            self.stop_live();
                        }
                    } else {
                        let start_btn = egui::Button::new(
                            RichText::new(s.start_live).strong().color(p.on_accent_text),
                        )
                        .fill(p.accent_green)
                        .min_size(Vec2::new(136.0, 28.0));
                        if ui
                            .add_enabled(!self.devices.is_empty(), start_btn)
                            .clicked()
                        {
                            self.start_live();
                        }
                    }

                    if ui.button(s.clear).clicked() {
                        self.clear_live();
                    }
                });

                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    ui.add_enabled_ui(!is_live, |ui| {
                        ui.checkbox(&mut self.live_auto_freq, s.auto_freq);
                        if !self.live_auto_freq {
                            ui.add(
                                egui::DragValue::new(&mut self.live_manual_freq)
                                    .range(300.0..=1200.0)
                                    .speed(5.0)
                                    .suffix(" Hz"),
                            );
                        }
                        ui.add_space(10.0);
                        ui.checkbox(&mut self.live_adaptive_wpm, s.adaptive_wpm);
                        ui.add(
                            egui::DragValue::new(&mut self.live_wpm)
                                .range(5.0..=45.0)
                                .speed(0.5)
                                .suffix(" WPM"),
                        );
                        ui.add_space(10.0);
                        ui.label(RichText::new(s.sensitivity).color(p.text_muted));
                        ui.add(
                            egui::Slider::new(&mut self.live_min_amplitude, 0.003..=0.20)
                                .fixed_decimals(3),
                        );
                        ui.add_space(6.0);
                        ui.checkbox(&mut self.live_use_manual_thresh, s.manual_threshold);
                        if self.live_use_manual_thresh {
                            ui.add(
                                egui::DragValue::new(&mut self.live_manual_thresh)
                                    .range(0.005..=0.80)
                                    .speed(0.005),
                            );
                        }
                    });
                });
            }

            // Telemetry bar
            ui.add_space(6.0);
            let (freq, mag, floor, in_tone) = match self.tracker.as_ref() {
                Some(t) => (
                    t.locked_freq(),
                    t.current_mag(),
                    t.noise_floor(),
                    t.in_tone(),
                ),
                None => (0.0, 0.0, 0.0, false),
            };
            let wpm = self
                .decoder
                .as_ref()
                .map_or(self.live_wpm, |d| d.current_wpm());
            let (tone_lbl, tone_col) = if in_tone {
                (s.state_tone, p.accent_green)
            } else {
                (s.state_silence, p.text_muted)
            };

            if is_mobile {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    metric_chip(ui, s.chip_freq, &format!("{freq:.0} Hz"), p.accent_cyan, p);
                    metric_chip(ui, s.chip_vel, &format!("{wpm:.1} WPM"), p.accent_indigo, p);
                    metric_chip(ui, s.chip_level, &format!("{mag:.3}"), p.text_primary, p);
                });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    metric_chip(ui, s.chip_noise, &format!("{floor:.3}"), p.text_muted, p);
                    metric_chip(ui, s.chip_state, tone_lbl, tone_col, p);
                });
                if let Some((msg, is_err)) = &self.live_status {
                    ui.add_space(4.0);
                    ui.add(
                        egui::Label::new(RichText::new(msg).size(12.0).color(if *is_err {
                            p.accent_red
                        } else {
                            p.text_muted
                        }))
                        .wrap(),
                    );
                }
            } else {
                ui.horizontal_wrapped(|ui| {
                    metric_chip(ui, s.chip_freq, &format!("{freq:.0} Hz"), p.accent_cyan, p);
                    metric_chip(ui, s.chip_vel, &format!("{wpm:.1} WPM"), p.accent_indigo, p);
                    metric_chip(ui, s.chip_level, &format!("{mag:.3}"), p.text_primary, p);
                    metric_chip(ui, s.chip_noise, &format!("{floor:.3}"), p.text_muted, p);
                    metric_chip(ui, s.chip_state, tone_lbl, tone_col, p);

                    if let Some((msg, is_err)) = &self.live_status {
                        ui.add_space(8.0);
                        ui.label(RichText::new(msg).size(12.0).color(if *is_err {
                            p.accent_red
                        } else {
                            p.text_muted
                        }));
                    }
                });
            }
        });

        ui.add_space(10.0);

        // Synchronized real-time graph card fills remaining height above bottom panel
        card_frame(p).show(ui, |ui| {
            if is_mobile {
                ui.label(
                    RichText::new(format!(
                        "{} {:.0} s",
                        s.graph_title_prefix, self.live_window_secs
                    ))
                    .strong()
                    .color(p.text_primary),
                );
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(s.scale_label).color(p.text_muted));
                    if ui
                        .add(egui::Button::new("−").min_size(Vec2::new(28.0, 28.0)))
                        .clicked()
                    {
                        self.live_window_secs = (self.live_window_secs - 5.0)
                            .clamp(MIN_WINDOW_SECONDS, MAX_HISTORY_SECONDS);
                    }
                    ui.spacing_mut().slider_width =
                        (ui.available_width() - 135.0).clamp(70.0, 160.0);
                    ui.add(
                        egui::Slider::new(
                            &mut self.live_window_secs,
                            MIN_WINDOW_SECONDS..=MAX_HISTORY_SECONDS,
                        )
                        .step_by(1.0)
                        .suffix(" s"),
                    );
                    if ui
                        .add(egui::Button::new("+").min_size(Vec2::new(28.0, 28.0)))
                        .clicked()
                    {
                        self.live_window_secs = (self.live_window_secs + 5.0)
                            .clamp(MIN_WINDOW_SECONDS, MAX_HISTORY_SECONDS);
                    }
                });
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    legend_dot(ui, p.accent_cyan_soft, s.legend_wave, p);
                    legend_dot(ui, p.accent_cyan, s.legend_envelope, p);
                    legend_dot(ui, p.accent_green, s.legend_pulse, p);
                    legend_dot(ui, p.accent_amber, s.legend_symbols, p);
                });
            } else {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "{} {:.0} s",
                            s.graph_title_prefix, self.live_window_secs
                        ))
                        .strong()
                        .color(p.text_primary),
                    );
                    ui.add_space(12.0);
                    ui.label(RichText::new(s.scale_label).color(p.text_muted));
                    if ui.small_button(" − ").clicked() {
                        self.live_window_secs = (self.live_window_secs - 5.0)
                            .clamp(MIN_WINDOW_SECONDS, MAX_HISTORY_SECONDS);
                    }
                    ui.add(
                        egui::Slider::new(
                            &mut self.live_window_secs,
                            MIN_WINDOW_SECONDS..=MAX_HISTORY_SECONDS,
                        )
                        .step_by(1.0)
                        .suffix(" s"),
                    );
                    if ui.small_button(" + ").clicked() {
                        self.live_window_secs = (self.live_window_secs + 5.0)
                            .clamp(MIN_WINDOW_SECONDS, MAX_HISTORY_SECONDS);
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        legend_dot(ui, p.accent_amber, s.legend_symbols, p);
                        ui.add_space(8.0);
                        legend_dot(ui, p.accent_green, s.legend_pulse, p);
                        ui.add_space(8.0);
                        legend_dot(ui, p.accent_cyan, s.legend_envelope, p);
                        ui.add_space(8.0);
                        legend_dot(ui, p.accent_cyan_soft, s.legend_wave, p);
                    });
                });
            }
            ui.add_space(6.0);
            let graph_h = if is_mobile {
                196.0
            } else {
                (ui.available_height() - 4.0).max(180.0)
            };
            let desired = Vec2::new(ui.available_width(), graph_h);
            paint_morse_scope(ui, desired, &self.scope, self.live_window_secs, None, p, s);
        });
    }

    fn render_generate_tab(
        &mut self,
        ui: &mut egui::Ui,
        p: &UiPalette,
        s: &Strings,
        is_mobile: bool,
    ) {
        let mut changed = false;

        card_frame(p).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(
                RichText::new(s.gen_title)
                    .size(16.0)
                    .strong()
                    .color(p.text_primary),
            );
            ui.label(RichText::new(s.gen_subtitle).color(p.text_muted));
            ui.add_space(10.0);

            ui.label(
                RichText::new(s.gen_input_label)
                    .strong()
                    .color(p.text_primary),
            );
            ui.add_space(4.0);
            let text_resp = ui.add(
                TextEdit::multiline(&mut self.gen_text)
                    .desired_rows(4)
                    .desired_width(f32::INFINITY)
                    .font(FontId::proportional(16.0))
                    .hint_text(s.gen_input_hint),
            );
            let text_changed = text_resp.changed();
            changed |= text_changed;

            ui.add_space(12.0);
            if is_mobile {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(s.gen_preview_label)
                            .strong()
                            .color(p.text_primary),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if self.gen_dirty {
                            ui.label(
                                RichText::new(s.gen_updating)
                                    .size(12.0)
                                    .color(p.accent_amber),
                            );
                        } else {
                            ui.label(
                                RichText::new(format!(
                                    "{} {:.1} s",
                                    s.gen_duration_prefix, self.gen_cached_duration_secs
                                ))
                                .size(12.0)
                                .color(p.accent_cyan),
                            );
                        }
                    });
                });
                #[cfg(target_arch = "wasm32")]
                if self.web_player.is_some() {
                    let follow_lbl = RichText::new(s.gen_follow_playback).size(12.0).color(
                        if self.gen_follow_playback {
                            p.accent_cyan
                        } else {
                            p.text_muted
                        },
                    );
                    ui.checkbox(&mut self.gen_follow_playback, follow_lbl);
                }
            } else {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(s.gen_preview_label)
                            .strong()
                            .color(p.text_primary),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if self.gen_dirty {
                            ui.label(
                                RichText::new(s.gen_updating)
                                    .size(12.0)
                                    .color(p.accent_amber),
                            );
                        } else {
                            ui.label(
                                RichText::new(format!(
                                    "{} {:.1} s",
                                    s.gen_duration_prefix, self.gen_cached_duration_secs
                                ))
                                .size(12.0)
                                .color(p.accent_cyan),
                            );
                        }
                        #[cfg(target_arch = "wasm32")]
                        if self.web_player.is_some() {
                            ui.add_space(12.0);
                            let follow_lbl = RichText::new(s.gen_follow_playback).size(12.0).color(
                                if self.gen_follow_playback {
                                    p.accent_cyan
                                } else {
                                    p.text_muted
                                },
                            );
                            ui.checkbox(&mut self.gen_follow_playback, follow_lbl);
                        }
                    });
                });
            }
            ui.add_space(4.0);
            #[cfg(target_arch = "wasm32")]
            let mut seek_to_secs: Option<f32> = None;
            Frame::new()
                .fill(p.plot_bg)
                .stroke(Stroke::new(1.0_f32, p.border))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::same(12))
                .show(ui, |ui| {
                    #[cfg(target_arch = "wasm32")]
                    if self.gen_show_spotlight {
                        if let Some(synth) = self.gen_cached_audio.as_ref() {
                            let progress = match self.web_player.as_ref() {
                                Some(player) => PlaybackProgress {
                                    elapsed: player.elapsed_secs(),
                                    total: player.duration_secs().max(0.01),
                                    is_playing: true,
                                },
                                None => PlaybackProgress {
                                    elapsed: self.gen_last_elapsed_secs.min(synth.duration_secs),
                                    total: synth.duration_secs.max(0.01),
                                    is_playing: false,
                                },
                            };
                            seek_to_secs = render_playback_spotlight(
                                ui,
                                synth,
                                progress,
                                &mut self.gen_follow_playback,
                                p,
                                s,
                            );
                            return;
                        }
                    }

                    ScrollArea::vertical()
                        .id_salt("gen_morse_preview")
                        .max_height(110.0)
                        .show(ui, |ui| {
                            let shown = if self.gen_cached_morse.is_empty() {
                                s.gen_no_symbols
                            } else {
                                &self.gen_cached_morse
                            };
                            ui.add(
                                egui::Label::new(
                                    RichText::new(shown)
                                        .font(FontId::monospace(17.0))
                                        .color(p.accent_amber),
                                )
                                .selectable(true)
                                .wrap(),
                            );
                        });
                });
            #[cfg(target_arch = "wasm32")]
            if let Some(offset_secs) = seek_to_secs {
                self.gen_follow_playback = false;
                if let Some(synth) = &self.gen_cached_audio {
                    match WebAudioPlayer::play_samples_from(
                        &synth.samples,
                        synth.sample_rate,
                        offset_secs,
                    ) {
                        Ok(player) => {
                            self.web_player = Some(player);
                            self.gen_show_spotlight = true;
                            self.gen_last_elapsed_secs = offset_secs;
                            self.gen_status = None;
                        }
                        Err(err) => {
                            self.gen_status = Some((err, true));
                        }
                    }
                }
            }

            ui.add_space(14.0);
            ui.label(
                RichText::new(s.gen_params_label)
                    .strong()
                    .color(p.text_primary),
            );
            ui.add_space(6.0);

            let prev_slider_w = ui.spacing().slider_width;
            if is_mobile {
                ui.spacing_mut().slider_width = (ui.available_width() * 0.42).clamp(85.0, 160.0);
            }
            egui::Grid::new("gen_params_grid")
                .num_columns(2)
                .spacing([if is_mobile { 10.0 } else { 18.0 }, 10.0])
                .show(ui, |ui| {
                    ui.label(RichText::new(s.gen_wpm_label).color(p.text_muted));
                    changed |= ui
                        .add(egui::Slider::new(&mut self.gen_wpm, 5.0..=40.0).suffix(" WPM"))
                        .changed();
                    ui.end_row();

                    ui.label(RichText::new(s.gen_freq_label).color(p.text_muted));
                    changed |= ui
                        .add(egui::Slider::new(&mut self.gen_freq, 300.0..=1200.0).suffix(" Hz"))
                        .changed();
                    ui.end_row();

                    ui.label(RichText::new(s.gen_sr_label).color(p.text_muted));
                    let prev_sr = self.gen_sample_rate;
                    egui::ComboBox::from_id_salt("gen_sr_combo")
                        .selected_text(format!("{} Hz", self.gen_sample_rate))
                        .show_ui(ui, |ui| {
                            for sr in [44100_u32, 48000, 32000] {
                                ui.selectable_value(
                                    &mut self.gen_sample_rate,
                                    sr,
                                    format!("{sr} Hz"),
                                );
                            }
                        });
                    changed |= self.gen_sample_rate != prev_sr;
                    ui.end_row();

                    ui.label(RichText::new(s.gen_noise_label).color(p.text_muted));
                    changed |= ui
                        .add(egui::Slider::new(&mut self.gen_noise, 0.0..=0.20).fixed_decimals(3))
                        .changed();
                    ui.end_row();
                });
            ui.spacing_mut().slider_width = prev_slider_w;

            if changed {
                self.gen_dirty = true;
                self.gen_last_edit_time = ui.ctx().input(|i| i.time);
                #[cfg(target_arch = "wasm32")]
                {
                    self.web_player = None;
                    if text_changed {
                        self.gen_show_spotlight = false;
                        self.gen_last_elapsed_secs = 0.0;
                    }
                }
            }

            let has_text = !self.gen_text.trim().is_empty();
            let btn_h = if is_mobile { 38.0 } else { 36.0 };
            #[cfg_attr(not(target_arch = "wasm32"), allow(unused_variables))]
            let play_w = if is_mobile { 132.0 } else { 140.0 };
            let mp3_w = if is_mobile { 148.0 } else { 190.0 };
            let wav_w = if is_mobile { 140.0 } else { 165.0 };
            let copy_w = if is_mobile { 116.0 } else { 120.0 };
            ui.add_space(16.0);
            ui.horizontal_wrapped(|ui| {
                #[cfg(target_arch = "wasm32")]
                {
                    let is_playing = self.web_player.is_some();
                    if is_playing {
                        let stop_btn = egui::Button::new(
                            RichText::new(s.gen_stop_play)
                                .strong()
                                .size(14.0)
                                .color(Color32::WHITE),
                        )
                        .fill(p.stop_btn_bg)
                        .min_size(Vec2::new(play_w, btn_h));
                        if ui.add(stop_btn).clicked() {
                            if let Some(pl) = self.web_player.take() {
                                self.gen_last_elapsed_secs = pl.elapsed_secs();
                            }
                            self.gen_status = None;
                        }
                    } else {
                        let play_btn = egui::Button::new(
                            RichText::new(s.gen_play)
                                .strong()
                                .size(14.0)
                                .color(p.on_accent_text),
                        )
                        .fill(p.accent_green)
                        .min_size(Vec2::new(play_w, btn_h));
                        if ui.add_enabled(has_text, play_btn).clicked() {
                            if self.gen_dirty || self.gen_cached_audio.is_none() {
                                self.flush_gen_debounce();
                            }
                            if let Some(synth) = &self.gen_cached_audio {
                                match WebAudioPlayer::play_samples(
                                    &synth.samples,
                                    synth.sample_rate,
                                ) {
                                    Ok(player) => {
                                        self.web_player = Some(player);
                                        self.gen_show_spotlight = true;
                                        self.gen_last_elapsed_secs = 0.0;
                                        self.gen_follow_playback = true;
                                        self.gen_status = None;
                                    }
                                    Err(err) => {
                                        self.gen_status = Some((err, true));
                                    }
                                }
                            }
                        }
                    }
                }

                let save_mp3_btn = egui::Button::new(
                    RichText::new(s.gen_save_mp3)
                        .strong()
                        .size(14.0)
                        .color(p.on_accent_text),
                )
                .fill(p.accent_cyan)
                .min_size(Vec2::new(mp3_w, btn_h));

                if ui.add_enabled(has_text, save_mp3_btn).clicked() {
                    if self.gen_dirty {
                        self.flush_gen_debounce();
                    }
                    #[cfg(not(target_arch = "wasm32"))]
                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter("Audio MP3", &["mp3"])
                        .set_file_name("morse.mp3")
                        .save_file()
                    {
                        match generate_morse_mp3(
                            &path,
                            &self.gen_text,
                            self.gen_wpm,
                            self.gen_freq,
                            self.gen_sample_rate,
                            self.gen_noise,
                        ) {
                            Ok(_) => {
                                let kb = std::fs::metadata(&path)
                                    .map(|m| m.len() as f32 / 1024.0)
                                    .unwrap_or(0.0);
                                self.gen_status =
                                    Some((format!("MP3: {} ({kb:.1} KB)", path.display()), false));
                            }
                            Err(err) => {
                                self.gen_status = Some((format!("{err}"), true));
                            }
                        }
                    }
                    #[cfg(target_arch = "wasm32")]
                    match encode_morse_mp3_bytes(
                        &self.gen_text,
                        self.gen_wpm,
                        self.gen_freq,
                        self.gen_sample_rate,
                        self.gen_noise,
                    ) {
                        Ok((bytes, _)) => {
                            match trigger_file_download("morse.mp3", "audio/mpeg", &bytes) {
                                Ok(_) => {
                                    let kb = bytes.len() as f32 / 1024.0;
                                    self.gen_status =
                                        Some((format!("MP3: morse.mp3 ({kb:.1} KB)"), false));
                                }
                                Err(err) => {
                                    self.gen_status = Some((err, true));
                                }
                            }
                        }
                        Err(err) => {
                            self.gen_status = Some((format!("{err}"), true));
                        }
                    }
                }

                let save_wav_btn =
                    egui::Button::new(RichText::new(s.gen_save_wav).color(p.text_primary))
                        .min_size(Vec2::new(wav_w, btn_h));
                if ui.add_enabled(has_text, save_wav_btn).clicked() {
                    if self.gen_dirty {
                        self.flush_gen_debounce();
                    }
                    #[cfg(not(target_arch = "wasm32"))]
                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter("Audio WAV", &["wav"])
                        .set_file_name("morse.wav")
                        .save_file()
                    {
                        match generate_morse_wav(
                            &path,
                            &self.gen_text,
                            self.gen_wpm,
                            self.gen_freq,
                            self.gen_sample_rate,
                            self.gen_noise,
                        ) {
                            Ok(_) => {
                                let kb = std::fs::metadata(&path)
                                    .map(|m| m.len() as f32 / 1024.0)
                                    .unwrap_or(0.0);
                                self.gen_status =
                                    Some((format!("WAV: {} ({kb:.1} KB)", path.display()), false));
                            }
                            Err(err) => {
                                self.gen_status = Some((format!("{err}"), true));
                            }
                        }
                    }
                    #[cfg(target_arch = "wasm32")]
                    match encode_morse_wav_bytes(
                        &self.gen_text,
                        self.gen_wpm,
                        self.gen_freq,
                        self.gen_sample_rate,
                        self.gen_noise,
                    ) {
                        Ok((bytes, _)) => {
                            match trigger_file_download("morse.wav", "audio/wav", &bytes) {
                                Ok(_) => {
                                    let kb = bytes.len() as f32 / 1024.0;
                                    self.gen_status =
                                        Some((format!("WAV: morse.wav ({kb:.1} KB)"), false));
                                }
                                Err(err) => {
                                    self.gen_status = Some((err, true));
                                }
                            }
                        }
                        Err(err) => {
                            self.gen_status = Some((format!("{err}"), true));
                        }
                    }
                }

                if ui
                    .add_enabled(
                        has_text,
                        egui::Button::new(s.copy_morse).min_size(Vec2::new(copy_w, btn_h)),
                    )
                    .clicked()
                {
                    if self.gen_dirty {
                        self.flush_gen_debounce();
                    }
                    ui.ctx().copy_text(self.gen_cached_morse.clone());
                    self.gen_status = Some((s.gen_copied_morse.to_string(), false));
                }
            });

            if let Some((msg, is_err)) = &self.gen_status {
                ui.add_space(12.0);
                status_banner(ui, msg, *is_err, p);
            }
        });
    }

    fn start_file_playback_from(&mut self, offset_secs: f32) {
        let Some(view) = self.file_result.as_ref() else {
            return;
        };
        let start_at = if offset_secs >= view.duration_secs - 0.05 {
            0.0
        } else {
            offset_secs.max(0.0)
        };
        #[cfg(target_arch = "wasm32")]
        let res = WebAudioPlayer::play_samples_from(&view.samples, view.sample_rate, start_at);
        #[cfg(not(target_arch = "wasm32"))]
        let res = NativeAudioPlayer::play_samples_from(&view.samples, view.sample_rate, start_at);

        match res {
            Ok(player) => {
                self.file_player = Some(player);
                self.file_playhead_secs = start_at;
            }
            Err(err) => {
                self.file_status = Some((err.to_string(), true));
            }
        }
    }

    fn handle_dropped_file(&mut self, file: egui::DroppedFileHandle) {
        self.tab = ActiveTab::File;
        self.file_player = None;
        self.file_playhead_secs = 0.0;
        self.file_was_playing_before_drag = false;

        #[cfg(target_arch = "wasm32")]
        {
            let name = file
                .path()
                .file_name()
                .and_then(|n| n.to_str())
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string())
                .unwrap_or_else(|| "audio".to_string());
            self.file_display_name = Some(name.clone());
            let slot = Rc::clone(&self.web_file_slot);
            wasm_bindgen_futures::spawn_local(async move {
                let res = match file.bytes_async().await {
                    Ok(bytes) => {
                        if bytes.len() > MAX_AUDIO_BYTES {
                            Err(format!(
                                "Audio file exceeds maximum allowed size ({} MB)",
                                MAX_AUDIO_BYTES / (1024 * 1024)
                            ))
                        } else {
                            Ok((name, bytes))
                        }
                    }
                    Err(err) => Err(format!(
                        "No se pudieron leer los datos del archivo soltado: {err}"
                    )),
                };
                *slot.borrow_mut() = Some(res);
            });
        }

        #[cfg(not(target_arch = "wasm32"))]
        {
            let path = file.path().to_path_buf();
            if path.exists() {
                self.file_display_name = Some(path.display().to_string());
                self.file_path = Some(path);
                self.decode_selected_file();
            } else {
                match file.bytes() {
                    Ok(bytes) => {
                        if bytes.len() > MAX_AUDIO_BYTES {
                            let msg = format!(
                                "Audio file exceeds maximum allowed size ({} MB)",
                                MAX_AUDIO_BYTES / (1024 * 1024)
                            );
                            self.file_status = Some((msg, true));
                            return;
                        }
                        let name = path
                            .file_name()
                            .and_then(|n| n.to_str())
                            .filter(|s| !s.is_empty())
                            .map(|s| s.to_string())
                            .unwrap_or_else(|| "audio".to_string());
                        let ext = name.rsplit('.').next();
                        match load_audio_bytes(bytes, ext) {
                            Ok(audio) => {
                                self.file_display_name = Some(name.clone());
                                self.process_loaded_audio(name, audio);
                            }
                            Err(err) => {
                                self.file_status = Some((format!("{err}"), true));
                            }
                        }
                    }
                    Err(err) => {
                        self.file_status = Some((
                            format!("No se pudieron leer los datos del archivo soltado: {err}"),
                            true,
                        ));
                    }
                }
            }
        }
    }

    fn render_file_tab(&mut self, ui: &mut egui::Ui, p: &UiPalette, s: &Strings, is_mobile: bool) {
        card_frame(p).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                let pick_btn = egui::Button::new(
                    RichText::new(s.file_open_btn)
                        .strong()
                        .color(p.on_accent_text),
                )
                .fill(p.accent_cyan)
                .min_size(Vec2::new(
                    if is_mobile { 170.0 } else { 190.0 },
                    if is_mobile { 36.0 } else { 32.0 },
                ));

                if ui.add(pick_btn).clicked() {
                    #[cfg(not(target_arch = "wasm32"))]
                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter(
                            "Audio (MP3, WAV, OGG, FLAC, M4A, AAC)",
                            &["mp3", "wav", "ogg", "flac", "m4a", "aac"],
                        )
                        .pick_file()
                    {
                        self.file_display_name = Some(path.display().to_string());
                        self.file_path = Some(path);
                        self.decode_selected_file();
                    }
                    #[cfg(target_arch = "wasm32")]
                    {
                        self.file_status = Some((s.msg_select_file.to_string(), false));
                        trigger_file_open(Rc::clone(&self.web_file_slot));
                    }
                }

                if let Some(name) = &self.file_display_name {
                    ui.add(
                        egui::Label::new(RichText::new(name).color(p.text_primary).monospace())
                            .wrap(),
                    );
                } else {
                    ui.label(RichText::new(s.file_none).color(p.text_muted));
                }
            });

            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut self.file_auto_freq, s.auto_freq);
                if !self.file_auto_freq {
                    ui.add(
                        egui::DragValue::new(&mut self.file_manual_freq)
                            .range(300.0..=1200.0)
                            .speed(5.0)
                            .suffix(" Hz"),
                    );
                }
                ui.add_space(10.0);
                ui.checkbox(&mut self.file_auto_wpm, s.file_auto_wpm);
                if !self.file_auto_wpm {
                    ui.add(
                        egui::DragValue::new(&mut self.file_manual_wpm)
                            .range(5.0..=45.0)
                            .speed(0.5)
                            .suffix(" WPM"),
                    );
                }
                ui.add_space(10.0);
                if ui
                    .add_enabled(
                        self.file_display_name.is_some(),
                        egui::Button::new(s.file_redecode),
                    )
                    .clicked()
                {
                    self.decode_selected_file();
                }
            });

            if let Some((msg, is_err)) = &self.file_status {
                ui.add_space(6.0);
                status_banner(ui, msg, *is_err, p);
            }
        });

        ui.add_space(10.0);

        enum FilePlayAction {
            PlayFrom(f32),
            Pause,
            StopReset,
        }
        let mut play_action: Option<FilePlayAction> = None;

        if let Some(view) = &self.file_result {
            let is_playing = self.file_player.is_some();
            let duration = view.duration_secs.max(0.01);
            let mut playhead = self.file_playhead_secs.clamp(0.0, duration);

            card_frame(p).show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    metric_chip(ui, s.file_chip_name, &view.file_name, p.text_primary, p);
                    metric_chip(
                        ui,
                        s.file_chip_dur,
                        &format!("{:.2}s", view.duration_secs),
                        p.text_muted,
                        p,
                    );
                    metric_chip(
                        ui,
                        s.file_chip_audio,
                        &format!("{} Hz / {} ch", view.sample_rate, view.channels),
                        p.text_muted,
                        p,
                    );
                    metric_chip(
                        ui,
                        s.file_chip_tone,
                        &format!("{:.0} Hz", view.detected_freq),
                        p.accent_cyan,
                        p,
                    );
                    metric_chip(
                        ui,
                        s.chip_vel,
                        &format!("{:.1} WPM ({:.1} ms)", view.estimated_wpm, view.dot_ms),
                        p.accent_indigo,
                        p,
                    );
                });
                ui.add_space(8.0);
                let scope_secs = view.duration_secs.clamp(0.5, MAX_HISTORY_SECONDS);
                let h = if is_mobile {
                    230.0
                } else {
                    (ui.available_height() - 46.0).max(160.0)
                };
                paint_morse_scope(
                    ui,
                    Vec2::new(ui.available_width(), h),
                    &view.scope,
                    scope_secs,
                    Some(playhead),
                    p,
                    s,
                );

                ui.add_space(8.0);
                let compact_bar = ui.available_width() < 500.0;
                let timer_text = format!(
                    "{} / {}",
                    format_time_secs(playhead),
                    format_time_secs(duration)
                );
                let btn_h = if compact_bar { 34.0 } else { 28.0 };
                let bar_h = if compact_bar { 30.0 } else { 24.0 };

                let mut render_scrub_bar =
                    |ui: &mut egui::Ui,
                     bar_w: f32,
                     playhead: &mut f32,
                     play_action: &mut Option<FilePlayAction>| {
                        let (bar_rect, bar_resp) = ui
                            .allocate_exact_size(Vec2::new(bar_w, bar_h), Sense::click_and_drag());
                        let bar_resp = bar_resp.on_hover_cursor(egui::CursorIcon::PointingHand);

                        let pointer_frac = |pos: Pos2| -> f32 {
                            ((pos.x - bar_rect.left()) / bar_rect.width().max(1.0)).clamp(0.0, 1.0)
                        };

                        if bar_resp.drag_started() {
                            self.file_was_playing_before_drag = is_playing;
                            if is_playing {
                                *play_action = Some(FilePlayAction::Pause);
                            }
                        }
                        if bar_resp.dragged() {
                            if let Some(pos) = bar_resp.interact_pointer_pos() {
                                *playhead = pointer_frac(pos) * duration;
                                self.file_playhead_secs = *playhead;
                            }
                        }
                        if bar_resp.drag_stopped() {
                            if let Some(pos) = bar_resp.interact_pointer_pos() {
                                *playhead = pointer_frac(pos) * duration;
                                self.file_playhead_secs = *playhead;
                            }
                            if self.file_was_playing_before_drag {
                                *play_action = Some(FilePlayAction::PlayFrom(*playhead));
                            }
                            self.file_was_playing_before_drag = false;
                        } else if bar_resp.clicked() {
                            if let Some(pos) = bar_resp.interact_pointer_pos() {
                                *playhead = pointer_frac(pos) * duration;
                                self.file_playhead_secs = *playhead;
                                if is_playing {
                                    *play_action = Some(FilePlayAction::PlayFrom(*playhead));
                                }
                            }
                        }

                        let bp = ui.painter();
                        let track_h = 6.0;
                        let track_rect = Rect::from_center_size(
                            bar_rect.center(),
                            Vec2::new(bar_rect.width(), track_h),
                        );
                        let track_color = Color32::from_rgba_unmultiplied(
                            p.border.r(),
                            p.border.g(),
                            p.border.b(),
                            if p.is_dark { 190 } else { 170 },
                        );
                        bp.rect_filled(track_rect, CornerRadius::same(3), track_color);

                        let frac = (*playhead / duration).clamp(0.0, 1.0);
                        let thumb_x = track_rect.left() + track_rect.width() * frac;
                        if frac > 0.0 {
                            let fill_rect = Rect::from_min_max(
                                track_rect.min,
                                Pos2::new(thumb_x, track_rect.bottom()),
                            );
                            bp.rect_filled(fill_rect, CornerRadius::same(3), p.accent_cyan);
                        }
                        let thumb_r = if compact_bar || bar_resp.hovered() || bar_resp.dragged() {
                            7.5
                        } else {
                            6.0
                        };
                        bp.circle_filled(
                            Pos2::new(thumb_x, track_rect.center().y),
                            thumb_r,
                            p.accent_cyan,
                        );
                        bp.circle_stroke(
                            Pos2::new(thumb_x, track_rect.center().y),
                            thumb_r,
                            Stroke::new(1.5_f32, p.panel_bg),
                        );
                    };

                if compact_bar {
                    ui.horizontal(|ui| {
                        let toggle_btn = if is_playing {
                            egui::Button::new(
                                RichText::new(s.file_pause)
                                    .strong()
                                    .size(12.5)
                                    .color(p.on_accent_text),
                            )
                            .fill(p.accent_amber)
                            .min_size(Vec2::new(108.0, btn_h))
                        } else {
                            egui::Button::new(
                                RichText::new(s.file_play)
                                    .strong()
                                    .size(12.5)
                                    .color(p.on_accent_text),
                            )
                            .fill(p.accent_green)
                            .min_size(Vec2::new(108.0, btn_h))
                        };
                        if ui.add(toggle_btn).clicked() {
                            if is_playing {
                                play_action = Some(FilePlayAction::Pause);
                            } else {
                                play_action = Some(FilePlayAction::PlayFrom(playhead));
                            }
                        }

                        let stop_btn = egui::Button::new(
                            RichText::new("■").strong().size(13.0).color(p.text_primary),
                        )
                        .min_size(Vec2::new(34.0, btn_h));
                        if ui
                            .add_enabled(is_playing || playhead > 0.0, stop_btn)
                            .clicked()
                        {
                            play_action = Some(FilePlayAction::StopReset);
                        }

                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(
                                RichText::new(&timer_text)
                                    .font(FontId::monospace(11.5))
                                    .color(p.text_muted),
                            );
                        });
                    });
                    let bar_w = ui.available_width().max(80.0);
                    render_scrub_bar(ui, bar_w, &mut playhead, &mut play_action);
                } else {
                    ui.horizontal(|ui| {
                        let toggle_btn = if is_playing {
                            egui::Button::new(
                                RichText::new(s.file_pause)
                                    .strong()
                                    .size(12.5)
                                    .color(p.on_accent_text),
                            )
                            .fill(p.accent_amber)
                            .min_size(Vec2::new(108.0, btn_h))
                        } else {
                            egui::Button::new(
                                RichText::new(s.file_play)
                                    .strong()
                                    .size(12.5)
                                    .color(p.on_accent_text),
                            )
                            .fill(p.accent_green)
                            .min_size(Vec2::new(108.0, btn_h))
                        };
                        if ui.add(toggle_btn).clicked() {
                            if is_playing {
                                play_action = Some(FilePlayAction::Pause);
                            } else {
                                play_action = Some(FilePlayAction::PlayFrom(playhead));
                            }
                        }

                        let stop_btn = egui::Button::new(
                            RichText::new("■").strong().size(13.0).color(p.text_primary),
                        )
                        .min_size(Vec2::new(30.0, btn_h));
                        if ui
                            .add_enabled(is_playing || playhead > 0.0, stop_btn)
                            .clicked()
                        {
                            play_action = Some(FilePlayAction::StopReset);
                        }

                        ui.add_space(8.0);
                        let timer_w = 104.0;
                        let bar_w = (ui.available_width() - timer_w - 8.0).max(80.0);
                        render_scrub_bar(ui, bar_w, &mut playhead, &mut play_action);

                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(
                                RichText::new(&timer_text)
                                    .font(FontId::monospace(11.5))
                                    .color(p.text_muted),
                            );
                        });
                    });
                }
            });
        } else {
            card_frame(p).show(ui, |ui| {
                ui.centered_and_justified(|ui| {
                    ui.label(
                        RichText::new(s.file_empty_hint)
                            .color(p.text_muted)
                            .size(14.0),
                    );
                });
            });
        }

        if let Some(action) = play_action {
            match action {
                FilePlayAction::PlayFrom(offset) => self.start_file_playback_from(offset),
                FilePlayAction::Pause => {
                    if let Some(pl) = self.file_player.take() {
                        self.file_playhead_secs = pl.elapsed_secs();
                    }
                }
                FilePlayAction::StopReset => {
                    self.file_player = None;
                    self.file_playhead_secs = 0.0;
                    self.file_was_playing_before_drag = false;
                }
            }
        }
    }
}

impl eframe::App for MorseGuiApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        // Handle files dropped onto the window from OS / browser.
        let dropped = ctx.input(|i| i.raw.dropped_files.clone());
        if let Some(file) = dropped.into_iter().next() {
            self.handle_dropped_file(file);
        }

        // Sync file audio playback progress and handle completion.
        if let Some(pl) = self.file_player.as_ref() {
            if pl.is_finished() {
                self.file_player = None;
                self.file_playhead_secs = 0.0;
            } else {
                self.file_playhead_secs = pl.elapsed_secs();
            }
        }
        if self.file_player.is_some() {
            #[cfg(not(target_arch = "wasm32"))]
            ctx.request_repaint_after(Duration::from_millis(16));
            #[cfg(target_arch = "wasm32")]
            ctx.request_repaint();
        }

        #[cfg(target_arch = "wasm32")]
        {
            self.poll_web_async_slots();
            if let Some(pl) = self.web_player.as_ref() {
                if pl.is_finished() {
                    self.gen_last_elapsed_secs = pl.duration_secs();
                    self.web_player = None;
                    self.gen_status = None;
                } else {
                    self.gen_last_elapsed_secs = pl.elapsed_secs();
                }
            }
        }

        // Anti-bounce (debounce) timer for Text-to-Morse synthesis & preview.
        if self.gen_dirty {
            let now = ctx.input(|i| i.time);
            if now - self.gen_last_edit_time >= GEN_DEBOUNCE_SECS {
                self.flush_gen_debounce();
            } else {
                #[cfg(not(target_arch = "wasm32"))]
                ctx.request_repaint_after(Duration::from_millis(80));
                #[cfg(target_arch = "wasm32")]
                ctx.request_repaint_after(std::time::Duration::from_millis(80));
            }
        }

        if self.is_capturing() {
            self.drain_live_audio();
            #[cfg(not(target_arch = "wasm32"))]
            ctx.request_repaint_after(Duration::from_millis(16));
            #[cfg(target_arch = "wasm32")]
            ctx.request_repaint();
        }
        #[cfg(target_arch = "wasm32")]
        {
            if self.web_player.is_some() {
                ctx.request_repaint();
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(50));
            }
        }

        let p = self.palette();
        let s = self.strings();
        let is_mobile = ctx.content_rect().width() < MOBILE_BREAKPOINT;

        egui::Panel::top("top_nav_bar")
            .frame(
                Frame::new()
                    .fill(p.panel_bg)
                    .stroke(Stroke::new(1.0_f32, p.border))
                    .inner_margin(if is_mobile {
                        Margin::symmetric(10, 8)
                    } else {
                        Margin::symmetric(16, 10)
                    }),
            )
            .show(ui, |ui| {
                self.render_top_bar(ui, &p, s, is_mobile);
            });

        if is_mobile {
            let mobile_content_w = (ctx.content_rect().width() - 16.0).max(200.0);
            egui::CentralPanel::default()
                .frame(Frame::new().fill(p.bg).inner_margin(Margin::same(8)))
                .show(ui, |ui| {
                    ScrollArea::vertical()
                        .id_salt("mobile_main_scroll")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.set_width(mobile_content_w);
                            match self.tab {
                                ActiveTab::Live => {
                                    self.render_live_tab(ui, &p, s, true);
                                    ui.add_space(10.0);
                                    render_two_line_output_card(
                                        ui,
                                        &self.live_morse,
                                        &self.live_text,
                                        "live_out",
                                        &p,
                                        s,
                                    );
                                }
                                ActiveTab::Generate => {
                                    self.render_generate_tab(ui, &p, s, true);
                                }
                                ActiveTab::File => {
                                    self.render_file_tab(ui, &p, s, true);
                                    if let Some(view) = &self.file_result {
                                        ui.add_space(10.0);
                                        render_two_line_output_card(
                                            ui,
                                            &view.morse,
                                            &view.text,
                                            "file_out",
                                            &p,
                                            s,
                                        );
                                    }
                                }
                            }
                            ui.add_space(12.0);
                        });
                });
        } else {
            // Reserve the bottom 2-line output panel BEFORE CentralPanel so it never clips.
            match self.tab {
                ActiveTab::Live => {
                    egui::Panel::bottom("two_line_output_panel")
                        .frame(Frame::new().fill(p.bg).inner_margin(Margin {
                            left: 14,
                            right: 14,
                            top: 0,
                            bottom: 12,
                        }))
                        .show(ui, |ui| {
                            render_two_line_output_card(
                                ui,
                                &self.live_morse,
                                &self.live_text,
                                "live_out",
                                &p,
                                s,
                            );
                        });
                }
                ActiveTab::File => {
                    if let Some(view) = &self.file_result {
                        egui::Panel::bottom("two_line_output_panel")
                            .frame(Frame::new().fill(p.bg).inner_margin(Margin {
                                left: 14,
                                right: 14,
                                top: 0,
                                bottom: 12,
                            }))
                            .show(ui, |ui| {
                                render_two_line_output_card(
                                    ui,
                                    &view.morse,
                                    &view.text,
                                    "file_out",
                                    &p,
                                    s,
                                );
                            });
                    }
                }
                ActiveTab::Generate => {}
            }

            egui::CentralPanel::default()
                .frame(Frame::new().fill(p.bg).inner_margin(Margin::same(14)))
                .show(ui, |ui| match self.tab {
                    ActiveTab::Live => self.render_live_tab(ui, &p, s, false),
                    ActiveTab::Generate => self.render_generate_tab(ui, &p, s, false),
                    ActiveTab::File => self.render_file_tab(ui, &p, s, false),
                });
        }

        // Translucent drop-zone overlay when dragging audio files over the window.
        let hovered_files = ctx.input(|i| i.raw.hovered_files.clone());
        if !hovered_files.is_empty() {
            let screen_rect = ctx.content_rect();
            let overlay_bg = if p.is_dark {
                Color32::from_rgba_unmultiplied(13, 16, 22, 210)
            } else {
                Color32::from_rgba_unmultiplied(241, 245, 249, 220)
            };
            let hovered_name = hovered_files.first().and_then(|f| {
                f.path
                    .as_ref()
                    .and_then(|path| path.file_name())
                    .and_then(|n| n.to_str())
                    .map(|s| s.to_string())
                    .or_else(|| {
                        if !f.mime.is_empty() {
                            Some(f.mime.clone())
                        } else {
                            None
                        }
                    })
            });

            egui::Area::new(egui::Id::unique("drop_file_overlay"))
                .order(egui::Order::Foreground)
                .fixed_pos(screen_rect.min)
                .show(&ctx, |ui| {
                    let (rect, _) = ui.allocate_exact_size(screen_rect.size(), Sense::hover());
                    let painter = ui.painter();
                    painter.rect_filled(rect, CornerRadius::ZERO, overlay_bg);
                    let card_rect = rect.shrink(28.0);
                    painter.rect_stroke(
                        card_rect,
                        CornerRadius::same(14),
                        Stroke::new(2.5_f32, p.accent_cyan),
                        StrokeKind::Inside,
                    );
                    painter.text(
                        Pos2::new(rect.center().x, rect.center().y - 16.0),
                        Align2::CENTER_CENTER,
                        s.file_drop_title,
                        FontId::proportional(24.0),
                        p.text_primary,
                    );
                    painter.text(
                        Pos2::new(rect.center().x, rect.center().y + 18.0),
                        Align2::CENTER_CENTER,
                        s.file_drop_subtitle,
                        FontId::proportional(13.5),
                        p.accent_cyan,
                    );
                    if let Some(name) = hovered_name {
                        painter.text(
                            Pos2::new(rect.center().x, rect.center().y + 44.0),
                            Align2::CENTER_CENTER,
                            name,
                            FontId::monospace(12.5),
                            p.text_muted,
                        );
                    }
                });
        }
    }
}

impl Drop for MorseGuiApp {
    fn drop(&mut self) {
        self.file_player = None;
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.capture = None;
        }
        #[cfg(target_arch = "wasm32")]
        {
            self.web_player = None;
            self.web_capture = None;
        }
    }
}

fn palette_for(dark_mode: bool) -> UiPalette {
    #[cfg(target_arch = "wasm32")]
    {
        if dark_mode {
            UiPalette::dark()
        } else {
            UiPalette::light()
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = dark_mode;
        UiPalette::dark()
    }
}

fn apply_theme(ctx: &egui::Context, p: &UiPalette) {
    let mut visuals = if p.is_dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    visuals.window_fill = p.bg;
    visuals.panel_fill = p.bg;
    visuals.faint_bg_color = p.panel_bg;
    visuals.extreme_bg_color = p.plot_bg;
    visuals.widgets.noninteractive.bg_fill = p.card_bg;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.border);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.inactive.bg_fill = p.input_bg;
    visuals.widgets.inactive.weak_bg_fill = p.input_bg;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, p.border);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.hovered.bg_fill = p.hover_bg;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, p.accent_cyan);
    visuals.widgets.active.bg_fill = p.active_bg;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, p.accent_cyan);
    visuals.selection.bg_fill = p.selection_bg;
    visuals.selection.stroke = Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(6);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(6);
    visuals.widgets.active.corner_radius = CornerRadius::same(6);
    ctx.set_visuals(visuals);
}

fn card_frame(p: &UiPalette) -> Frame {
    Frame::new()
        .fill(p.card_bg)
        .stroke(Stroke::new(1.0_f32, p.border))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(12))
}

fn tab_button(
    ui: &mut egui::Ui,
    current: &mut ActiveTab,
    target: ActiveTab,
    label: &str,
    p: &UiPalette,
) {
    tab_button_sized(ui, current, target, label, p, Vec2::new(112.0, 28.0));
}

fn tab_button_sized(
    ui: &mut egui::Ui,
    current: &mut ActiveTab,
    target: ActiveTab,
    label: &str,
    p: &UiPalette,
    size: Vec2,
) {
    let selected = *current == target;
    let font_size = if size.y > 30.0 { 12.0 } else { 13.5 };
    let btn = egui::Button::new(
        RichText::new(label)
            .size(font_size)
            .strong()
            .color(if selected {
                p.on_accent_text
            } else {
                p.text_primary
            }),
    )
    .fill(if selected { p.accent_cyan } else { p.input_bg })
    .min_size(size);
    if ui.add(btn).clicked() {
        *current = target;
    }
}

fn metric_chip(ui: &mut egui::Ui, key: &str, value: &str, val_color: Color32, p: &UiPalette) {
    Frame::new()
        .fill(p.plot_bg)
        .stroke(Stroke::new(1.0_f32, p.border))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                ui.label(RichText::new(key).size(10.5).strong().color(p.text_muted));
                ui.label(RichText::new(value).size(11.5).strong().color(val_color));
            });
        });
}

fn legend_dot(ui: &mut egui::Ui, color: Color32, text: &str, p: &UiPalette) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(10.0, 10.0), Sense::hover());
        ui.painter().circle_filled(rect.center(), 4.0, color);
        ui.label(RichText::new(text).size(11.0).color(p.text_muted));
    });
}

fn status_banner(ui: &mut egui::Ui, msg: &str, is_err: bool, p: &UiPalette) {
    let (bg, border, fg) = if is_err {
        (p.status_err_bg, p.accent_red, p.status_err_fg)
    } else {
        (p.status_ok_bg, p.accent_green, p.status_ok_fg)
    };
    Frame::new()
        .fill(bg)
        .stroke(Stroke::new(1.0_f32, border))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.label(RichText::new(msg).color(fg));
        });
}

fn render_two_line_output_card(
    ui: &mut egui::Ui,
    morse: &str,
    text: &str,
    id_salt: &str,
    p: &UiPalette,
    s: &Strings,
) {
    card_frame(p).show(ui, |ui| {
        if ui.available_width() < 420.0 {
            ui.vertical(|ui| {
                ui.label(
                    RichText::new(s.translation_title)
                        .strong()
                        .color(p.text_primary),
                );
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if ui.button(s.copy_morse).clicked() {
                        ui.ctx().copy_text(morse.trim().to_string());
                    }
                    if ui.button(s.copy_text).clicked() {
                        ui.ctx().copy_text(text.trim().to_string());
                    }
                });
            });
        } else {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(s.translation_title)
                        .strong()
                        .color(p.text_primary),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button(s.copy_text).clicked() {
                        ui.ctx().copy_text(text.trim().to_string());
                    }
                    if ui.button(s.copy_morse).clicked() {
                        ui.ctx().copy_text(morse.trim().to_string());
                    }
                });
            });
        }
        ui.add_space(6.0);
        Frame::new()
            .fill(p.plot_bg)
            .stroke(Stroke::new(1.0_f32, p.border))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ScrollArea::horizontal()
                    .id_salt((id_salt, "scroll"))
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(format!(
                                        "{} {}",
                                        s.label_morse,
                                        morse.trim_end()
                                    ))
                                    .font(FontId::monospace(15.5))
                                    .color(p.accent_amber),
                                )
                                .selectable(true),
                            );
                            ui.add_space(2.0);
                            ui.add(
                                egui::Label::new(
                                    RichText::new(format!("{} {}", s.label_text, text.trim_end()))
                                        .font(FontId::proportional(17.5))
                                        .strong()
                                        .color(p.text_primary),
                                )
                                .selectable(true),
                            );
                        });
                    });
            });
    });
}

fn paint_morse_scope(
    ui: &mut egui::Ui,
    desired_size: Vec2,
    scope: &ScopeBuffer,
    window_secs: f32,
    playhead_secs: Option<f32>,
    p: &UiPalette,
    s: &Strings,
) {
    let (rect, _resp) = ui.allocate_exact_size(desired_size, Sense::hover());
    let painter = ui.painter_at(rect);

    painter.rect_filled(rect, CornerRadius::same(8), p.plot_bg);
    painter.rect_stroke(
        rect,
        CornerRadius::same(8),
        Stroke::new(1.0_f32, p.border),
        StrokeKind::Inside,
    );

    let axis_h = 20.0;
    let plot_rect = Rect::from_min_max(rect.min, Pos2::new(rect.max.x, rect.max.y - axis_h));
    let h = plot_rect.height();
    let wave_rect = Rect::from_min_max(
        plot_rect.min,
        Pos2::new(plot_rect.max.x, plot_rect.min.y + h * 0.44),
    );
    let pulse_rect = Rect::from_min_max(
        Pos2::new(plot_rect.min.x, wave_rect.max.y),
        Pos2::new(plot_rect.max.x, wave_rect.max.y + h * 0.28),
    );
    let morse_rect =
        Rect::from_min_max(Pos2::new(plot_rect.min.x, pulse_rect.max.y), plot_rect.max);

    painter.line_segment(
        [
            Pos2::new(plot_rect.left(), wave_rect.bottom()),
            Pos2::new(plot_rect.right(), wave_rect.bottom()),
        ],
        Stroke::new(1.0_f32, p.border),
    );
    painter.line_segment(
        [
            Pos2::new(plot_rect.left(), pulse_rect.bottom()),
            Pos2::new(plot_rect.right(), pulse_rect.bottom()),
        ],
        Stroke::new(1.0_f32, p.border),
    );

    let tick_step = if window_secs <= 10.0 {
        2.0
    } else if window_secs <= 30.0 {
        5.0
    } else {
        10.0
    };
    let mut t = 0.0_f32;
    while t <= window_secs + 0.01 {
        let frac = 1.0 - (t / window_secs);
        let x = plot_rect.left() + frac * plot_rect.width();
        painter.line_segment(
            [
                Pos2::new(x, plot_rect.top()),
                Pos2::new(x, plot_rect.bottom()),
            ],
            Stroke::new(1.0_f32, p.grid),
        );
        let label = if t == 0.0 {
            "0s".to_string()
        } else {
            format!("-{t:.0}s")
        };
        let align = if t == 0.0 {
            Align2::RIGHT_CENTER
        } else if (t - window_secs).abs() < 0.1 {
            Align2::LEFT_CENTER
        } else {
            Align2::CENTER_CENTER
        };
        let text_x = if t == 0.0 {
            x - 4.0
        } else if (t - window_secs).abs() < 0.1 {
            x + 4.0
        } else {
            x
        };
        painter.text(
            Pos2::new(text_x, rect.bottom() - axis_h * 0.5),
            align,
            label,
            FontId::monospace(10.5),
            p.text_muted,
        );
        t += tick_step;
    }

    painter.text(
        Pos2::new(wave_rect.left() + 8.0, wave_rect.top() + 8.0),
        Align2::LEFT_TOP,
        s.band_wave,
        FontId::monospace(10.0),
        p.text_muted,
    );
    painter.text(
        Pos2::new(pulse_rect.left() + 8.0, pulse_rect.top() + 6.0),
        Align2::LEFT_TOP,
        s.band_pulse,
        FontId::monospace(10.0),
        p.text_muted,
    );
    painter.text(
        Pos2::new(morse_rect.left() + 8.0, morse_rect.top() + 6.0),
        Align2::LEFT_TOP,
        s.band_morse,
        FontId::monospace(10.0),
        p.text_muted,
    );

    if scope.frames.is_empty() {
        painter.text(
            Pos2::new(plot_rect.center().x, wave_rect.center().y + 8.0),
            Align2::CENTER_CENTER,
            s.waiting_audio,
            FontId::proportional(13.5),
            p.text_muted,
        );
        return;
    }

    let window_frames = ((window_secs * 1000.0) / scope.hop_ms.max(1.0)).max(1.0);
    let end_frame = scope.total_frames as f32;
    let start_frame = end_frame - window_frames;

    let frame_to_x = |f: f32| -> f32 {
        plot_rect.left() + ((f - start_frame) / window_frames) * plot_rect.width()
    };

    let frame_len = scope.frames.len();
    let mut first_visible = 0usize;
    while first_visible < frame_len && (scope.frames[first_visible].index as f32) < start_frame {
        first_visible += 1;
    }

    let mut max_wave = 0.10_f32;
    let mut max_mag = 0.08_f32;
    for fr in scope.frames.iter().skip(first_visible) {
        max_wave = max_wave.max(fr.wave_min.abs()).max(fr.wave_max.abs());
        max_mag = max_mag.max(fr.tone_mag).max(fr.high_thresh * 1.15);
    }

    let wave_mid_y = wave_rect.center().y;
    painter.line_segment(
        [
            Pos2::new(wave_rect.left(), wave_mid_y),
            Pos2::new(wave_rect.right(), wave_mid_y),
        ],
        Stroke::new(1.0_f32, p.wave_center),
    );

    let width_px = plot_rect.width().max(1.0) as usize;
    let mut env_points = Vec::with_capacity(width_px);
    let mut high_points = Vec::with_capacity(width_px);
    let mut low_points = Vec::with_capacity(width_px);

    let wave_amp_h = wave_rect.height() * 0.42;
    let mag_bottom = wave_rect.bottom() - 4.0;
    let mag_height = wave_rect.height() - 10.0;
    let pulse_low_y = pulse_rect.bottom() - 10.0;
    let pulse_high_y = pulse_rect.top() + 22.0;

    let mut cursor = first_visible;
    while cursor < frame_len {
        let first = scope.frames[cursor];
        let x0 = frame_to_x(first.index as f32).floor();
        let mut w_min = first.wave_min;
        let mut w_max = first.wave_max;
        let mut mag = first.tone_mag;
        let mut hi_th = first.high_thresh;
        let mut lo_th = first.low_thresh;
        let mut any_on = first.pulse_on;
        let mut last_idx = first.index;
        cursor += 1;

        while cursor < frame_len {
            let next = scope.frames[cursor];
            let nx = frame_to_x(next.index as f32).floor();
            if nx > x0 {
                break;
            }
            if next.wave_min < w_min {
                w_min = next.wave_min;
            }
            if next.wave_max > w_max {
                w_max = next.wave_max;
            }
            if next.tone_mag > mag {
                mag = next.tone_mag;
            }
            hi_th = next.high_thresh;
            lo_th = next.low_thresh;
            any_on |= next.pulse_on;
            last_idx = next.index;
            cursor += 1;
        }

        let x = x0.clamp(plot_rect.left(), plot_rect.right());
        let x_end = frame_to_x(last_idx as f32 + 1.0)
            .max(x + 1.0)
            .clamp(plot_rect.left(), plot_rect.right());

        let wy1 = wave_mid_y - (w_max / max_wave).clamp(-1.0, 1.0) * wave_amp_h;
        let wy2 = wave_mid_y - (w_min / max_wave).clamp(-1.0, 1.0) * wave_amp_h;
        painter.line_segment(
            [Pos2::new(x, wy1), Pos2::new(x, wy2.max(wy1 + 1.0))],
            Stroke::new(1.0_f32, p.accent_cyan_soft),
        );

        let mag_y = mag_bottom - (mag / max_mag).clamp(0.0, 1.0) * mag_height;
        let hi_y = mag_bottom - (hi_th / max_mag).clamp(0.0, 1.0) * mag_height;
        let lo_y = mag_bottom - (lo_th / max_mag).clamp(0.0, 1.0) * mag_height;
        env_points.push(Pos2::new(x, mag_y));
        high_points.push(Pos2::new(x, hi_y));
        low_points.push(Pos2::new(x, lo_y));

        if any_on {
            painter.rect_filled(
                Rect::from_min_max(Pos2::new(x, pulse_high_y), Pos2::new(x_end, pulse_low_y)),
                CornerRadius::ZERO,
                p.accent_green_soft,
            );
            painter.line_segment(
                [Pos2::new(x, pulse_high_y), Pos2::new(x_end, pulse_high_y)],
                Stroke::new(2.0_f32, p.accent_green),
            );
        } else {
            painter.line_segment(
                [Pos2::new(x, pulse_low_y), Pos2::new(x_end, pulse_low_y)],
                Stroke::new(1.2_f32, p.pulse_off_line),
            );
        }
    }

    if low_points.len() >= 2 {
        painter.add(egui::Shape::line(
            low_points,
            Stroke::new(1.0_f32, p.low_thresh_line),
        ));
    }
    if high_points.len() >= 2 {
        painter.add(egui::Shape::line(
            high_points,
            Stroke::new(1.2_f32, p.high_thresh_line),
        ));
    }
    if env_points.len() >= 2 {
        painter.add(egui::Shape::line(
            env_points,
            Stroke::new(1.8_f32, p.accent_cyan),
        ));
    }

    let sym_y = morse_rect.top() + morse_rect.height() * 0.42;
    let letter_y = morse_rect.bottom() - 16.0;

    for mark in &scope.morse_marks {
        let x1 = frame_to_x(mark.start_frame as f32);
        let x2 = frame_to_x(mark.end_frame as f32);
        if x2 < plot_rect.left() || x1 > plot_rect.right() {
            continue;
        }
        let cx1 = x1.clamp(plot_rect.left(), plot_rect.right());
        let cx2 = x2.clamp(plot_rect.left(), plot_rect.right());
        if mark.symbol == '.' {
            let cx = (cx1 + cx2) * 0.5;
            let r = ((cx2 - cx1) * 0.5).clamp(3.0, 5.5);
            painter.circle_filled(Pos2::new(cx, sym_y), r, p.accent_amber);
        } else {
            let bar = Rect::from_min_max(
                Pos2::new(cx1, sym_y - 4.0),
                Pos2::new(cx2.max(cx1 + 8.0), sym_y + 4.0),
            );
            painter.rect_filled(bar, CornerRadius::same(4), p.accent_amber);
        }
    }

    for lmark in &scope.letter_marks {
        let x1 = frame_to_x(lmark.start_frame as f32);
        let x2 = frame_to_x(lmark.end_frame as f32);
        let cx = (x1 + x2) * 0.5;
        if cx < plot_rect.left() || cx > plot_rect.right() {
            continue;
        }
        painter.text(
            Pos2::new(cx, letter_y),
            Align2::CENTER_CENTER,
            lmark.ch.to_string(),
            FontId::monospace(14.0),
            p.text_primary,
        );
    }

    if let Some(t_secs) = playhead_secs {
        let px = frame_to_x((t_secs * 1000.0) / scope.hop_ms.max(1.0));
        if px >= plot_rect.left() - 1.0 && px <= plot_rect.right() + 1.0 {
            let cx = px.clamp(plot_rect.left(), plot_rect.right());
            painter.line_segment(
                [
                    Pos2::new(cx, plot_rect.top()),
                    Pos2::new(cx, plot_rect.bottom()),
                ],
                Stroke::new(2.0_f32, p.accent_red),
            );
            let tri = vec![
                Pos2::new(cx - 5.0, plot_rect.top()),
                Pos2::new(cx + 5.0, plot_rect.top()),
                Pos2::new(cx, plot_rect.top() + 8.0),
            ];
            painter.add(egui::Shape::convex_polygon(tri, p.accent_red, Stroke::NONE));
        }
    }
}

fn format_time_secs(secs: f32) -> String {
    let clamped = secs.max(0.0);
    let mins = (clamped / 60.0).floor() as u32;
    let rem = clamped - (mins as f32) * 60.0;
    format!("{mins}:{rem:04.1}")
}

#[cfg(target_arch = "wasm32")]
struct PlaybackProgress {
    elapsed: f32,
    total: f32,
    is_playing: bool,
}

#[cfg(target_arch = "wasm32")]
fn render_playback_spotlight(
    ui: &mut egui::Ui,
    synth: &SynthesizedMorse,
    progress: PlaybackProgress,
    follow_playback: &mut bool,
    p: &UiPalette,
    s: &Strings,
) -> Option<f32> {
    let PlaybackProgress {
        elapsed,
        total,
        is_playing,
    } = progress;
    let mut seek_to_secs: Option<f32> = None;

    let active_tone = synth
        .tones
        .iter()
        .find(|t| elapsed >= t.start_secs && elapsed <= t.end_secs);

    let active_letter_idx = active_tone.map(|t| t.letter_index).or_else(|| {
        synth
            .letters
            .iter()
            .position(|l| elapsed >= l.start_secs && elapsed <= l.end_secs)
    });

    let scroll_target_idx = active_letter_idx.or_else(|| {
        synth
            .letters
            .iter()
            .position(|l| l.start_secs >= elapsed)
            .or_else(|| synth.letters.len().checked_sub(1))
    });

    let active_symbol_pos = active_tone.and_then(|active| {
        synth
            .tones
            .iter()
            .filter(|t| t.letter_index == active.letter_index)
            .position(|t| (t.start_secs - active.start_secs).abs() < 1e-6)
    });

    let dim_letter_color = Color32::from_rgba_unmultiplied(
        p.text_primary.r(),
        p.text_primary.g(),
        p.text_primary.b(),
        if p.is_dark { 58 } else { 70 },
    );
    let dim_symbol_color = Color32::from_rgba_unmultiplied(
        p.text_muted.r(),
        p.text_muted.g(),
        p.text_muted.b(),
        if p.is_dark { 52 } else { 64 },
    );
    let muted_active_sym = Color32::from_rgba_unmultiplied(
        p.accent_amber.r(),
        p.accent_amber.g(),
        p.accent_amber.b(),
        if p.is_dark { 96 } else { 110 },
    );
    let active_pill_fill = Color32::from_rgba_unmultiplied(
        p.accent_amber.r(),
        p.accent_amber.g(),
        p.accent_amber.b(),
        if p.is_dark { 42 } else { 32 },
    );
    let active_glow_fill = Color32::from_rgba_unmultiplied(
        p.accent_amber.r(),
        p.accent_amber.g(),
        p.accent_amber.b(),
        if p.is_dark { 82 } else { 64 },
    );
    let hover_tile_fill =
        Color32::from_rgba_unmultiplied(p.hover_bg.r(), p.hover_bg.g(), p.hover_bg.b(), 80);
    let sep_color = Color32::from_rgba_unmultiplied(
        p.text_muted.r(),
        p.text_muted.g(),
        p.text_muted.b(),
        if p.is_dark { 80 } else { 90 },
    );

    let scroll_region =
        Rect::from_min_size(ui.cursor().min, Vec2::new(ui.available_width(), 136.0));
    if is_playing && *follow_playback {
        let manual_scroll = ui.input(|i| {
            let pos = i.pointer.hover_pos().or_else(|| i.pointer.interact_pos());
            let Some(pos) = pos else {
                return false;
            };
            if !scroll_region.contains(pos) {
                return false;
            }
            let wheel = i.smooth_scroll_delta.y.abs() > 0.1
                || i.events.iter().any(
                    |e| matches!(e, egui::Event::MouseWheel { delta, .. } if delta.y.abs() > 0.1),
                );
            let on_scrollbar = pos.x >= scroll_region.right() - 22.0
                && (i.pointer.primary_pressed() || i.pointer.primary_down());
            let drag_scroll = i.pointer.primary_down() && i.pointer.delta().y.abs() > 1.5;
            wheel || on_scrollbar || drag_scroll
        });
        if manual_scroll {
            *follow_playback = false;
        }
    }

    ScrollArea::vertical()
        .id_salt("gen_morse_preview_anim")
        .max_height(136.0)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 8.0);
            ui.horizontal_wrapped(|ui| {
                for (l_idx, letter) in synth.letters.iter().enumerate() {
                    if letter.word_break_before {
                        let (sep_rect, _) =
                            ui.allocate_exact_size(Vec2::new(16.0, 52.0), Sense::hover());
                        ui.painter().text(
                            sep_rect.center(),
                            Align2::CENTER_CENTER,
                            "/",
                            FontId::monospace(16.0),
                            sep_color,
                        );
                    }

                    let dot_w = 7.0_f32;
                    let dash_w = 16.0_f32;
                    let sym_gap = 4.0_f32;
                    let sym_count = letter.code.chars().count();
                    let code_w: f32 = letter
                        .code
                        .chars()
                        .map(|c| if c == '-' { dash_w } else { dot_w })
                        .sum::<f32>()
                        + sym_gap * sym_count.saturating_sub(1) as f32;
                    let tile_w = (code_w + 16.0).max(34.0);
                    let tile_h = 52.0_f32;

                    let (rect, resp) =
                        ui.allocate_exact_size(Vec2::new(tile_w, tile_h), Sense::click());
                    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                    if resp.clicked() {
                        seek_to_secs = Some(letter.start_secs);
                        *follow_playback = false;
                    }
                    if is_playing && *follow_playback && scroll_target_idx == Some(l_idx) {
                        ui.scroll_to_rect(rect.expand2(Vec2::new(0.0, 8.0)), Some(Align::Center));
                    }
                    let painter = ui.painter();
                    let is_active_letter = active_letter_idx == Some(l_idx);

                    if is_active_letter {
                        painter.rect_filled(rect, CornerRadius::same(8), active_pill_fill);
                        painter.rect_stroke(
                            rect,
                            CornerRadius::same(8),
                            Stroke::new(1.5_f32, p.accent_amber),
                            StrokeKind::Inside,
                        );
                    } else if resp.hovered() {
                        painter.rect_filled(rect, CornerRadius::same(8), hover_tile_fill);
                        painter.rect_stroke(
                            rect,
                            CornerRadius::same(8),
                            Stroke::new(1.0_f32, p.border),
                            StrokeKind::Inside,
                        );
                    }

                    let letter_pos = Pos2::new(rect.center().x, rect.top() + 18.0);
                    painter.text(
                        letter_pos,
                        Align2::CENTER_CENTER,
                        letter.ch.to_string(),
                        FontId::proportional(if is_active_letter { 20.0 } else { 18.0 }),
                        if is_active_letter {
                            p.text_primary
                        } else {
                            dim_letter_color
                        },
                    );

                    let sym_y = rect.bottom() - 13.0;
                    let mut x = rect.center().x - code_w * 0.5;
                    for (s_idx, sym) in letter.code.chars().enumerate() {
                        let is_sounding_sym = is_active_letter && active_symbol_pos == Some(s_idx);
                        let color = if is_sounding_sym {
                            p.accent_amber
                        } else if is_active_letter {
                            muted_active_sym
                        } else {
                            dim_symbol_color
                        };

                        if sym == '.' {
                            let cx = x + dot_w * 0.5;
                            let r = if is_sounding_sym { 4.2 } else { 2.8 };
                            if is_sounding_sym {
                                painter.circle_filled(Pos2::new(cx, sym_y), 7.0, active_glow_fill);
                            }
                            painter.circle_filled(Pos2::new(cx, sym_y), r, color);
                            x += dot_w + sym_gap;
                        } else {
                            let half_h = if is_sounding_sym { 3.2 } else { 2.0 };
                            let bar = Rect::from_min_max(
                                Pos2::new(x, sym_y - half_h),
                                Pos2::new(x + dash_w, sym_y + half_h),
                            );
                            if is_sounding_sym {
                                painter.rect_filled(
                                    bar.expand(2.5),
                                    CornerRadius::same(5),
                                    active_glow_fill,
                                );
                            }
                            painter.rect_filled(bar, CornerRadius::same(3), color);
                            x += dash_w + sym_gap;
                        }
                    }
                }
            });
        });

    ui.add_space(10.0);

    let (tone_label, is_tone_on) = match active_tone.map(|t| t.symbol) {
        Some('.') => (s.tone_dot, true),
        Some('-') => (s.tone_dash, true),
        _ => (s.tone_pause, false),
    };

    let timer_text = format!("{elapsed:.1}s / {total:.1}s");
    let track_color = Color32::from_rgba_unmultiplied(
        p.border.r(),
        p.border.g(),
        p.border.b(),
        if p.is_dark { 170 } else { 150 },
    );
    let frac = (elapsed / total).clamp(0.0, 1.0);
    let paint_progress = |ui: &mut egui::Ui, bar_w: f32| {
        let (bar_rect, _) = ui.allocate_exact_size(Vec2::new(bar_w, 8.0), Sense::hover());
        ui.painter()
            .rect_filled(bar_rect, CornerRadius::same(4), track_color);
        if frac > 0.0 {
            let fill_rect = Rect::from_min_max(
                bar_rect.min,
                Pos2::new(bar_rect.left() + bar_rect.width() * frac, bar_rect.bottom()),
            );
            ui.painter()
                .rect_filled(fill_rect, CornerRadius::same(4), p.accent_amber);
        }
    };

    if ui.available_width() < 420.0 {
        ui.horizontal(|ui| {
            let (dot_rect, _) = ui.allocate_exact_size(Vec2::new(16.0, 16.0), Sense::hover());
            let dp = ui.painter();
            if is_tone_on {
                dp.circle_filled(dot_rect.center(), 7.5, active_glow_fill);
                dp.circle_filled(dot_rect.center(), 4.5, p.accent_amber);
            } else {
                dp.circle_filled(dot_rect.center(), 4.0, dim_symbol_color);
            }
            ui.label(
                RichText::new(tone_label)
                    .size(11.5)
                    .strong()
                    .color(if is_tone_on {
                        p.accent_amber
                    } else {
                        p.text_muted
                    }),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new(&timer_text)
                        .font(FontId::monospace(11.5))
                        .color(p.text_muted),
                );
            });
        });
        ui.add_space(4.0);
        let bar_w = ui.available_width().max(60.0);
        paint_progress(ui, bar_w);
    } else {
        ui.horizontal(|ui| {
            let (dot_rect, _) = ui.allocate_exact_size(Vec2::new(16.0, 16.0), Sense::hover());
            let dp = ui.painter();
            if is_tone_on {
                dp.circle_filled(dot_rect.center(), 7.5, active_glow_fill);
                dp.circle_filled(dot_rect.center(), 4.5, p.accent_amber);
            } else {
                dp.circle_filled(dot_rect.center(), 4.0, dim_symbol_color);
            }

            ui.add_sized(
                [86.0, 16.0],
                egui::Label::new(RichText::new(tone_label).size(11.5).strong().color(
                    if is_tone_on {
                        p.accent_amber
                    } else {
                        p.text_muted
                    },
                )),
            );

            let bar_w = (ui.available_width() - 96.0).max(60.0);
            paint_progress(ui, bar_w);

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new(&timer_text)
                        .font(FontId::monospace(11.5))
                        .color(p.text_muted),
                );
            });
        });
    }

    seek_to_secs
}

fn estimate_morse_duration_secs(morse: &str, wpm: f32) -> f32 {
    if morse.is_empty() || wpm <= 0.0 {
        return 0.0;
    }
    let unit_secs = 1.2 / wpm;
    let mut units = 0.0_f32;
    let words: Vec<&str> = morse.split(" / ").collect();
    for (wi, word) in words.iter().enumerate() {
        let letters: Vec<&str> = word.split_whitespace().collect();
        for (li, code) in letters.iter().enumerate() {
            for (si, sym) in code.chars().enumerate() {
                units += match sym {
                    '.' => 1.0,
                    '-' => 3.0,
                    _ => 0.0,
                };
                if si + 1 < code.len() {
                    units += 1.0;
                }
            }
            if li + 1 < letters.len() {
                units += 3.0;
            }
        }
        if wi + 1 < words.len() {
            units += 7.0;
        }
    }
    0.4 + units * unit_secs
}

/// Launches the dark-theme desktop GUI (`eframe` / `egui`).
#[cfg(not(target_arch = "wasm32"))]
pub fn run_gui() -> anyhow::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Morse Decoder Studio")
            .with_inner_size([1140.0, 760.0])
            .with_min_inner_size([860.0, 620.0]),
        ..Default::default()
    };

    eframe::run_native(
        "Morse Decoder Studio",
        options,
        Box::new(|cc| Ok(Box::new(MorseGuiApp::new(cc)))),
    )
    .map_err(|err| anyhow::anyhow!("Failed to launch GUI: {err}"))?;

    Ok(())
}
