//! Behavioural tests for canonical hotkeys, the background transcript buffer,
//! the flush state machine and feedback cues.
//!
//! Runs against the REAL staged bundled model (fixture under `.local-runtime`,
//! staged by `scripts/download-official-assets.sh`); a missing fixture fails
//! with its exact path. No process-global state beyond the guarded
//! `ECHOLET_USER_HOME` override for the persistence tests.

use crossbeam_channel::{unbounded, Sender};
use echolet::actions::AppAction;
use echolet::app::App;
use echolet::audio::{AudioChunk, AudioSource, AudioStarter};
use echolet::beep::{cue_tones, Feedback, FeedbackCue};
use echolet::config::{EcholetConfig, HotkeyConfig};
use echolet::hotkey::{HotkeyAction, HotkeyError, HotkeySpec, Hotkeys};
use echolet::models::ModelManager;
use echolet::paths;
use echolet::platform::{PlatformHandle, PlatformRuntime, PlatformView, TextInjector};
use echolet::ui::control_surface::ControlSurfaceState;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

/// Serialises tests that temporarily override `ECHOLET_USER_HOME` against
/// every harness construction (which resolves the bundled model directory
/// through the same environment).
static ENV_LOCK: Mutex<()> = Mutex::new(());

struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> Self {
        static NEXT_ID: AtomicU64 = AtomicU64::new(0);
        let id = NEXT_ID.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!(
            "echolet-041-a1-{}-{}-{}",
            label,
            std::process::id(),
            id
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("creating unique temp dir must succeed");
        TempDir(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Points `ECHOLET_USER_HOME` at a private temp directory for its lifetime.
struct EnvGuard {
    previous: Option<String>,
    dir: TempDir,
    _lock: MutexGuard<'static, ()>,
}

impl EnvGuard {
    fn new(label: &str) -> Self {
        let lock = ENV_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        let previous = std::env::var("ECHOLET_USER_HOME").ok();
        let dir = TempDir::new(label);
        std::env::set_var("ECHOLET_USER_HOME", dir.path());
        Self {
            previous,
            dir,
            _lock: lock,
        }
    }

    fn config_path(&self) -> PathBuf {
        self.dir.path().join("config.json")
    }

    fn read_config(&self) -> Option<String> {
        std::fs::read_to_string(self.config_path()).ok()
    }
}

impl Drop for EnvGuard {
    fn drop(&mut self) {
        match self.previous.take() {
            Some(previous) => std::env::set_var("ECHOLET_USER_HOME", previous),
            None => std::env::remove_var("ECHOLET_USER_HOME"),
        }
    }
}

struct RecordingInjector {
    diffs: Arc<Mutex<Vec<(usize, String)>>>,
    enters: Arc<Mutex<Vec<usize>>>,
}

impl TextInjector for RecordingInjector {
    fn apply_diff(&self, backspaces: usize, new_suffix: &str) {
        self.diffs
            .lock()
            .unwrap()
            .push((backspaces, new_suffix.to_string()));
    }

    fn press_enter(&self) {
        let count = self.diffs.lock().unwrap().len();
        self.enters.lock().unwrap().push(count);
    }
}

struct RecordingFeedback(Arc<Mutex<Vec<FeedbackCue>>>);

impl Feedback for RecordingFeedback {
    fn play(&self, cue: FeedbackCue) {
        self.0.lock().unwrap().push(cue);
    }
}

struct FakeHandle {
    listening: Arc<Mutex<Vec<bool>>>,
    applied_hotkeys: Arc<Mutex<Vec<Hotkeys>>>,
    clipboard_writes: Arc<Mutex<Vec<String>>>,
    clipboard_fail: Arc<Mutex<bool>>,
    apply_fail_spec: Arc<Mutex<Option<String>>>,
}

impl PlatformHandle for FakeHandle {
    fn set_listening(&self, listening: bool) {
        self.listening.lock().unwrap().push(listening);
    }

    fn update_models(&self, _view: &PlatformView) {}

    fn update_history_state(&self, _enabled: bool) {}

    fn shutdown(&self) {}

    fn apply_hotkeys(&self, hotkeys: &Hotkeys) -> Result<(), String> {
        self.applied_hotkeys.lock().unwrap().push(hotkeys.clone());
        if let Some(fail_spec) = self.apply_fail_spec.lock().unwrap().as_deref() {
            if HotkeyAction::ALL
                .iter()
                .any(|action| hotkeys.get(*action).canonical() == fail_spec)
            {
                return Err("simulated hotkey apply failure".to_string());
            }
        }
        Ok(())
    }

    fn write_clipboard(&self, text: &str) -> Result<(), String> {
        if *self.clipboard_fail.lock().unwrap() {
            return Err("simulated clipboard failure".to_string());
        }
        self.clipboard_writes.lock().unwrap().push(text.to_string());
        Ok(())
    }
}

struct Harness {
    app: App,
    action_tx: Sender<AppAction>,
    txs: Arc<Mutex<Vec<Sender<AudioChunk>>>>,
    diffs: Arc<Mutex<Vec<(usize, String)>>>,
    enters: Arc<Mutex<Vec<usize>>>,
    _listening: Arc<Mutex<Vec<bool>>>,
    applied_hotkeys: Arc<Mutex<Vec<Hotkeys>>>,
    clipboard_writes: Arc<Mutex<Vec<String>>>,
    clipboard_fail: Arc<Mutex<bool>>,
    apply_fail_spec: Arc<Mutex<Option<String>>>,
    cues: Arc<Mutex<Vec<FeedbackCue>>>,
    fixture_wav: PathBuf,
    #[allow(dead_code)]
    _user_models_dir: TempDir,
    #[allow(dead_code)]
    _config_dir: TempDir,
}

fn scripted_starter() -> (
    AudioStarter,
    Arc<Mutex<Vec<Sender<AudioChunk>>>>,
) {
    let txs = Arc::new(Mutex::new(Vec::new()));
    let keep = txs.clone();
    (
        Box::new(move |tx| {
            keep.lock().unwrap().push(tx);
            Ok(Box::new(()) as Box<dyn AudioSource>)
        }),
        txs,
    )
}

fn harness_config() -> EcholetConfig {
    let mut config = EcholetConfig::default();
    config.preload_model_on_startup = false;
    config.history_enabled = false;
    config
}

fn make_harness() -> Harness {
    make_harness_with_failure(None)
}

fn make_harness_with_failure(apply_fail: Option<String>) -> Harness {
    let (starter, txs) = scripted_starter();
    let user_models_dir = TempDir::new("user-models");
    let config_dir = TempDir::new("config");
    let config_path = config_dir.path().join("config.json");

    let (bundled, fixture_wav, staged_id) = {
        let _lock = ENV_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        let bundled = paths::bundled_models_dir();
        let model_dir = bundled.join("bilingual-zh-en");
        let manifest_path = model_dir.join("model.json");
        assert!(
            manifest_path.exists(),
            "required staged ASR model fixture missing at {:?} — `.local-runtime` must be staged \
             (scripts/download-official-assets.sh); refusing to fake a skip",
            manifest_path
        );
        let manifest = echolet::models::manifest::ModelManifest::from_file(&manifest_path)
            .unwrap_or_else(|err| {
                panic!(
                    "staged model manifest at {:?} must parse: {}",
                    manifest_path, err
                )
            });
        let staged_id = manifest.id;
        let fixture_wav = model_dir.join("test_wavs/0.wav");
        (bundled, fixture_wav, staged_id)
    };
    assert!(
        fixture_wav.exists(),
        "required speech fixture missing at {:?}",
        fixture_wav
    );

    let model_manager = ModelManager::new_with_paths(
        bundled,
        user_models_dir.path().to_path_buf(),
        config_path,
    )
    .expect("ModelManager over the staged bundled fixture directory");
    assert!(
        model_manager.installed.contains_key(&staged_id),
        "staged model '{}' must be discovered from the bundled models dir",
        staged_id
    );

    let (action_tx, action_rx) = unbounded::<AppAction>();
    let diffs = Arc::new(Mutex::new(Vec::new()));
    let enters = Arc::new(Mutex::new(Vec::new()));
    let listening = Arc::new(Mutex::new(Vec::new()));
    let applied_hotkeys = Arc::new(Mutex::new(Vec::new()));
    let clipboard_writes = Arc::new(Mutex::new(Vec::new()));
    let clipboard_fail = Arc::new(Mutex::new(false));
    let apply_fail_spec = Arc::new(Mutex::new(None));
    let cues = Arc::new(Mutex::new(Vec::new()));
    if let Some(spec) = apply_fail {
        *apply_fail_spec.lock().unwrap() = Some(spec);
    }

    let platform = PlatformRuntime {
        injector: Box::new(RecordingInjector {
            diffs: diffs.clone(),
            enters: enters.clone(),
        }),
        handle: Box::new(FakeHandle {
            listening: listening.clone(),
            applied_hotkeys: applied_hotkeys.clone(),
            clipboard_writes: clipboard_writes.clone(),
            clipboard_fail: clipboard_fail.clone(),
            apply_fail_spec: apply_fail_spec.clone(),
        }),
        _resources: Box::new(()),
    };

    let mut app = App::new_with_manager_and_config(
        platform,
        Some(action_tx.clone()),
        action_rx,
        None,
        starter,
        None,
        Some(harness_config()),
        model_manager,
    )
    .expect("harness app must construct");
    app.set_feedback(Box::new(RecordingFeedback(cues.clone())));

    Harness {
        app,
        action_tx,
        txs,
        diffs,
        enters,
        _listening: listening,
        applied_hotkeys,
        clipboard_writes,
        clipboard_fail,
        apply_fail_spec,
        cues,
        fixture_wav,
        _user_models_dir: user_models_dir,
        _config_dir: config_dir,
    }
}

fn load_chunks(wav_path: &Path) -> (Vec<Vec<f32>>, u32) {
    let bytes = std::fs::read(wav_path)
        .unwrap_or_else(|err| panic!("required speech fixture {:?} missing: {}", wav_path, err));
    assert!(
        bytes.len() > 44,
        "speech fixture {:?} is too small to contain PCM samples",
        wav_path
    );
    let pcm = &bytes[44..];
    let samples: Vec<f32> = pcm
        .chunks_exact(2)
        .map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0)
        .collect();
    let chunk_size = 3200; // 0.2s at 16 kHz
    let chunks: Vec<Vec<f32>> = samples.chunks(chunk_size).map(<[f32]>::to_vec).collect();
    assert!(!chunks.is_empty(), "speech fixture {:?} has no audio", wav_path);
    (chunks, 16000)
}

impl Harness {
    fn tick(&mut self) {
        self.app.tick();
    }

    fn dispatch(&mut self, action: AppAction) {
        self.action_tx
            .send(action)
            .expect("action channel must stay open");
        self.app.tick();
    }

    fn active_sender(&self) -> Sender<AudioChunk> {
        self.txs
            .lock()
            .unwrap()
            .last()
            .cloned()
            .expect("a session must have started to own a sender")
    }

    fn starts(&self) -> usize {
        self.txs.lock().unwrap().len()
    }

    fn send(&self, tx: &Sender<AudioChunk>, samples: Vec<f32>, rate: u32) {
        tx.send(AudioChunk {
            samples,
            sample_rate: rate,
        })
        .expect("channel to an active session queue must be open");
    }

    /// Feeds `count` 0.2 s fixture chunks into the active session and drains
    /// the resulting decoder output.
    fn feed_active(&mut self, count: usize) {
        let (chunks, rate) = load_chunks(&self.fixture_wav);
        let tx = self.active_sender();
        for index in 0..count {
            self.send(&tx, chunks[index % chunks.len()].clone(), rate);
            self.app.tick();
        }
        for _ in 0..8 {
            self.app.tick();
        }
    }

    fn view(&self) -> ControlSurfaceState {
        self.app.platform_view()
    }

    fn buffer_char_count(&self) -> usize {
        self.view().buffer_char_count
    }

    fn clipboard_writes(&self) -> Vec<String> {
        self.clipboard_writes.lock().unwrap().clone()
    }

    fn cues(&self) -> Vec<FeedbackCue> {
        self.cues.lock().unwrap().clone()
    }
}

fn toggle_buffer(h: &mut Harness) {
    h.dispatch(AppAction::ToggleBuffer);
}

fn toggle_listening(h: &mut Harness) {
    h.dispatch(AppAction::ToggleListening);
}

fn flush(h: &mut Harness) {
    h.dispatch(AppAction::FlushBuffer);
}

#[test]
fn r1_buffer_accumulates_without_injection_or_clipboard() {
    let mut h = make_harness();

    toggle_buffer(&mut h);
    assert!(h.app.state.listening);
    assert!(h.app.state.buffer);
    h.feed_active(40);

    let first_count = h.buffer_char_count();
    assert!(first_count > 0, "background capture must accumulate text");
    assert!(
        h.diffs.lock().unwrap().is_empty(),
        "buffer capture must never call the text injector"
    );
    assert!(
        h.clipboard_writes().is_empty(),
        "buffer capture must never write the clipboard"
    );

    toggle_buffer(&mut h);
    assert!(!h.app.state.listening);

    toggle_buffer(&mut h);
    assert!(h.app.state.buffer);
    h.feed_active(40);
    assert!(
        h.buffer_char_count() > first_count,
        "a second background session must append to the accumulated buffer"
    );
    assert!(h.diffs.lock().unwrap().is_empty());
}

#[test]
fn r2_flush_writes_and_clears() {
    let mut h = make_harness();
    toggle_buffer(&mut h);
    h.feed_active(40);
    let before = h.buffer_char_count();
    assert!(before > 0, "flush needs accumulated text");

    h.dispatch(AppAction::StopListening);
    assert!(!h.app.state.listening);
    flush(&mut h);

    let writes = h.clipboard_writes();
    assert_eq!(writes.len(), 1, "flush must write the clipboard exactly once");
    assert_eq!(
        writes[0].trim().chars().count(),
        before,
        "clipboard text must match the projected buffer length"
    );
    assert_eq!(h.buffer_char_count(), 0, "flush must clear the buffer");
    assert!(!h.view().buffer_capturing);

    flush(&mut h);
    assert_eq!(
        h.clipboard_writes().len(),
        1,
        "an empty buffer must not write the clipboard again"
    );
}

#[test]
fn r2_empty_flush_leaves_clipboard_untouched() {
    let mut h = make_harness();
    assert!(!h.app.state.listening);

    flush(&mut h);

    assert!(h.clipboard_writes().is_empty());
    assert!(!h.app.state.listening);
    assert!(!h.app.state.buffer);
    assert_eq!(h.buffer_char_count(), 0);
}

#[test]
fn r2_flush_while_buffer_recording_is_safe() {
    let mut h = make_harness();
    toggle_buffer(&mut h);
    h.feed_active(40);
    assert!(h.buffer_char_count() > 0);
    let old_tx = h.active_sender();

    flush(&mut h);
    assert!(!h.app.state.listening);
    assert!(!h.app.state.buffer);
    assert!(
        old_tx
            .send(AudioChunk {
                samples: vec![0.0; 4],
                sample_rate: 16000,
            })
            .is_err(),
        "flush during background capture must end the old session"
    );
    assert_eq!(h.clipboard_writes().len(), 1);
    assert_eq!(h.buffer_char_count(), 0);
    assert!(!h.view().buffer_capturing);

    toggle_buffer(&mut h);
    assert!(h.app.state.buffer);
    h.feed_active(40);
    assert!(
        h.buffer_char_count() > 0,
        "a new background session must grow the buffer again from zero"
    );
}

#[test]
fn r3_mode_switch_is_clean_and_realtime_injects() {
    let mut h = make_harness();
    toggle_buffer(&mut h);
    h.feed_active(40);
    let buffered = h.buffer_char_count();
    assert!(buffered > 0);
    let starts_before = h.starts();
    let background_tx = h.active_sender();

    toggle_listening(&mut h);
    assert!(h.app.state.listening);
    assert!(!h.app.state.buffer);
    assert_eq!(h.starts(), starts_before + 1);
    assert!(
        background_tx
            .send(AudioChunk {
                samples: vec![0.0; 4],
                sample_rate: 16000,
            })
            .is_err(),
        "the background session must be stopped by the mode switch"
    );

    h.feed_active(40);
    assert!(
        !h.diffs.lock().unwrap().is_empty(),
        "real-time capture must inject diffs"
    );
    assert_eq!(
        h.buffer_char_count(),
        buffered,
        "real-time capture must not grow the background buffer"
    );

    let diff_count = h.diffs.lock().unwrap().len();
    toggle_buffer(&mut h);
    assert!(h.app.state.buffer);
    assert!(h.app.state.listening);
    for _ in 0..6 {
        h.tick();
    }
    assert_eq!(
        h.diffs.lock().unwrap().len(),
        diff_count,
        "switching to background capture must freeze text injection"
    );
}

#[test]
fn r3_feedback_cues_are_distinct() {
    let cues = [
        FeedbackCue::RealtimeStart,
        FeedbackCue::RealtimeStop,
        FeedbackCue::BufferStart,
        FeedbackCue::BufferStop,
        FeedbackCue::FlushWritten,
        FeedbackCue::FlushEmpty,
        FeedbackCue::FlushError,
    ];
    for (i, a) in cues.iter().enumerate() {
        for b in &cues[i + 1..] {
            assert_ne!(
                cue_tones(*a),
                cue_tones(*b),
                "cue {:?} and {:?} must be distinguishable",
                a,
                b
            );
        }
    }

    let single = [
        FeedbackCue::RealtimeStart,
        FeedbackCue::RealtimeStop,
        FeedbackCue::BufferStart,
        FeedbackCue::BufferStop,
        FeedbackCue::FlushWritten,
        FeedbackCue::FlushEmpty,
    ];
    for cue in single.iter() {
        assert_eq!(
            cue_tones(*cue).len(),
            1,
            "cue {:?} must be a single tone",
            cue
        );
    }
    for (i, a) in single.iter().enumerate() {
        for b in &single[i + 1..] {
            assert_ne!(
                cue_tones(*a)[0].freq_hz,
                cue_tones(*b)[0].freq_hz,
                "cue {:?} and {:?} must have distinct frequencies",
                a,
                b
            );
        }
    }

    let mut h = make_harness();
    h.cues.lock().unwrap().clear();

    flush(&mut h);
    assert_eq!(h.cues().last(), Some(&FeedbackCue::FlushEmpty));

    toggle_buffer(&mut h);
    assert_eq!(h.cues().last(), Some(&FeedbackCue::BufferStart));
    h.feed_active(40);
    toggle_buffer(&mut h);
    assert_eq!(h.cues().last(), Some(&FeedbackCue::BufferStop));

    *h.clipboard_fail.lock().unwrap() = true;
    toggle_buffer(&mut h);
    h.feed_active(40);
    toggle_buffer(&mut h);
    flush(&mut h);
    assert_eq!(h.cues().last(), Some(&FeedbackCue::FlushError));
    assert!(h.clipboard_writes().is_empty());
}

#[test]
fn r4_defaults_avoid_f11_f12_and_legacy_config_loads() {
    let legacy = r#"{
        "selected_model": "echolet-xasr-zh-en-480ms-689ff18c584d29910da37b6fe904db0c1489c9d1",
        "history_enabled": false,
        "preload_model_on_startup": false,
        "model_idle_unload_minutes": 5
    }"#;
    let config: EcholetConfig = serde_json::from_str(legacy).unwrap();
    assert_eq!(config.resolved_hotkeys(), Hotkeys::default());

    let hotkeys = config.resolved_hotkeys();
    let mut canonicals = Vec::new();
    for action in HotkeyAction::ALL {
        let canonical = hotkeys.get(action).canonical();
        assert_ne!(canonical, "F11");
        assert_ne!(canonical, "F12");
        assert_eq!(
            HotkeySpec::parse(&canonical).unwrap().canonical(),
            canonical,
            "canonical specs must round-trip"
        );
        canonicals.push(canonical);
    }
    canonicals.sort();
    canonicals.dedup();
    assert_eq!(canonicals.len(), 3, "default hotkeys must be distinct");

    let invalid = r#"{
        "hotkeys": {
            "toggle_listening": "F10",
            "toggle_buffer": "Ctrl+Alt+",
            "flush_buffer": "Ctrl+Alt+V"
        }
    }"#;
    let config: EcholetConfig = serde_json::from_str(invalid).unwrap();
    assert_eq!(config.resolved_hotkeys(), Hotkeys::default());
}

#[test]
fn r4_duplicate_hotkey_rejected_without_persisting() {
    let mut h = make_harness();
    h.applied_hotkeys.lock().unwrap().clear();
    let guard = EnvGuard::new("hotkey-duplicate");
    let before = h.app.config.hotkeys.clone();
    let disk_before = guard.read_config();

    h.app.handle_action(AppAction::SetHotkey {
        action: HotkeyAction::ToggleBuffer,
        spec: HotkeySpec::parse("F10").unwrap().canonical(),
    });

    assert!(
        h.view().hotkey_error.is_some(),
        "a duplicate hotkey must be rejected with a projected error"
    );
    assert_eq!(h.app.config.hotkeys, before);
    assert!(
        h.applied_hotkeys.lock().unwrap().is_empty(),
        "a rejected hotkey must never reach the platform"
    );
    assert_eq!(guard.read_config(), disk_before);
}

#[test]
fn r4_valid_rebind_persists_and_calls_platform() {
    let mut h = make_harness();
    let guard = EnvGuard::new("hotkey-valid");
    h.applied_hotkeys.lock().unwrap().clear();

    h.app.handle_action(AppAction::SetHotkey {
        action: HotkeyAction::ToggleBuffer,
        spec: "Ctrl+Alt+X".to_string(),
    });

    let applied = h
        .applied_hotkeys
        .lock()
        .unwrap()
        .last()
        .cloned()
        .expect("a valid rebind must reach the platform");
    assert_eq!(applied.toggle_buffer.canonical(), "Ctrl+Alt+X");
    assert_eq!(h.app.config.hotkeys.toggle_buffer, "Ctrl+Alt+X");
    let disk = guard.read_config().expect("valid rebind must persist");
    assert!(disk.contains("Ctrl+Alt+X"));
    assert!(h.view().hotkey_error.is_none());
    let projected = h.view();
    let row = projected
        .hotkeys
        .iter()
        .find(|row| row.action == HotkeyAction::ToggleBuffer)
        .expect("projection must contain every hotkey action");
    assert_eq!(row.spec, "Ctrl+Alt+X");

    let flush_before = h.app.config.hotkeys.flush_buffer.clone();
    *h.apply_fail_spec.lock().unwrap() = Some("Ctrl+Alt+Z".to_string());
    h.app.handle_action(AppAction::SetHotkey {
        action: HotkeyAction::FlushBuffer,
        spec: "Ctrl+Alt+Z".to_string(),
    });

    assert!(h.view().hotkey_error.is_some());
    assert_eq!(h.app.config.hotkeys.flush_buffer, flush_before);
    let last = h
        .applied_hotkeys
        .lock()
        .unwrap()
        .last()
        .cloned()
        .expect("a failed apply must be rolled back through the platform");
    assert_eq!(
        last.flush_buffer.canonical(),
        flush_before,
        "the platform must be restored to the previous hotkey set"
    );
}

#[test]
fn r5_digit_and_numpad_are_distinct() {
    let digit = HotkeySpec::parse("Ctrl+Alt+Digit1").unwrap();
    let numpad = HotkeySpec::parse("Ctrl+Alt+Numpad1").unwrap();
    assert_ne!(digit, numpad);
    assert_eq!(HotkeySpec::parse(&digit.canonical()).unwrap(), digit);
    assert_eq!(HotkeySpec::parse(&numpad.canonical()).unwrap(), numpad);

    let mut hotkeys = Hotkeys::default();
    hotkeys.set(HotkeyAction::ToggleBuffer, digit);
    hotkeys.set(HotkeyAction::FlushBuffer, numpad);
    assert!(hotkeys.validate().is_ok());

    assert!(HotkeySpec::parse("Numpad1").is_ok());
    assert_eq!(HotkeySpec::parse("Digit1"), Err(HotkeyError::BareKey));
    assert_eq!(HotkeySpec::parse("A"), Err(HotkeyError::BareKey));

    let config = HotkeyConfig::from_hotkeys(&hotkeys);
    let json = serde_json::to_string(&config).unwrap();
    assert!(json.contains("Ctrl+Alt+Digit1"));
    assert!(json.contains("Ctrl+Alt+Numpad1"));
    assert_ne!(config.toggle_buffer, config.flush_buffer);
}

#[test]
fn r2_flush_in_realtime_writes_existing_buffer() {
    let mut h = make_harness();
    toggle_buffer(&mut h);
    h.feed_active(40);
    assert!(h.buffer_char_count() > 0);
    toggle_buffer(&mut h);
    assert!(!h.app.state.listening);

    toggle_listening(&mut h);
    assert!(h.app.state.listening);
    assert!(!h.app.state.buffer);

    flush(&mut h);
    assert_eq!(
        h.clipboard_writes().len(),
        1,
        "flush during realtime capture must still write the existing buffer"
    );
    assert_eq!(h.buffer_char_count(), 0);
    assert!(
        h.app.state.listening && !h.app.state.buffer,
        "flushing the background buffer must not interrupt realtime capture"
    );
}

#[test]
fn r2_clear_while_buffer_recording_is_safe() {
    let mut h = make_harness();
    toggle_buffer(&mut h);
    h.feed_active(40);
    assert!(h.buffer_char_count() > 0);

    h.dispatch(AppAction::ClearBuffer);
    assert!(!h.app.state.listening, "clear must stop background capture");
    assert_eq!(h.buffer_char_count(), 0);
    assert!(h.clipboard_writes().is_empty(), "clear must not touch the clipboard");

    toggle_buffer(&mut h);
    assert!(h.app.state.buffer);
    h.feed_active(40);
    assert!(h.buffer_char_count() > 0, "a fresh session must grow from zero");
}

#[test]
fn r4_startup_registration_failure_is_projected() {
    let h = make_harness_with_failure(Some("F10".to_string()));
    let view = h.view();
    let error = view
        .hotkey_error
        .expect("a failed startup registration must be projected");
    assert!(error.message.contains("register"), "message must explain the failure");
}

#[test]
fn r1_numpad_operator_hotkeys_parse_and_allow_bare() {
    for name in [
        "NumpadMultiply",
        "NumpadDivide",
        "NumpadAdd",
        "NumpadSubtract",
        "NumpadDecimal",
    ] {
        let parsed = HotkeySpec::parse(name).unwrap();
        assert!(parsed.modifiers.is_empty(), "{name} must be allowed bare");
        assert_eq!(parsed.canonical(), name);
        assert_eq!(HotkeySpec::parse(&parsed.canonical()).unwrap(), parsed);
    }

    let ctrl_add = HotkeySpec::parse("Ctrl+NumpadAdd").unwrap();
    assert!(ctrl_add.modifiers.ctrl);
    assert!(matches!(
        HotkeySpec::parse("Multiply"),
        Err(HotkeyError::UnknownToken(_))
    ));

    let mut hotkeys = Hotkeys::default();
    let numpad_add = HotkeySpec::parse("NumpadAdd").unwrap();
    hotkeys.set(HotkeyAction::ToggleBuffer, numpad_add);
    hotkeys.set(HotkeyAction::FlushBuffer, numpad_add);
    assert_eq!(
        hotkeys.conflict(),
        Some((HotkeyAction::ToggleBuffer, HotkeyAction::FlushBuffer))
    );
    hotkeys.set(
        HotkeyAction::FlushBuffer,
        HotkeySpec::parse("Ctrl+NumpadAdd").unwrap(),
    );
    assert!(hotkeys.conflict().is_none());

    let config = HotkeyConfig::from_hotkeys(&hotkeys);
    assert_eq!(config.toggle_buffer, "NumpadAdd");
}

#[test]
fn r2_flush_injects_and_keeps_clipboard() {
    let mut h = make_harness();
    toggle_buffer(&mut h);
    h.feed_active(40);
    h.dispatch(AppAction::StopListening);

    flush(&mut h);

    let writes = h.clipboard_writes();
    assert_eq!(writes.len(), 1, "flush must write the clipboard exactly once");
    let diffs = h.diffs.lock().unwrap().clone();
    assert_eq!(diffs, vec![(0, writes[0].clone())]);
    assert_eq!(h.buffer_char_count(), 0);
}

#[test]
fn r2_empty_flush_never_injects() {
    let mut h = make_harness();

    flush(&mut h);

    assert!(h.clipboard_writes().is_empty());
    assert!(h.diffs.lock().unwrap().is_empty());
}

#[test]
fn r2_flush_clipboard_failure_keeps_buffer_without_injection() {
    let mut h = make_harness();
    toggle_buffer(&mut h);
    h.feed_active(40);
    let before = h.buffer_char_count();
    assert!(before > 0);
    *h.clipboard_fail.lock().unwrap() = true;

    flush(&mut h);

    assert!(h.diffs.lock().unwrap().is_empty());
    assert!(h.buffer_char_count() > 0);
    assert_eq!(h.buffer_char_count(), before);
    assert_eq!(h.cues().last(), Some(&FeedbackCue::FlushError));
}

#[test]
fn r1_flush_auto_enter_defaults_off_and_persists() {
    let mut h = make_harness();
    let guard = EnvGuard::new("flush-auto-enter");

    assert!(!h.app.config.flush_auto_enter);
    assert!(!h.view().flush_auto_enter);
    assert!(!serde_json::from_str::<EcholetConfig>("{}")
        .unwrap()
        .flush_auto_enter);

    h.dispatch(AppAction::SetFlushAutoEnter(true));

    assert!(h.app.config.flush_auto_enter);
    assert!(h.view().flush_auto_enter);
    let disk = guard.read_config().expect("config must persist");
    assert!(disk.contains("\"flush_auto_enter\": true"));
    assert!(EcholetConfig::load_from(&guard.config_path()).flush_auto_enter);
}

#[test]
fn r2_flush_auto_enter_sends_enter_after_injection() {
    let mut h = make_harness();
    h.app.config.flush_auto_enter = true;
    toggle_buffer(&mut h);
    h.feed_active(40);
    h.dispatch(AppAction::StopListening);

    flush(&mut h);

    let writes = h.clipboard_writes();
    assert_eq!(writes.len(), 1, "flush must write the clipboard exactly once");
    assert!(
        !writes[0].ends_with('\n'),
        "clipboard text must stay verbatim without an appended newline"
    );
    let diffs = h.diffs.lock().unwrap().clone();
    assert_eq!(diffs.len(), 1);
    assert_eq!(diffs[0].1, writes[0]);
    assert_eq!(*h.enters.lock().unwrap(), vec![1]);
    assert_eq!(h.buffer_char_count(), 0);

    flush(&mut h);
    assert_eq!(
        *h.enters.lock().unwrap(),
        vec![1],
        "an empty flush must not press Enter"
    );
}

#[test]
fn r2_flush_auto_enter_off_never_presses_enter() {
    let mut h = make_harness();
    toggle_buffer(&mut h);
    h.feed_active(40);
    h.dispatch(AppAction::StopListening);

    flush(&mut h);

    assert_eq!(h.clipboard_writes().len(), 1);
    assert_eq!(h.diffs.lock().unwrap().len(), 1);
    assert!(h.enters.lock().unwrap().is_empty());
}

#[test]
fn r2_auto_enter_skipped_on_empty_and_clipboard_failure() {
    let mut h = make_harness();
    h.app.config.flush_auto_enter = true;

    flush(&mut h);

    assert!(h.clipboard_writes().is_empty());
    assert!(h.diffs.lock().unwrap().is_empty());
    assert!(h.enters.lock().unwrap().is_empty());

    toggle_buffer(&mut h);
    h.feed_active(40);
    h.dispatch(AppAction::StopListening);
    *h.clipboard_fail.lock().unwrap() = true;

    flush(&mut h);

    assert!(h.diffs.lock().unwrap().is_empty());
    assert!(h.enters.lock().unwrap().is_empty());
    assert!(h.buffer_char_count() > 0);
    assert_eq!(h.cues().last(), Some(&FeedbackCue::FlushError));
}
