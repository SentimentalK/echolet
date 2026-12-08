
use echolet::asr::OnlineRecognizer;
use echolet::models::download::InstallPhase;
use echolet::models::manager::ModelManager;
use echolet::models::manifest::ModelManifest;
use echolet::models::registry::{ModelRegistry, VerificationStatus};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

const XASR_480_ID: &str = "echolet-xasr-zh-en-480ms-689ff18c584d29910da37b6fe904db0c1489c9d1";
const XASR_960_ID: &str = "echolet-xasr-zh-en-960ms-689ff18c584d29910da37b6fe904db0c1489c9d1";

const TEST_WAV_URL: &str = "https://huggingface.co/csukuangfj/sherpa-onnx-streaming-zipformer-bilingual-zh-en-2023-02-20/resolve/main/test_wavs/0.wav";
const TEST_WAV_SHA256: &str = "7d93384ca14702cc584a7a33fe2fed92e89e708549161cb12ea38c916882103b";

fn e2e_enabled() -> bool {
    matches!(
        std::env::var("ECHOLET_XASR_960MS_E2E").as_deref(),
        Ok("1") | Ok("true") | Ok("TRUE")
    )
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}

fn unique_tmp_root() -> PathBuf {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    std::env::temp_dir().join(format!(
        "echolet-041b-e2e-{}-{}",
        std::process::id(),
        now
    ))
}

fn acquire_test_wav(root: &Path) -> Result<PathBuf, String> {
    let bytes = if let Ok(local) = std::env::var("ECHOLET_XASR_960MS_WAV") {
        eprintln!("[041b-e2e] Reading local test WAV from {}", local);
        fs::read(&local).map_err(|e| format!("Failed to read local test WAV {}: {}", local, e))?
    } else {
        eprintln!("[041b-e2e] Downloading known test WAV from {}", TEST_WAV_URL);
        let agent = ureq::AgentBuilder::new()
            .timeout(Duration::from_secs(120))
            .build();
        let response = agent
            .get(TEST_WAV_URL)
            .call()
            .map_err(|e| format!("Failed to download test WAV: {}", e))?;
        let mut buf = Vec::new();
        response
            .into_reader()
            .read_to_end(&mut buf)
            .map_err(|e| format!("Failed to read test WAV body: {}", e))?;
        buf
    };

    let observed = sha256_hex(&bytes);
    if observed != TEST_WAV_SHA256 {
        return Err(format!(
            "Test WAV SHA256 mismatch.\nExpected: {}\nGot:      {}",
            TEST_WAV_SHA256, observed
        ));
    }

    let path = root.join("0.wav");
    fs::write(&path, &bytes).map_err(|e| format!("Failed to write test WAV: {}", e))?;
    Ok(path)
}

fn decode_wav_as_f32_mono16k(path: &Path) -> Result<Vec<f32>, String> {
    let bytes = fs::read(path).map_err(|e| format!("Failed to read wav {:?}: {}", path, e))?;
    if bytes.len() <= 44 {
        return Err(format!(
            "WAV {:?} is too short to contain PCM samples",
            path
        ));
    }
    Ok(bytes[44..]
        .chunks_exact(2)
        .map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0)
        .collect())
}

fn has_visible_text(text: &str) -> bool {
    let trimmed = text.trim();
    let visible = trimmed.chars().filter(|c| !c.is_whitespace()).count();
    visible >= 2
        && trimmed
            .chars()
            .any(|c| c.is_alphanumeric() || ('\u{4e00}'..='\u{9fff}').contains(&c))
}

fn installed_pack_size(model_dir: &Path, manifest: &ModelManifest) -> u64 {
    [
        &manifest.encoder,
        &manifest.decoder,
        &manifest.joiner,
        &manifest.tokens,
    ]
    .iter()
    .filter_map(|name| fs::metadata(model_dir.join(name)).ok())
    .map(|m| m.len())
    .sum()
}

#[test]
fn test_041b_e2e_real_install_and_decode() {
    if !e2e_enabled() {
        eprintln!("[041b-e2e] ECHOLET_XASR_960MS_E2E is not set; skipping real-network verification (CI-safe).");
        return;
    }

    let result = run_e2e();
    if let Err(err) = &result {
        eprintln!("[041b-e2e] FAILED: {}", err);
    }
    assert!(
        result.is_ok(),
        "041b end-to-end verification failed: {:?}",
        result.err()
    );
}

fn run_e2e() -> Result<(), String> {
    let registry = ModelRegistry::from_str(include_str!("../models/registry.json"))
        .map_err(|e| format!("shipped registry must parse: {}", e))?;
    if registry.default_model_id != XASR_480_ID {
        return Err(format!(
            "default model must stay {}, got {}",
            XASR_480_ID, registry.default_model_id
        ));
    }
    let entry = registry
        .get_model(XASR_960_ID)
        .ok_or("960ms entry missing from registry")?
        .clone();
    if entry.verification_status != VerificationStatus::Experimental {
        return Err(format!(
            "960ms entry must stay Experimental, got {:?}",
            entry.verification_status
        ));
    }
    let archive_url = entry
        .source
        .url
        .as_deref()
        .filter(|u| !u.is_empty())
        .ok_or("960ms entry has no archive url")?;
    let archive_sha = entry
        .source
        .sha256
        .as_deref()
        .filter(|s| !s.is_empty())
        .ok_or("960ms entry has no archive sha256")?;

    eprintln!("[041b-e2e] archive_url={}", archive_url);
    eprintln!("[041b-e2e] expected_sha={}", archive_sha);

    let root = unique_tmp_root();
    let bundled = root.join("bundled");
    let user = root.join("user");
    let config = root.join("config.json");
    fs::create_dir_all(&bundled).map_err(|e| format!("mkdir bundled: {}", e))?;
    fs::create_dir_all(&user).map_err(|e| format!("mkdir user: {}", e))?;
    fs::write(
        bundled.join("registry.json"),
        include_str!("../models/registry.json"),
    )
    .map_err(|e| format!("write bundled registry: {}", e))?;

    let cleanup = |root: &Path| {
        let _ = fs::remove_dir_all(root);
    };

    let run = (|| -> Result<(), String> {
        let mut manager =
            ModelManager::new_with_paths(bundled.clone(), user.clone(), config.clone())?;
        if !manager.installed.is_empty() {
            return Err(format!(
                "expected clean NO_MODEL state, found {:?}",
                manager.installed.keys().collect::<Vec<_>>()
            ));
        }
        if manager.active_model_id().is_some() {
            return Err("expected no active model in clean state".to_string());
        }

        let mut advertised_total: Option<u64> = None;
        let mut observed_downloaded: u64 = 0;
        {
            let mut on_progress = |phase: InstallPhase| {
                if let InstallPhase::Downloading {
                    downloaded_bytes,
                    total_bytes,
                } = phase
                {
                    observed_downloaded = observed_downloaded.max(downloaded_bytes);
                    if let Some(total) = total_bytes {
                        advertised_total = Some(total);
                    }
                }
            };
            manager
                .install_registry_model(XASR_960_ID, Some(&mut on_progress))
                .map_err(|e| format!("product install failed: {}", e))?;
        }

        let installed = manager
            .get_model(XASR_960_ID)
            .ok_or("installed model missing from manager")?
            .clone();
        installed
            .manifest
            .validate_files(&installed.dir)
            .map_err(|e| format!("installed manifest validation failed: {}", e))?;

        if manager.active_model_id().is_some() {
            return Err(format!(
                "install must not auto-select, but active model is {:?}",
                manager.active_model_id()
            ));
        }
        if manager.active_model_id() == Some(XASR_960_ID) {
            return Err("960ms model must not become active on install".to_string());
        }

        for name in [
            &installed.manifest.encoder,
            &installed.manifest.decoder,
            &installed.manifest.joiner,
            &installed.manifest.tokens,
        ] {
            let len = fs::metadata(installed.dir.join(name))
                .map_err(|e| format!("installed file {} missing: {}", name, e))?
                .len();
            if len == 0 {
                return Err(format!("installed file {} is empty", name));
            }
        }

        let download_size = advertised_total.unwrap_or(observed_downloaded);
        let installed_size = installed_pack_size(&installed.dir, &installed.manifest);
        eprintln!("[041b-e2e] downloaded_bytes={}", observed_downloaded);
        eprintln!("[041b-e2e] download_size_bytes={}", download_size);
        eprintln!("[041b-e2e] installed_size_bytes={}", installed_size);

        if entry.download_size_bytes != Some(download_size) {
            return Err(format!(
                "registry download_size_bytes {:?} != observed {}",
                entry.download_size_bytes, download_size
            ));
        }
        if entry.installed_size_bytes != Some(installed_size) {
            return Err(format!(
                "registry installed_size_bytes {:?} != observed {}",
                entry.installed_size_bytes, installed_size
            ));
        }

        let wav_path = acquire_test_wav(&root)?;
        let samples = decode_wav_as_f32_mono16k(&wav_path)?;

        let load_start = std::time::Instant::now();
        let recognizer = Arc::new(
            OnlineRecognizer::new(&installed.dir)
                .map_err(|e| format!("recognizer init failed: {}", e))?,
        );
        let cold_load_ms = load_start.elapsed().as_millis();
        eprintln!("[041b-e2e] cold_load_ms={}", cold_load_ms);

        let stream = recognizer
            .create_stream()
            .map_err(|e| format!("stream creation failed: {}", e))?;
        for chunk in samples.chunks(3200) {
            stream.accept_waveform(16000, chunk);
            stream.decode_all_ready();
        }
        let tail = vec![0.0f32; 4800];
        stream.accept_waveform(16000, &tail);
        stream.decode_all_ready();

        let transcript = stream.get_result();
        eprintln!("[041b-e2e] transcript={}", transcript);
        if !has_visible_text(&transcript) {
            return Err(format!(
                "inference produced an empty/insane transcript: {:?}",
                transcript
            ));
        }

        Ok(())
    })();

    cleanup(&root);
    run
}
