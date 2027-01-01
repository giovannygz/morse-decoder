#[cfg(not(target_arch = "wasm32"))]
fn main() -> anyhow::Result<()> {
    native_main()
}

#[cfg(not(target_arch = "wasm32"))]
fn native_main() -> anyhow::Result<()> {
    use std::path::PathBuf;

    use clap::{Parser, Subcommand};

    use morse_decoder::audio_file::{generate_morse_mp3, generate_morse_wav, load_audio_file};
    use morse_decoder::dsp::{envelope_to_segments, extract_envelope};
    use morse_decoder::gui::run_gui;
    use morse_decoder::live::{list_input_devices, run_live_decoder, LiveConfig};
    use morse_decoder::timing::decode_segments;

    #[derive(Parser)]
    #[command(
        name = "morse-decoder",
        version,
        about = "Decodificador y generador de código Morse (GUI en tema oscuro y CLI) con soporte MP3, WAV, OGG, FLAC y M4A."
    )]
    struct Cli {
        #[command(subcommand)]
        command: Option<Commands>,
    }

    #[derive(Subcommand)]
    enum Commands {
        /// Abre la interfaz gráfica en tema oscuro
        Gui,
        /// Decodifica código Morse desde un archivo de audio (MP3, WAV, OGG, FLAC, M4A/AAC)
        File {
            /// Ruta del archivo de audio
            path: PathBuf,
            /// Frecuencia del tono en Hz (si se omite, se detecta automáticamente)
            #[arg(long)]
            freq: Option<f32>,
            /// Velocidad fija en WPM (si se omite, se estima automáticamente)
            #[arg(long)]
            wpm: Option<f32>,
            /// Umbral manual de magnitud Goertzel (0.0..1.0)
            #[arg(long)]
            threshold: Option<f32>,
            /// Mostrar también los símbolos Morse (puntos y rayas)
            #[arg(long)]
            show_morse: bool,
            /// Mostrar información de diagnóstico por stderr
            #[arg(long)]
            verbose: bool,
        },
        /// Decodifica código Morse en tiempo real desde un micrófono o entrada de audio
        Live {
            /// Nombre (o subcadena) del dispositivo de entrada
            #[arg(long)]
            device: Option<String>,
            /// Frecuencia del tono en Hz (si se omite, se detecta automáticamente)
            #[arg(long)]
            freq: Option<f32>,
            /// Velocidad inicial en WPM
            #[arg(long, default_value_t = 15.0)]
            wpm: f32,
            /// Mantener fija la velocidad en WPM sin ajuste adaptativo
            #[arg(long)]
            fixed_wpm: bool,
            /// Umbral manual de magnitud Goertzel (0.0..1.0)
            #[arg(long)]
            threshold: Option<f32>,
            /// Amplitud mínima de señal para activar la detección
            #[arg(long, default_value_t = 0.02)]
            min_amplitude: f32,
            /// Mostrar también los símbolos Morse en 2 líneas (Morse / Texto)
            #[arg(long)]
            show_morse: bool,
            /// Mostrar medidor en vivo de frecuencia, nivel de señal y ruido
            #[arg(long)]
            meter: bool,
            /// Mostrar información de diagnóstico por stderr
            #[arg(long)]
            verbose: bool,
        },
        /// Lista los dispositivos de entrada de audio disponibles
        Devices,
        /// Genera un archivo de audio (MP3 o WAV según extensión) con código Morse
        Generate {
            /// Texto a codificar en Morse
            text: String,
            /// Ruta del archivo de salida (.mp3 o .wav)
            #[arg(short, long)]
            output: PathBuf,
            /// Velocidad en palabras por minuto (WPM)
            #[arg(long, default_value_t = 20.0)]
            wpm: f32,
            /// Frecuencia del tono en Hz
            #[arg(long, default_value_t = 700.0)]
            freq: f32,
            /// Frecuencia de muestreo en Hz
            #[arg(long, default_value_t = 44100)]
            sample_rate: u32,
            /// Amplitud de ruido blanco añadido (0.0..1.0)
            #[arg(long, default_value_t = 0.0)]
            noise: f32,
        },
    }

    let cli = Cli::parse();

    match cli.command {
        None | Some(Commands::Gui) => {
            run_gui()?;
        }
        Some(Commands::File {
            path,
            freq,
            wpm,
            threshold,
            show_morse,
            verbose,
        }) => {
            let audio = load_audio_file(&path)?;
            let envelope = extract_envelope(&audio.samples, audio.sample_rate, freq)?;
            let segments = envelope_to_segments(&envelope, threshold);
            let result = decode_segments(&segments, wpm);

            if verbose {
                eprintln!(
                    "Archivo: {} | {:.2}s | {} Hz | {} ch",
                    path.display(),
                    audio.duration_secs,
                    audio.sample_rate,
                    audio.channels
                );
                eprintln!(
                    "Tono detectado: {:.0} Hz | Velocidad estimada: {:.1} WPM | Punto: {:.1} ms",
                    envelope.detected_freq, result.estimated_wpm, result.dot_ms
                );
            }

            if show_morse {
                println!("Morse: {}", result.morse);
                println!("Texto: {}", result.text);
            } else {
                println!("{}", result.text);
            }
        }
        Some(Commands::Live {
            device,
            freq,
            wpm,
            fixed_wpm,
            threshold,
            min_amplitude,
            show_morse,
            meter,
            verbose,
        }) => {
            run_live_decoder(LiveConfig {
                device_name: device,
                freq,
                wpm,
                fixed_wpm,
                threshold,
                min_amplitude,
                show_morse,
                meter,
                verbose,
            })?;
        }
        Some(Commands::Devices) => {
            let devices = list_input_devices()?;
            if devices.is_empty() {
                println!("No se encontraron dispositivos de entrada de audio.");
            } else {
                for (i, name) in devices.iter().enumerate() {
                    println!("{}: {}", i + 1, name);
                }
            }
        }
        Some(Commands::Generate {
            text,
            output,
            wpm,
            freq,
            sample_rate,
            noise,
        }) => {
            let is_mp3 = output
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("mp3"));
            let morse = if is_mp3 {
                generate_morse_mp3(&output, &text, wpm, freq, sample_rate, noise)?
            } else {
                generate_morse_wav(&output, &text, wpm, freq, sample_rate, noise)?
            };
            println!("Generado: {}", output.display());
            println!("Morse: {}", morse);
        }
    }

    Ok(())
}

#[cfg(target_arch = "wasm32")]
fn main() {
    use wasm_bindgen::JsCast;

    console_error_panic_hook::set_once();

    wasm_bindgen_futures::spawn_local(async {
        let Some(window) = web_sys::window() else {
            return;
        };
        let Some(document) = window.document() else {
            return;
        };
        let Some(canvas_elem) = document.get_element_by_id("morse_canvas") else {
            web_sys::console::error_1(&"No se encontró <canvas id='morse_canvas'>".into());
            return;
        };
        let Ok(canvas) = canvas_elem.dyn_into::<web_sys::HtmlCanvasElement>() else {
            return;
        };

        let start_result = eframe::WebRunner::new()
            .start(
                canvas,
                eframe::WebOptions::default(),
                Box::new(|cc| Ok(Box::new(morse_decoder::gui::MorseGuiApp::new(cc)))),
            )
            .await;

        if let Some(overlay) = document.get_element_by_id("loading_overlay") {
            match start_result {
                Ok(_) => overlay.remove(),
                Err(err) => {
                    overlay.set_text_content(Some(&format!(
                        "Error al iniciar WebAssembly/WebGL: {err:?}"
                    )));
                    web_sys::console::error_1(&err);
                }
            }
        }
    });
}
