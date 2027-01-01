use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;

use js_sys::{Array, ArrayBuffer, Object, Promise, Reflect, Uint8Array};
use wasm_bindgen::closure::Closure;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;
use web_sys::{
    AudioBufferSourceNode, AudioContext, AudioProcessingEvent, Blob, BlobPropertyBag,
    HtmlAnchorElement, HtmlInputElement, MediaDeviceInfo, MediaDeviceKind, MediaStream,
    MediaStreamAudioSourceNode, MediaStreamConstraints, MediaStreamTrack, ScriptProcessorNode, Url,
};

use crate::audio_file::MAX_AUDIO_BYTES;

/// Maximum buffered audio chunks if the browser tab is backgrounded.
const MAX_QUEUED_CHUNKS: usize = 200;

/// Browser `localStorage` keys for persisting user preferences.
pub const STORAGE_KEY_DEVICE_ID: &str = "morse_decoder_audio_device_id";
pub const STORAGE_KEY_DEVICE_LABEL: &str = "morse_decoder_audio_device_label";
pub const STORAGE_KEY_THEME: &str = "morse_decoder_theme";
pub const STORAGE_KEY_LANG: &str = "morse_decoder_lang";

/// Reads a value from browser `localStorage`, returning `None` if missing or unavailable.
pub fn storage_get(key: &str) -> Option<String> {
    let window = web_sys::window()?;
    let storage = window.local_storage().ok()??;
    storage.get_item(key).ok()?
}

/// Writes a value to browser `localStorage`, ignoring errors if storage is blocked.
pub fn storage_set(key: &str, value: &str) {
    if let Some(window) = web_sys::window() {
        if let Ok(Some(storage)) = window.local_storage() {
            let _ = storage.set_item(key, value);
        }
    }
}

/// Describes a browser audio input device.
#[derive(Debug, Clone)]
pub struct WebAudioDevice {
    pub id: String,
    pub label: String,
}

/// Shared async result slots for browser media API callbacks.
pub type WebDevicesSlot = Rc<RefCell<Option<Result<Vec<WebAudioDevice>, String>>>>;
pub type WebCaptureSlot = Rc<RefCell<Option<Result<WebCaptureHandle, String>>>>;
pub type WebFileSlot = Rc<RefCell<Option<Result<(String, Vec<u8>), String>>>>;

/// Active browser audio playback handle using Web Audio API (`AudioBufferSourceNode`).
pub struct WebAudioPlayer {
    audio_ctx: AudioContext,
    source: AudioBufferSourceNode,
    _on_ended: Closure<dyn FnMut()>,
    finished: Rc<Cell<bool>>,
    started_at_ctx_time: f64,
    offset_secs: f32,
    duration_secs: f32,
}

impl WebAudioPlayer {
    pub fn play_samples(samples: &[f32], sample_rate: u32) -> Result<Self, String> {
        Self::play_samples_from(samples, sample_rate, 0.0)
    }

    pub fn play_samples_from(
        samples: &[f32],
        sample_rate: u32,
        start_offset_secs: f32,
    ) -> Result<Self, String> {
        if samples.is_empty() {
            return Err("No hay audio para reproducir.".to_string());
        }
        if sample_rate == 0 {
            return Err("Frecuencia de muestreo inválida.".to_string());
        }

        let total_duration_secs = samples.len() as f32 / sample_rate as f32;
        let clamped_offset = start_offset_secs.clamp(0.0, total_duration_secs);
        let start_sample = ((clamped_offset * sample_rate as f32).round() as usize)
            .min(samples.len().saturating_sub(1));
        let slice = &samples[start_sample..];
        let actual_offset_secs = start_sample as f32 / sample_rate as f32;

        let audio_ctx = AudioContext::new().map_err(js_err_to_string)?;
        let _ = audio_ctx.resume();

        let buffer = audio_ctx
            .create_buffer(1, slice.len() as u32, sample_rate as f32)
            .map_err(js_err_to_string)?;
        buffer.copy_to_channel(slice, 0).map_err(js_err_to_string)?;

        let source = audio_ctx.create_buffer_source().map_err(js_err_to_string)?;
        source.set_buffer(Some(&buffer));
        source
            .connect_with_audio_node(&audio_ctx.destination())
            .map_err(js_err_to_string)?;

        let finished = Rc::new(Cell::new(false));
        let finished_clone = Rc::clone(&finished);
        let on_ended = Closure::<dyn FnMut()>::new(move || {
            finished_clone.set(true);
        });
        #[allow(deprecated)]
        source.set_onended(Some(on_ended.as_ref().unchecked_ref()));
        source.start().map_err(js_err_to_string)?;
        let started_at_ctx_time = audio_ctx.current_time();

        Ok(Self {
            audio_ctx,
            source,
            _on_ended: on_ended,
            finished,
            started_at_ctx_time,
            offset_secs: actual_offset_secs,
            duration_secs: total_duration_secs,
        })
    }

    pub fn is_finished(&self) -> bool {
        self.finished.get()
    }

    pub fn elapsed_secs(&self) -> f32 {
        (self.offset_secs
            + (self.audio_ctx.current_time() - self.started_at_ctx_time).max(0.0) as f32)
            .min(self.duration_secs)
    }

    pub fn duration_secs(&self) -> f32 {
        self.duration_secs
    }
}

impl Drop for WebAudioPlayer {
    fn drop(&mut self) {
        #[allow(deprecated)]
        self.source.set_onended(None);
        #[allow(deprecated)]
        let _ = self.source.stop();
        let _ = self.source.disconnect();
        let _ = self.audio_ctx.close();
    }
}

/// Active browser microphone capture handle.
/// Stops every media track and closes the `AudioContext` on drop.
pub struct WebCaptureHandle {
    stream: MediaStream,
    audio_ctx: AudioContext,
    _source: MediaStreamAudioSourceNode,
    #[allow(deprecated)]
    processor: ScriptProcessorNode,
    _closure: Closure<dyn FnMut(AudioProcessingEvent)>,
    pub sample_rate: u32,
    pub device_label: String,
}

impl Drop for WebCaptureHandle {
    fn drop(&mut self) {
        self.processor.set_onaudioprocess(None);
        let _ = self.processor.disconnect();
        let _ = self._source.disconnect();
        let tracks = self.stream.get_tracks();
        for i in 0..tracks.length() {
            if let Ok(track) = tracks.get(i).dyn_into::<MediaStreamTrack>() {
                track.stop();
            }
        }
        let _ = self.audio_ctx.close();
    }
}

fn js_err_to_string(err: JsValue) -> String {
    err.as_string()
        .or_else(|| {
            js_sys::Reflect::get(&err, &JsValue::from_str("message"))
                .ok()
                .and_then(|v| v.as_string())
        })
        .unwrap_or_else(|| format!("{err:?}"))
}

/// Enumerates browser audio input devices asynchronously via `navigator.mediaDevices.enumerateDevices()`.
pub fn request_audio_devices(out: WebDevicesSlot, is_es: bool) {
    wasm_bindgen_futures::spawn_local(async move {
        let result = async {
            let window = web_sys::window().ok_or("No hay objeto window disponible.")?;
            let media_devices = window.navigator().media_devices().map_err(|_| {
                "Este navegador no expone navigator.mediaDevices (requiere HTTPS o localhost)."
            })?;
            let promise = media_devices
                .enumerate_devices()
                .map_err(js_err_to_string)?;
            let js_val = JsFuture::from(promise).await.map_err(js_err_to_string)?;
            let list = Array::from(&js_val);
            let mut devices = Vec::new();
            let mut unnamed_idx = 1usize;

            for i in 0..list.length() {
                if let Ok(info) = list.get(i).dyn_into::<MediaDeviceInfo>() {
                    if info.kind() == MediaDeviceKind::Audioinput {
                        let id = info.device_id();
                        let raw_label = info.label();
                        let label = if raw_label.trim().is_empty() {
                            let l = if is_es {
                                format!(
                                    "Micrófono #{unnamed_idx} (concede permiso para ver nombre)"
                                )
                            } else {
                                format!("Microphone #{unnamed_idx} (grant permission for name)")
                            };
                            unnamed_idx += 1;
                            l
                        } else {
                            raw_label
                        };
                        devices.push(WebAudioDevice { id, label });
                    }
                }
            }
            Ok(devices)
        }
        .await;

        *out.borrow_mut() = Some(result);
    });
}

/// Starts browser microphone capture with raw audio constraints (echo/noise/AGC disabled).
pub fn start_web_capture(
    device_id: Option<String>,
    device_label: String,
    sample_queue: Rc<RefCell<VecDeque<Vec<f32>>>>,
    result_slot: WebCaptureSlot,
) {
    wasm_bindgen_futures::spawn_local(async move {
        let result = async {
            let window = web_sys::window().ok_or("No hay objeto window disponible.")?;
            let media_devices = window
                .navigator()
                .media_devices()
                .map_err(|_| "Este navegador no permite acceso al micrófono (requiere HTTPS o localhost).")?;

            let audio_opts = Object::new();
            let _ = Reflect::set(&audio_opts, &"echoCancellation".into(), &JsValue::FALSE);
            let _ = Reflect::set(&audio_opts, &"noiseSuppression".into(), &JsValue::FALSE);
            let _ = Reflect::set(&audio_opts, &"autoGainControl".into(), &JsValue::FALSE);

            if let Some(id) = device_id.filter(|s| !s.is_empty()) {
                let exact = Object::new();
                let _ = Reflect::set(&exact, &"exact".into(), &JsValue::from_str(&id));
                let _ = Reflect::set(&audio_opts, &"deviceId".into(), &exact);
            }

            let constraints = MediaStreamConstraints::new();
            constraints.set_audio(&audio_opts);
            constraints.set_video(&JsValue::FALSE);

            let stream_promise = media_devices
                .get_user_media_with_constraints(&constraints)
                .map_err(js_err_to_string)?;
            let stream_val = JsFuture::from(stream_promise)
                .await
                .map_err(js_err_to_string)?;
            let stream: MediaStream = stream_val
                .dyn_into()
                .map_err(|_| "No se pudo obtener MediaStream.")?;

            let audio_ctx = AudioContext::new().map_err(js_err_to_string)?;
            let _ = audio_ctx.resume();
            let sample_rate = audio_ctx.sample_rate() as u32;
            let source = audio_ctx
                .create_media_stream_source(&stream)
                .map_err(js_err_to_string)?;

            #[allow(deprecated)]
            let processor = audio_ctx
                .create_script_processor_with_buffer_size_and_number_of_input_channels_and_number_of_output_channels(
                    2048, 1, 1,
                )
                .map_err(js_err_to_string)?;

            let queue_clone = Rc::clone(&sample_queue);
            let closure = Closure::<dyn FnMut(AudioProcessingEvent)>::new(
                move |event: AudioProcessingEvent| {
                    if let Ok(input_buf) = event.input_buffer() {
                        let len = input_buf.length() as usize;
                        if len == 0 {
                            return;
                        }
                        let mut samples = vec![0.0_f32; len];
                        if input_buf.copy_from_channel(&mut samples, 0).is_ok() {
                            let mut q = queue_clone.borrow_mut();
                            if q.len() >= MAX_QUEUED_CHUNKS {
                                q.pop_front();
                            }
                            q.push_back(samples);
                        }
                    }
                },
            );

            processor.set_onaudioprocess(Some(closure.as_ref().unchecked_ref()));
            source
                .connect_with_audio_node(&processor)
                .map_err(js_err_to_string)?;
            processor
                .connect_with_audio_node(&audio_ctx.destination())
                .map_err(js_err_to_string)?;

            Ok(WebCaptureHandle {
                stream,
                audio_ctx,
                _source: source,
                processor,
                _closure: closure,
                sample_rate,
                device_label,
            })
        }
        .await;

        *result_slot.borrow_mut() = Some(result);
    });
}

/// Triggers a local client-side Blob download and immediately revokes the object URL.
pub fn trigger_file_download(filename: &str, mime: &str, bytes: &[u8]) -> Result<(), String> {
    let window = web_sys::window().ok_or("No hay objeto window disponible.")?;
    let document = window.document().ok_or("No hay documento HTML.")?;

    let array = Uint8Array::from(bytes);
    let parts = Array::new();
    parts.push(&array);

    let bag = BlobPropertyBag::new();
    bag.set_type(mime);
    let blob =
        Blob::new_with_u8_array_sequence_and_options(&parts, &bag).map_err(js_err_to_string)?;
    let url = Url::create_object_url_with_blob(&blob).map_err(js_err_to_string)?;

    let elem = document.create_element("a").map_err(js_err_to_string)?;
    let anchor: HtmlAnchorElement = elem.dyn_into().map_err(|_| "Error creando enlace <a>")?;
    anchor.set_href(&url);
    anchor.set_download(filename);
    anchor.click();

    let _ = Url::revoke_object_url(&url);
    Ok(())
}

/// Opens a browser file picker and reads the selected audio file into memory (capped at `MAX_AUDIO_BYTES`).
pub fn trigger_file_open(slot: WebFileSlot) {
    let Some(window) = web_sys::window() else {
        *slot.borrow_mut() = Some(Err("No hay objeto window disponible.".to_string()));
        return;
    };
    let Some(document) = window.document() else {
        *slot.borrow_mut() = Some(Err("No hay documento HTML.".to_string()));
        return;
    };

    let Ok(elem) = document.create_element("input") else {
        *slot.borrow_mut() = Some(Err("No se pudo crear <input type='file'>.".to_string()));
        return;
    };
    let Ok(input) = elem.dyn_into::<HtmlInputElement>() else {
        *slot.borrow_mut() = Some(Err("Error al convertir elemento input.".to_string()));
        return;
    };
    input.set_type("file");
    input.set_accept(".mp3,.wav,.ogg,.flac,.m4a,.aac,audio/*");

    let input_for_cb = input.clone();
    let onchange = Closure::once(move || {
        let Some(files) = input_for_cb.files() else {
            return;
        };
        let Some(file) = files.get(0) else {
            return;
        };
        let name = file.name();
        if file.size() > MAX_AUDIO_BYTES as f64 {
            *slot.borrow_mut() = Some(Err(format!(
                "El archivo excede el límite máximo de {} MB.",
                MAX_AUDIO_BYTES / (1024 * 1024)
            )));
            return;
        }
        let promise: Promise = file.array_buffer();
        wasm_bindgen_futures::spawn_local(async move {
            let res = match JsFuture::from(promise).await {
                Ok(buf_val) => match buf_val.dyn_into::<ArrayBuffer>() {
                    Ok(ab) => Ok((name, Uint8Array::new(&ab).to_vec())),
                    Err(_) => Err("No se pudo convertir el archivo a ArrayBuffer.".to_string()),
                },
                Err(err) => Err(js_err_to_string(err)),
            };
            *slot.borrow_mut() = Some(res);
        });
    });

    input.set_onchange(Some(onchange.as_ref().unchecked_ref()));
    onchange.forget();
    input.click();
}
