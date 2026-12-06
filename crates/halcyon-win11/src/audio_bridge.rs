//! Live Windows CoreAudio (`IAudioEndpointVolume`) + WASAPI Loopback (`IAudioCaptureClient`)
//! spectrum bridge and low-latency async WAV UI sound playback.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use halcyon_audio::{AudioSystemSnapshot, SpectrumAnalyzer, SpectrumFrame};
use tracing::{debug, warn};

#[derive(Debug)]
enum AudioCommand {
    SetMasterVolume(f32),
    StepMasterVolume(f32),
    ToggleMasterMute,
    ToggleMicMute,
    PlayWav(Vec<u8>),
    ReconfigureSpectrum {
        bars: usize,
        sensitivity: f32,
        gravity: f32,
    },
}

/// Thread-safe handle to the background Windows CoreAudio & WASAPI Loopback worker.
pub struct WasapiAudioBridge {
    snapshot: Arc<RwLock<AudioSystemSnapshot>>,
    spectrum: Arc<RwLock<SpectrumFrame>>,
    commands: Arc<Mutex<VecDeque<AudioCommand>>>,
    visualizer_active: Arc<AtomicBool>,
    running: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl WasapiAudioBridge {
    /// Spawns the background CoreAudio/WASAPI loopback thread.
    ///
    /// Loopback capture stays completely dormant (0% CPU) until `set_visualizer_active(true)` is called.
    #[must_use]
    pub fn spawn(bar_count: usize, sensitivity: f32, gravity: f32) -> Self {
        let snapshot = Arc::new(RwLock::new(AudioSystemSnapshot::default()));
        let spectrum = Arc::new(RwLock::new(SpectrumFrame::silent(bar_count)));
        let commands = Arc::new(Mutex::new(VecDeque::new()));
        let visualizer_active = Arc::new(AtomicBool::new(false));
        let running = Arc::new(AtomicBool::new(true));

        let snap_bg = Arc::clone(&snapshot);
        let spec_bg = Arc::clone(&spectrum);
        let cmd_bg = Arc::clone(&commands);
        let vis_bg = Arc::clone(&visualizer_active);
        let run_bg = Arc::clone(&running);

        let handle = Some(thread::spawn(move || {
            run_audio_worker(
                bar_count,
                sensitivity,
                gravity,
                snap_bg,
                spec_bg,
                cmd_bg,
                vis_bg,
                run_bg,
            );
        }));

        Self {
            snapshot,
            spectrum,
            commands,
            visualizer_active,
            running,
            handle,
        }
    }

    /// Enables or disables live WASAPI loopback capture (kept `false` during GamingMode / Idle).
    pub fn set_visualizer_active(&self, active: bool) {
        self.visualizer_active.store(active, Ordering::Relaxed);
    }

    /// Returns the latest CoreAudio master & microphone snapshot.
    #[must_use]
    pub fn snapshot(&self) -> AudioSystemSnapshot {
        self.snapshot.read().map(|s| *s).unwrap_or_default()
    }

    /// Returns the latest `rustfft` Cava spectrum frame.
    #[must_use]
    pub fn spectrum(&self) -> SpectrumFrame {
        self.spectrum
            .read()
            .map(|s| s.clone())
            .unwrap_or_else(|_| SpectrumFrame::silent(48))
    }

    /// Sets master render volume in `[0.0, 1.0]`.
    pub fn set_master_volume(&self, scalar: f32) {
        self.push_cmd(AudioCommand::SetMasterVolume(scalar.clamp(0.0, 1.0)));
    }

    /// Adjusts master render volume by `delta` (e.g., `+0.04` or `-0.04`).
    pub fn step_master_volume(&self, delta: f32) {
        self.push_cmd(AudioCommand::StepMasterVolume(delta));
    }

    /// Toggles master render mute state.
    pub fn toggle_master_mute(&self) {
        self.push_cmd(AudioCommand::ToggleMasterMute);
    }

    /// Toggles default microphone capture mute state.
    pub fn toggle_mic_mute(&self) {
        self.push_cmd(AudioCommand::ToggleMicMute);
    }

    /// Updates spectrum analyzer configuration live.
    pub fn reconfigure_spectrum(&self, bars: usize, sensitivity: f32, gravity: f32) {
        self.push_cmd(AudioCommand::ReconfigureSpectrum {
            bars,
            sensitivity,
            gravity,
        });
    }

    /// Plays a pre-scaled RIFF WAV clip asynchronously using Win32 `PlaySoundW(SND_MEMORY)`.
    pub fn play_wav_async(&self, wav_bytes: Vec<u8>) {
        if !wav_bytes.is_empty() {
            self.push_cmd(AudioCommand::PlayWav(wav_bytes));
        }
    }

    fn push_cmd(&self, cmd: AudioCommand) {
        if let Ok(mut q) = self.commands.lock() {
            q.push_back(cmd);
        }
    }
}

impl Drop for WasapiAudioBridge {
    fn drop(&mut self) {
        self.running.store(false, Ordering::SeqCst);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn run_audio_worker(
    bar_count: usize,
    sensitivity: f32,
    gravity: f32,
    snapshot: Arc<RwLock<AudioSystemSnapshot>>,
    spectrum: Arc<RwLock<SpectrumFrame>>,
    commands: Arc<Mutex<VecDeque<AudioCommand>>>,
    visualizer_active: Arc<AtomicBool>,
    running: Arc<AtomicBool>,
) {
    #[cfg(windows)]
    {
        run_windows_wasapi_worker(
            bar_count,
            sensitivity,
            gravity,
            snapshot,
            spectrum,
            commands,
            visualizer_active,
            running,
        );
    }

    #[cfg(not(windows))]
    {
        let mut analyzer = SpectrumAnalyzer::new(2048, 48_000.0, bar_count, sensitivity, gravity);
        while running.load(Ordering::SeqCst) {
            if let Ok(mut q) = commands.lock() {
                while let Some(cmd) = q.pop_front() {
                    if let Ok(mut snap) = snapshot.write() {
                        match cmd {
                            AudioCommand::SetMasterVolume(v) => snap.master_volume = v,
                            AudioCommand::StepMasterVolume(d) => {
                                snap.master_volume = (snap.master_volume + d).clamp(0.0, 1.0);
                            }
                            AudioCommand::ToggleMasterMute => {
                                snap.master_muted = !snap.master_muted
                            }
                            AudioCommand::ToggleMicMute => snap.mic_muted = !snap.mic_muted,
                            AudioCommand::ReconfigureSpectrum {
                                bars,
                                sensitivity,
                                gravity,
                            } => analyzer.reconfigure(bars, sensitivity, gravity),
                            AudioCommand::PlayWav(_) => {}
                        }
                    }
                }
            }
            if visualizer_active.load(Ordering::Relaxed) {
                let frame = analyzer.decay_step();
                if let Ok(mut s) = spectrum.write() {
                    *s = frame;
                }
            }
            thread::sleep(Duration::from_millis(50));
        }
    }
}

#[cfg(windows)]
#[allow(clippy::too_many_arguments)]
fn run_windows_wasapi_worker(
    bar_count: usize,
    sensitivity: f32,
    gravity: f32,
    snapshot: Arc<RwLock<AudioSystemSnapshot>>,
    spectrum: Arc<RwLock<SpectrumFrame>>,
    commands: Arc<Mutex<VecDeque<AudioCommand>>>,
    visualizer_active: Arc<AtomicBool>,
    running: Arc<AtomicBool>,
) {
    use std::ptr::{null, null_mut};
    use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
    use windows::Win32::Media::Audio::{
        eCapture, eConsole, eRender, IAudioCaptureClient, IAudioClient, IMMDeviceEnumerator,
        MMDeviceEnumerator, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK, WAVEFORMATEX,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
        COINIT_MULTITHREADED,
    };
    use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};

    struct LoopbackStream {
        client: IAudioClient,
        capture: IAudioCaptureClient,
        channels: usize,
        bits_per_sample: u16,
        is_float: bool,
        sample_rate: f32,
    }

    impl LoopbackStream {
        fn open(enumerator: &IMMDeviceEnumerator) -> Option<Self> {
            // SAFETY: Standard WASAPI shared-mode render loopback initialization on COM MTA thread.
            unsafe {
                let device = enumerator.GetDefaultAudioEndpoint(eRender, eConsole).ok()?;
                let client: IAudioClient = device.Activate(CLSCTX_ALL, None).ok()?;
                let fmt_ptr: *mut WAVEFORMATEX = client.GetMixFormat().ok()?;
                if fmt_ptr.is_null() {
                    return None;
                }
                let fmt = *fmt_ptr;
                let channels = usize::from(fmt.nChannels).max(1);
                let bits_per_sample = fmt.wBitsPerSample;
                let sample_rate = (fmt.nSamplesPerSec as f32).max(8000.0);
                let is_float =
                    fmt.wFormatTag == 3 || (fmt.wFormatTag == 0xFFFE && bits_per_sample == 32);

                let init_res = client.Initialize(
                    AUDCLNT_SHAREMODE_SHARED,
                    AUDCLNT_STREAMFLAGS_LOOPBACK,
                    200_000, // 20ms buffer
                    0,
                    fmt_ptr,
                    None,
                );
                CoTaskMemFree(Some(fmt_ptr.cast()));
                init_res.ok()?;

                let capture: IAudioCaptureClient = client.GetService().ok()?;
                client.Start().ok()?;
                debug!(
                    sample_rate,
                    channels, bits_per_sample, is_float, "started WASAPI loopback stream"
                );
                Some(Self {
                    client,
                    capture,
                    channels,
                    bits_per_sample,
                    is_float,
                    sample_rate,
                })
            }
        }

        fn drain_mono_pcm(&self, out: &mut Vec<f32>) {
            // SAFETY: Reads available loopback packets via `GetBuffer` and always matches with `ReleaseBuffer`.
            unsafe {
                loop {
                    let Ok(packet_len) = self.capture.GetNextPacketSize() else {
                        break;
                    };
                    if packet_len == 0 {
                        break;
                    }
                    let mut data_ptr: *mut u8 = null_mut();
                    let mut num_frames: u32 = 0;
                    let mut flags: u32 = 0;
                    if self
                        .capture
                        .GetBuffer(&mut data_ptr, &mut num_frames, &mut flags, None, None)
                        .is_err()
                    {
                        break;
                    }
                    let frames = num_frames as usize;
                    let silent_flag = (flags & 0x2) != 0; // AUDCLNT_BUFFERFLAGS_SILENT
                    if silent_flag || data_ptr.is_null() {
                        out.resize(out.len() + frames, 0.0_f32);
                    } else if self.is_float && self.bits_per_sample == 32 {
                        let total_samples = frames * self.channels;
                        let slice =
                            std::slice::from_raw_parts(data_ptr.cast::<f32>(), total_samples);
                        for chunk in slice.chunks_exact(self.channels) {
                            let avg = chunk.iter().copied().sum::<f32>() / self.channels as f32;
                            out.push(avg.clamp(-1.0, 1.0));
                        }
                    } else if self.bits_per_sample == 16 {
                        let total_samples = frames * self.channels;
                        let slice =
                            std::slice::from_raw_parts(data_ptr.cast::<i16>(), total_samples);
                        for chunk in slice.chunks_exact(self.channels) {
                            let sum: f32 = chunk.iter().map(|&s| f32::from(s) / 32768.0).sum();
                            out.push((sum / self.channels as f32).clamp(-1.0, 1.0));
                        }
                    }
                    let _ = self.capture.ReleaseBuffer(num_frames);
                }
            }
        }
    }

    impl Drop for LoopbackStream {
        fn drop(&mut self) {
            // SAFETY: Stops active WASAPI loopback client cleanly before COM interface drop.
            unsafe {
                let _ = self.client.Stop();
            }
        }
    }

    // SAFETY: Initializes MTA COM on this dedicated audio worker thread and balances with `CoUninitialize`.
    let com_hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let should_uninit = com_hr.is_ok();

    // SAFETY: Instantiates standard CoreAudio `MMDeviceEnumerator` COM class.
    let enumerator: Option<IMMDeviceEnumerator> =
        unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok() };

    let render_vol: Option<IAudioEndpointVolume> = enumerator.as_ref().and_then(|en| {
        // SAFETY: Queries default render endpoint volume interface.
        unsafe {
            en.GetDefaultAudioEndpoint(eRender, eConsole)
                .ok()
                .and_then(|d| d.Activate(CLSCTX_ALL, None).ok())
        }
    });

    let capture_vol: Option<IAudioEndpointVolume> = enumerator.as_ref().and_then(|en| {
        // SAFETY: Queries default capture microphone volume interface.
        unsafe {
            en.GetDefaultAudioEndpoint(eCapture, eConsole)
                .ok()
                .and_then(|d| d.Activate(CLSCTX_ALL, None).ok())
        }
    });

    let mut analyzer = SpectrumAnalyzer::new(2048, 48_000.0, bar_count, sensitivity, gravity);
    let mut loopback: Option<LoopbackStream> = None;
    let mut pcm_ring: Vec<f32> = Vec::with_capacity(4096);
    let mut active_wav_pin: Option<Vec<u8>> = None;
    let mut poll_ticks: u32 = 0;

    while running.load(Ordering::SeqCst) {
        // 1. Drain pending volume / SFX / spectrum reconfigure commands.
        let pending: Vec<AudioCommand> = commands
            .lock()
            .map(|mut q| q.drain(..).collect())
            .unwrap_or_default();

        for cmd in pending {
            match cmd {
                AudioCommand::SetMasterVolume(v) => {
                    if let Some(rv) = &render_vol {
                        // SAFETY: Sets master render volume scalar via valid COM `IAudioEndpointVolume`.
                        unsafe {
                            let _ = rv.SetMasterVolumeLevelScalar(v.clamp(0.0, 1.0), null());
                        }
                    }
                }
                AudioCommand::StepMasterVolume(delta) => {
                    if let Some(rv) = &render_vol {
                        // SAFETY: Reads and updates master render volume scalar via COM `IAudioEndpointVolume`.
                        unsafe {
                            if let Ok(cur) = rv.GetMasterVolumeLevelScalar() {
                                let next = (cur + delta).clamp(0.0, 1.0);
                                let _ = rv.SetMasterVolumeLevelScalar(next, null());
                            }
                        }
                    }
                }
                AudioCommand::ToggleMasterMute => {
                    if let Some(rv) = &render_vol {
                        // SAFETY: Toggles master render mute state via COM `IAudioEndpointVolume`.
                        unsafe {
                            if let Ok(muted) = rv.GetMute() {
                                let _ = rv.SetMute(!muted.as_bool(), null());
                            }
                        }
                    }
                }
                AudioCommand::ToggleMicMute => {
                    if let Some(cv) = &capture_vol {
                        // SAFETY: Toggles capture microphone mute state via COM `IAudioEndpointVolume`.
                        unsafe {
                            if let Ok(muted) = cv.GetMute() {
                                let _ = cv.SetMute(!muted.as_bool(), null());
                            }
                        }
                    }
                }
                AudioCommand::ReconfigureSpectrum {
                    bars,
                    sensitivity: s,
                    gravity: g,
                } => {
                    analyzer.reconfigure(bars, s, g);
                }
                AudioCommand::PlayWav(bytes) => {
                    let pinned = active_wav_pin.insert(bytes);
                    // SAFETY: `active_wav_pin` remains alive & unmoved on this thread until the next clip or exit.
                    unsafe {
                        PlaySoundW(
                            pinned.as_ptr().cast::<u16>(),
                            null_mut(),
                            SND_MEMORY | SND_ASYNC | SND_NODEFAULT,
                        );
                    }
                }
            }
        }

        // 2. Periodically refresh master & microphone volume state.
        if poll_ticks % 4 == 0 {
            let mut snap = snapshot.read().map(|s| *s).unwrap_or_default();
            if let Some(rv) = &render_vol {
                // SAFETY: Queries current master volume and mute status.
                unsafe {
                    if let Ok(v) = rv.GetMasterVolumeLevelScalar() {
                        snap.master_volume = v;
                    }
                    if let Ok(m) = rv.GetMute() {
                        snap.master_muted = m.as_bool();
                    }
                }
            }
            if let Some(cv) = &capture_vol {
                // SAFETY: Queries current microphone volume and mute status.
                unsafe {
                    if let Ok(v) = cv.GetMasterVolumeLevelScalar() {
                        snap.mic_volume = v;
                    }
                    if let Ok(m) = cv.GetMute() {
                        snap.mic_muted = m.as_bool();
                    }
                }
            }
            if let Ok(mut guard) = snapshot.write() {
                *guard = snap;
            }
        }
        poll_ticks = poll_ticks.wrapping_add(1);

        // 3. Manage WASAPI Loopback capture strictly when requested by UI & RenderBudget.
        let want_vis = visualizer_active.load(Ordering::Relaxed);
        if want_vis {
            if loopback.is_none() {
                if let Some(en) = &enumerator {
                    loopback = LoopbackStream::open(en);
                    if let Some(lb) = &loopback {
                        analyzer = SpectrumAnalyzer::new(
                            2048,
                            lb.sample_rate,
                            analyzer.bar_count(),
                            sensitivity,
                            gravity,
                        );
                    }
                }
            }
            if let Some(lb) = &loopback {
                lb.drain_mono_pcm(&mut pcm_ring);
                let frame = if pcm_ring.len() >= 1024 {
                    let start = pcm_ring.len().saturating_sub(2048);
                    let f = analyzer.process_pcm(&pcm_ring[start..]);
                    if pcm_ring.len() > 4096 {
                        pcm_ring.drain(..pcm_ring.len() - 2048);
                    }
                    f
                } else {
                    analyzer.decay_step()
                };
                if let Ok(mut s) = spectrum.write() {
                    *s = frame;
                }
            } else {
                let frame = analyzer.decay_step();
                if let Ok(mut s) = spectrum.write() {
                    *s = frame;
                }
            }
            thread::sleep(Duration::from_millis(16));
        } else {
            if loopback.is_some() {
                loopback = None;
                pcm_ring.clear();
                let frame = SpectrumFrame::silent(analyzer.bar_count());
                if let Ok(mut s) = spectrum.write() {
                    *s = frame;
                }
            }
            thread::sleep(Duration::from_millis(60));
        }
    }

    drop(loopback);
    drop(render_vol);
    drop(capture_vol);
    drop(enumerator);
    if should_uninit {
        // SAFETY: Balances `CoInitializeEx` on this worker thread after releasing all COM objects.
        unsafe {
            CoUninitialize();
        }
    } else {
        warn!("COM was previously initialized on audio thread; skipped CoUninitialize");
    }
}
