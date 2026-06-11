use chrono::Local;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use crossbeam_channel::Sender;
use shine_rs::mp3_encoder::{Mp3Encoder, Mp3EncoderConfig, StereoMode};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, SystemTime};

#[derive(Default)]
pub struct RecorderState {
    pub devices: Vec<String>,
    pub selected_device: usize,
    pub is_recording: bool,
    pub status: String,
    pub recordings: Vec<PathBuf>,
    pub output_dir: PathBuf,
    pub level: f32,
    pub sample_rate: u32,
    pub channels: u16,
    pub bitrate: u32,
    pub target_bitrate: u32,
    pub recording_start: Option<SystemTime>,
}

impl RecorderState {
    fn new() -> Self {
        let dir = dirs_documents().unwrap_or_else(|| PathBuf::from("."));
        Self {
            output_dir: dir.join("RadioGrabador"),
            target_bitrate: 192,
            ..Default::default()
        }
    }
}

fn dirs_documents() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        std::env::var("HOME")
            .ok()
            .map(|h| PathBuf::from(h).join("Documents"))
    }
    #[cfg(target_os = "linux")]
    {
        std::env::var("XDG_DOCUMENTS_DIR")
            .ok()
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var("HOME")
                    .ok()
                    .map(|h| PathBuf::from(h).join("Documents"))
            })
    }
    #[cfg(target_os = "windows")]
    {
        std::env::var("USERPROFILE")
            .ok()
            .map(|h| PathBuf::from(h).join("Documents"))
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    {
        std::env::var("HOME").ok().map(PathBuf::from)
    }
}

pub enum AudioMsg {
    Error(String),
    Warning(String),
    Done(PathBuf),
    Level(f32),
}

pub struct AudioRecorder {
    state: Arc<Mutex<RecorderState>>,
    msg_tx: Sender<AudioMsg>,
    msg_rx: crossbeam_channel::Receiver<AudioMsg>,
    /// Shared with the active recording worker to stop the audio callback immediately.
    current_stop: Arc<Mutex<Option<Arc<AtomicBool>>>>,
}

impl AudioRecorder {
    pub fn new() -> Self {
        let (msg_tx, msg_rx) = crossbeam_channel::unbounded();
        Self {
            state: Arc::new(Mutex::new(RecorderState::new())),
            msg_tx,
            msg_rx,
            current_stop: Arc::new(Mutex::new(None)),
        }
    }

    pub fn state(&self) -> &Arc<Mutex<RecorderState>> {
        &self.state
    }

    pub fn msg_rx(&self) -> &crossbeam_channel::Receiver<AudioMsg> {
        &self.msg_rx
    }

    pub fn refresh_devices(&self) {
        let mut st = self.state.lock().unwrap();
        let host = cpal::default_host();
        let devices: Vec<_> = host.input_devices().ok().into_iter().flatten().collect();
        st.devices = devices
            .iter()
            .map(|d| d.name().unwrap_or_else(|_| "Unknown".into()))
            .collect();
        if st.devices.is_empty() {
            st.devices.push("(no input devices)".into());
        }
        if st.selected_device >= st.devices.len() {
            st.selected_device = 0;
        }
    }

    pub fn start_recording(&self) {
        if self.state.lock().unwrap().is_recording {
            return;
        }

        // Fresh stop flag for this recording session.
        let stop_flag = Arc::new(AtomicBool::new(false));
        *self.current_stop.lock().unwrap() = Some(stop_flag.clone());

        let (device_idx, output_dir, target_bitrate) = {
            let st = self.state.lock().unwrap();
            (st.selected_device, st.output_dir.clone(), st.target_bitrate)
        };
        let msg_tx = self.msg_tx.clone();
        let state = self.state.clone();

        thread::Builder::new()
            .name("recorder".into())
            .spawn(move || {
                record_worker(device_idx, output_dir, target_bitrate, msg_tx, state, stop_flag);
            })
            .ok();
    }

    pub fn stop_recording(&self) {
        // Stop the audio callback immediately so no new samples are buffered.
        if let Some(flag) = self.current_stop.lock().unwrap().as_ref() {
            flag.store(true, Ordering::Relaxed);
        }
        let mut st = self.state.lock().unwrap();
        st.is_recording = false;
        st.status = "Guardando...".into();
        st.level = 0.0;
        st.recording_start = None;
    }

    pub fn set_bitrate(&self, bitrate: u32) {
        self.state.lock().unwrap().target_bitrate = bitrate;
    }

    pub fn scan_recordings(&self) {
        let mut st = self.state.lock().unwrap();
        st.recordings.clear();
        let dir = &st.output_dir;
        if dir.exists() {
            let mut entries: Vec<PathBuf> = fs::read_dir(dir)
                .ok()
                .into_iter()
                .flatten()
                .filter_map(|e| e.ok())
                .filter(|e| e.path().extension().is_some_and(|ext| ext == "mp3"))
                .map(|e| e.path())
                .collect();
            entries.sort_by_key(|p| fs::metadata(p).ok().and_then(|m| m.modified().ok()));
            entries.reverse();
            st.recordings = entries;
        }
    }

    pub fn set_output_dir(&self, dir: PathBuf) {
        let mut st = self.state.lock().unwrap();
        st.output_dir = dir;
        drop(st);
        self.scan_recordings();
    }
}

// ── Recording worker ──

fn record_worker(
    device_idx: usize,
    output_dir: PathBuf,
    target_bitrate: u32,
    msg_tx: Sender<AudioMsg>,
    state: Arc<Mutex<RecorderState>>,
    stop_flag: Arc<AtomicBool>,
) {
    let host = cpal::default_host();

    let device = match host.input_devices() {
        Ok(mut devices) => match devices.nth(device_idx) {
            Some(d) => d,
            None => {
                let _ = msg_tx.send(AudioMsg::Error("Selected device not found".into()));
                reset_status(&state);
                return;
            }
        },
        Err(e) => {
            let _ = msg_tx.send(AudioMsg::Error(format!("No input devices: {e}")));
            reset_status(&state);
            return;
        }
    };

    let config = match device.default_input_config() {
        Ok(c) => c,
        Err(e) => {
            let _ = msg_tx.send(AudioMsg::Error(format!("No default config: {e}")));
            reset_status(&state);
            return;
        }
    };

    let channels = config.channels() as usize;
    let sample_rate = config.sample_rate().0;

    let samples: Arc<Mutex<Vec<f32>>> = Arc::new(Mutex::new(Vec::new()));

    let stereo_mode = if channels > 1 {
        StereoMode::Stereo
    } else {
        StereoMode::Mono
    };
    let enc_config = Mp3EncoderConfig::new()
        .sample_rate(sample_rate)
        .bitrate(target_bitrate)
        .channels(channels as u8)
        .stereo_mode(stereo_mode);

    let mut encoder = match Mp3Encoder::new(enc_config.clone()) {
        Ok(e) => e,
        Err(e) => {
            let _ = msg_tx.send(AudioMsg::Error(format!("Encoder init: {e}")));
            reset_status(&state);
            return;
        }
    };
    let spf = encoder.samples_per_frame();

    let mut current_mp3: Vec<u8> = Vec::new();
    let split_interval = Duration::from_secs(3600);
    let mut last_split = SystemTime::now();

    {
        let mut s = state.lock().unwrap();
        s.is_recording = true;
        s.status = "Recording...".into();
        s.level = 0.0;
        s.sample_rate = sample_rate;
        s.channels = channels as u16;
        s.bitrate = target_bitrate;
        s.recording_start = Some(SystemTime::now());
    }

    let err_tx = msg_tx.clone();
    let err_fn = move |err| {
        let _ = err_tx.send(AudioMsg::Warning(format!("Stream: {err}")));
    };

    // Clone stop_flag for use in the stream callbacks.
    let sf = stop_flag.clone();
    let stream_result = match config.sample_format() {
        cpal::SampleFormat::F32 => {
            let b = samples.clone();
            device.build_input_stream(
                &config.into(),
                move |data: &[f32], _| {
                    if !sf.load(Ordering::Relaxed) {
                        b.lock().unwrap().extend_from_slice(data);
                    }
                },
                err_fn,
                None,
            )
        }
        cpal::SampleFormat::I16 => {
            let b = samples.clone();
            device.build_input_stream(
                &config.into(),
                move |data: &[i16], _| {
                    if !sf.load(Ordering::Relaxed) {
                        let mut lock = b.lock().unwrap();
                        lock.extend(data.iter().map(|s| *s as f32 / i16::MAX as f32));
                    }
                },
                err_fn,
                None,
            )
        }
        cpal::SampleFormat::U16 => {
            let b = samples.clone();
            device.build_input_stream(
                &config.into(),
                move |data: &[u16], _| {
                    if !sf.load(Ordering::Relaxed) {
                        let mut lock = b.lock().unwrap();
                        lock.extend(data.iter().map(|s| (*s as f32 - 32768.0) / 32768.0));
                    }
                },
                err_fn,
                None,
            )
        }
        fmt => {
            let _ = msg_tx.send(AudioMsg::Error(format!("Unsupported format: {fmt:?}")));
            reset_status(&state);
            return;
        }
    };

    let Ok(stream) = stream_result else {
        let _ = msg_tx.send(AudioMsg::Error("Failed to build stream".into()));
        reset_status(&state);
        return;
    };

    if stream.play().is_err() {
        let _ = msg_tx.send(AudioMsg::Error("Failed to start stream".into()));
        reset_status(&state);
        return;
    }

    // ── Poll loop: encode incrementally, split every 60 min ──
    loop {
        thread::sleep(Duration::from_millis(100));

        if !state.lock().unwrap().is_recording {
            // Ensure the audio callback is stopped before draining.
            stop_flag.store(true, Ordering::Relaxed);
            drop(stream);

            // Encode remaining samples and save.
            encode_pending(&mut encoder, &samples, channels, spf, &mut current_mp3);
            if let Ok(tail) = encoder.finish() {
                current_mp3.extend_from_slice(&tail);
            }
            if !current_mp3.is_empty() {
                let path = save_segment(&current_mp3, &output_dir);
                let _ = msg_tx.send(AudioMsg::Done(path));
            }
            break;
        }

        // Compute level from the buffered samples *before* draining.
        let level = compute_level(&samples);

        // Encode new frames and drain consumed samples to cap RAM usage.
        encode_pending(&mut encoder, &samples, channels, spf, &mut current_mp3);

        // Update level in shared state.
        state.lock().unwrap().level = level;
        let _ = msg_tx.send(AudioMsg::Level(level));

        // Check split: 60 min elapsed.
        if last_split.elapsed().unwrap_or_default() >= split_interval {
            if let Ok(tail) = encoder.finish() {
                current_mp3.extend_from_slice(&tail);
            }
            if !current_mp3.is_empty() {
                save_segment(&current_mp3, &output_dir);
                self_notify(&msg_tx, "Segmento de 60 min guardado");
            }
            current_mp3.clear();

            match Mp3Encoder::new(enc_config.clone()) {
                Ok(e) => encoder = e,
                Err(e) => {
                    let _ = msg_tx.send(AudioMsg::Error(format!("Encoder reset: {e}")));
                    break;
                }
            }
            last_split = SystemTime::now();
            // Clear any leftover partial-frame samples.
            samples.lock().unwrap().clear();
        }
    }
}

/// Encode all complete MP3 frames from `samples`, draining consumed data to keep RAM bounded.
fn encode_pending(
    encoder: &mut Mp3Encoder,
    samples: &Arc<Mutex<Vec<f32>>>,
    channels: usize,
    spf: usize,
    mp3_out: &mut Vec<u8>,
) {
    let frame_samps = spf * channels;
    loop {
        let len = { samples.lock().unwrap().len() };
        if len < frame_samps {
            break;
        }
        // Drain exactly one frame from the front of the buffer.
        let frame_f32: Vec<f32> = {
            let mut buf = samples.lock().unwrap();
            buf.drain(0..frame_samps).collect()
        };
        let pcm: Vec<i16> = frame_f32
            .iter()
            .map(|&s| (s * i16::MAX as f32).clamp(-32768.0, 32767.0) as i16)
            .collect();
        if let Ok(frames) = encoder.encode_interleaved(&pcm) {
            for f in &frames {
                mp3_out.extend_from_slice(f);
            }
        }
    }
}

/// Compute a 0–100 level reading from the most recent samples in the buffer.
fn compute_level(samples: &Arc<Mutex<Vec<f32>>>) -> f32 {
    let buf = samples.lock().unwrap();
    let len = buf.len();
    if len == 0 {
        return 0.0;
    }
    let start = if len > 2048 { len - 2048 } else { 0 };
    let recent = &buf[start..];
    let avg: f32 = recent.iter().map(|s| s.abs()).sum::<f32>() / recent.len() as f32;
    (avg * 500.0).min(100.0)
}

fn save_segment(data: &[u8], output_dir: &PathBuf) -> PathBuf {
    fs::create_dir_all(output_dir).ok();
    let ts = local_ts();
    let path = output_dir.join(format!("Registro_{ts}.mp3"));
    fs::write(&path, data).ok();
    path
}

fn local_ts() -> String {
    let now = Local::now();
    format!("{}", now.format("%Y%m%d_%H%M%S"))
}

fn self_notify(msg_tx: &Sender<AudioMsg>, text: &str) {
    let _ = msg_tx.send(AudioMsg::Warning(text.into()));
}

fn reset_status(state: &Arc<Mutex<RecorderState>>) {
    let mut s = state.lock().unwrap();
    s.is_recording = false;
    s.level = 0.0;
    s.recording_start = None;
    if !s.status.starts_with("Ready") {
        s.status = "Ready".into();
    }
}

#[cfg(test)]
mod tests {
    use shine_rs::mp3_encoder::{Mp3Encoder, Mp3EncoderConfig, StereoMode};
    use std::fs;

    #[test]
    fn test_mp3_encoding() {
        let sample_rate = 44100;
        let channels = 2u8;
        let duration_samples = (sample_rate as f32 * 1.5) as usize;
        let pcm: Vec<i16> = (0..duration_samples)
            .flat_map(|i| {
                let t = i as f32 / sample_rate as f32;
                let s = (t * 440.0 * 2.0 * std::f32::consts::PI).sin() * 0.3;
                let val = (s * 32767.0).clamp(-32768.0, 32767.0) as i16;
                vec![val, val]
            })
            .collect();

        let config = Mp3EncoderConfig::new()
            .sample_rate(sample_rate)
            .bitrate(192)
            .channels(channels)
            .stereo_mode(StereoMode::Stereo);

        let mut encoder = Mp3Encoder::new(config).unwrap();
        let spf = encoder.samples_per_frame();
        let mut mp3 = Vec::new();
        let ch = channels as usize;
        let frame_samps = spf * ch;
        let mut offset = 0;

        while offset + frame_samps <= pcm.len() {
            let frame = &pcm[offset..offset + frame_samps];
            if let Ok(frames) = encoder.encode_interleaved(frame) {
                for f in &frames {
                    mp3.extend_from_slice(f);
                }
            }
            offset += frame_samps;
        }
        if let Ok(tail) = encoder.finish() {
            mp3.extend_from_slice(&tail);
        }

        let path = std::env::temp_dir().join("test_shine.mp3");
        fs::write(&path, &mp3).unwrap();
        let len = fs::metadata(&path).unwrap().len();
        assert!(len > 1000, "MP3 too small: {}", len);
        fs::remove_file(&path).ok();
        println!("MP3 encoding test PASSED ({} bytes)", len);
    }
}
