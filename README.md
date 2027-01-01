# morse-decoder

Aplicación de escritorio (interfaz gráfica en tema oscuro) y CLI en Rust para decodificar y generar código Morse a partir de archivos de audio o entrada de micrófono en tiempo real.

## Características

- **Interfaz gráfica en tema oscuro (`eframe` / `egui`) — escritorio y web (WebAssembly)**:
  - **En Vivo (30s):** selector de dispositivo de entrada de audio (`cpal` en escritorio / Web Audio API en navegador), controles de frecuencia/velocidad/sensibilidad, medidores en vivo y **gráfica sincronizada de los últimos 30 segundos** (onda + envolvente Goertzel, pulso binario ON/OFF, y puntos/rayas/letras alineados).
  - **Texto a Morse (MP3):** convierte texto a código Morse con vista previa en vivo y guarda/descarga en **MP3** (en Rust puro y seguro vía `sori-mp3-enc`, sin C ni `unsafe`, compatible con WASM) o **WAV**.
  - **Archivo de Audio:** abre archivos MP3, WAV, OGG, FLAC o M4A/AAC, muestra la señal y el resultado en 2 líneas (`Morse:` / `Texto:`).
- **Soporte de múltiples formatos de archivo** (vía `symphonia`, sin FFmpeg): **MP3, WAV, OGG, FLAC y M4A/AAC**.
- **Detección automática de frecuencia** (algoritmo de Goertzel con ventana de Hann, rango 300–1200 Hz).
- **Compensación de sesgo acústico y velocidad adaptativa (WPM)** mediante clustering 1D (2-means) sobre pulsos y silencios.
- Soporte para `A–Z`, `0–9`, `Ñ` (`--.--`) y puntuación común.

## Compilación

Requiere Rust (`rustup` / `cargo`):

```powershell
cargo build --release
```

El ejecutable queda en `target\release\morse-decoder.exe`.

## Uso

### 0. Interfaz gráfica (tema oscuro)

Ejecuta sin argumentos o con `gui`:

```powershell
.\target\release\morse-decoder.exe
# o bien:
.\target\release\morse-decoder.exe gui
```

### 1. Decodificar un archivo de audio (MP3, WAV, OGG, FLAC, M4A)

```powershell
.\target\release\morse-decoder.exe file ruta\al\audio.mp3
```

Con salida de símbolos Morse e información de diagnóstico:

```powershell
.\target\release\morse-decoder.exe file ruta\al\audio.wav --show-morse --verbose
```

También puedes fijar manualmente la frecuencia, velocidad o umbral:

```powershell
.\target\release\morse-decoder.exe file ruta\al\audio.mp3 --freq 700 --wpm 20 --threshold 0.15
```

### 2. Listar dispositivos de entrada de audio

```powershell
.\target\release\morse-decoder.exe devices
```

### 3. Decodificar audio en vivo (micrófono)

Con `--show-morse`, la salida se muestra en **2 líneas** actualizadas en tiempo real:

```text
Morse: ... --- ... / .... --- .-.. .-
Texto: SOS HOLA
```

```powershell
.\target\release\morse-decoder.exe live --show-morse --verbose
```

Puedes añadir `--meter` para ver un medidor en vivo de frecuencia, nivel de señal, ruido y velocidad (WPM) al calibrar tu micrófono:

```powershell
.\target\release\morse-decoder.exe live --show-morse --meter
```

Para elegir un dispositivo específico o fijar frecuencia/velocidad:

```powershell
.\target\release\morse-decoder.exe live --device "Microphone" --freq 700 --wpm 18 --fixed-wpm
```

> **Consejo para Windows:** si las rayas largas (`---`) se cortan, desactiva las *Mejoras de audio* (supresión de ruido / cancelación de eco / ganancia automática) en *Configuración → Sistema → Sonido → Entrada → propiedades del micrófono*.

Pulsa `Ctrl+C` para detener la captura.

### 4. Generar un archivo de audio (MP3 o WAV)

La extensión del archivo determina el formato (`.mp3` o `.wav`):

```powershell
.\target\release\morse-decoder.exe generate "HOLA MUNDO SOS" -o prueba.mp3 --wpm 20 --freq 650
.\target\release\morse-decoder.exe generate "HOLA MUNDO SOS" -o prueba.wav --wpm 20 --freq 650 --noise 0.05
```

## Versión Web (WebAssembly)

La misma interfaz en tema oscuro compila a **WebAssembly (WASM)** sin dependencias externas de JS/CDN:

```powershell
# Instalar target y Trunk (una sola vez)
rustup target add wasm32-unknown-unknown
cargo install --locked trunk

# Servidor local en http://127.0.0.1:8080
trunk serve

# Compilar bundle estático de producción en dist/
trunk build --release
```

> **Nota:** Para usar el micrófono en producción fuera de `localhost`/`127.0.0.1`, el navegador exige **HTTPS**.

## Pruebas

```powershell
cargo test
```
