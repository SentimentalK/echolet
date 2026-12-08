use crossbeam_channel::unbounded;
use echolet::actions::AppAction;
use echolet::config::EcholetConfig;
use echolet::models::manifest::ModelManifest;
use echolet::models::registry::{ModelRegistry, VerificationStatus};
use echolet::ui::control_surface::{
    build_control_surface_state, ModelPrimaryAction, RuntimeState,
};
use echolet::ui::desktop::adapter::{DesktopPanelViewModel, SlintControlSurfaceAdapter};
use echolet::ui::desktop::controller::DesktopPanelRuntime;
use slint::Model;
use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;

const XASR_480_ID: &str = "echolet-xasr-zh-en-480ms-689ff18c584d29910da37b6fe904db0c1489c9d1";
const XASR_960_ID: &str = "echolet-xasr-zh-en-960ms-689ff18c584d29910da37b6fe904db0c1489c9d1";

thread_local! {
    static BACKEND_READY: Cell<bool> = const { Cell::new(false) };
}

fn ensure_backend() {
    BACKEND_READY.with(|ready| {
        if !ready.get() {
            i_slint_backend_testing::init_no_event_loop();
            ready.set(true);
        }
    });
}

fn init_runtime() -> (DesktopPanelRuntime, crossbeam_channel::Receiver<AppAction>) {
    ensure_backend();
    let (tx, rx) = unbounded();
    let (_handle, init) = DesktopPanelRuntime::init(tx);
    (DesktopPanelRuntime::from_init(init), rx)
}

fn installed_state() -> HashSet<String> {
    HashSet::from([XASR_480_ID.to_string(), XASR_960_ID.to_string()])
}

fn ready_state() -> echolet::ui::control_surface::ControlSurfaceState {
    let registry =
        ModelRegistry::from_str(include_str!("../models/registry.json")).expect("registry parses");
    build_control_surface_state(
        &registry,
        Some(XASR_480_ID),
        &installed_state(),
        &HashSet::new(),
        &HashMap::new(),
        &EcholetConfig::default(),
        RuntimeState::Ready,
        false,
    )
}

fn unique_tmp_dir(tag: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    std::env::temp_dir().join(format!(
        "echolet-041b-{}-{}-{}",
        tag,
        std::process::id(),
        nanos
    ))
}

#[test]
fn r1_registry_pins_immutable_960ms_release() {
    let registry =
        ModelRegistry::from_str(include_str!("../models/registry.json")).expect("registry parses");
    assert_eq!(registry.models.len(), 5);
    assert_eq!(registry.models[1].id, XASR_960_ID);
    assert_eq!(registry.default_model_id, XASR_480_ID);

    let entry = registry.get_model(XASR_960_ID).expect("960ms entry present");
    assert_eq!(entry.display_name, "X-ASR 0.16B (960ms)");
    assert_eq!(entry.display_title(), "X-ASR 0.16B (960ms) — 2026");
    assert_eq!(entry.languages, vec!["zh", "en"]);
    assert_eq!(entry.language_label(), "Chinese + English");
    assert_eq!(
        entry.verification_status,
        VerificationStatus::Experimental
    );
    assert_eq!(entry.family, "online-transducer");
    assert_eq!(entry.files.encoder, "encoder-960ms.onnx");
    assert_eq!(entry.files.decoder, "decoder-960ms.onnx");
    assert_eq!(entry.files.joiner, "joiner-960ms.onnx");
    assert_eq!(entry.files.tokens, "tokens.txt");
    assert_eq!(entry.runtime.model_type.as_deref(), Some("zipformer2"));
    assert_eq!(entry.runtime.sample_rate, 16000);
    assert_eq!(entry.runtime.feature_dim, 80);
    assert_eq!(entry.runtime.decoding_method, "greedy_search");
    assert_eq!(entry.runtime.max_active_paths, 4);
    assert!(!entry.source.bundled);
    assert_eq!(
        entry.source.repository.as_deref(),
        Some("https://huggingface.co/GilgameshWind/X-ASR-zh-en")
    );
    assert_eq!(
        entry.source.revision.as_deref(),
        Some("689ff18c584d29910da37b6fe904db0c1489c9d1")
    );
    assert_eq!(
        entry.source.url.as_deref(),
        Some("https://github.com/SentimentalK/echolet/releases/download/model-xasr-zh-en-960ms-r1/model-xasr-zh-en-960ms-r1.tar.zst")
    );
    let sha = entry.source.sha256.as_deref().expect("archive sha present");
    assert_eq!(sha.len(), 64);
    assert!(sha
        .chars()
        .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c)));
    assert_eq!(entry.installed_size_bytes, Some(614_595_317));
    assert_eq!(entry.download_size_bytes, Some(551_843_687));
    assert_eq!(
        entry.upstream_release_date.as_deref(),
        Some("2026-05-18")
    );
    assert_eq!(
        entry.license.as_ref().and_then(|l| l.spdx.as_deref()),
        Some("Apache-2.0")
    );

    let def: serde_json::Value = serde_json::from_str(include_str!("../models/base-model-960ms.json"))
        .expect("960ms definition parses");
    assert_eq!(def["id"], "xasr-zh-en-960ms");
    assert_eq!(def["revision"], "r1");
    assert_eq!(def["upstream_revision"], entry.source.revision.as_deref().unwrap());
    assert_eq!(def["license"], "Apache-2.0");
    assert_eq!(def["install_manifest"], "models/xasr-zh-en-960ms.model.json");

    let expected = [
        (
            "encoder",
            "dd9484b7c34c951495f3420f26f9f2ab706e748bc087cd14dfe0b90d3156264f",
        ),
        (
            "decoder",
            "3658368d274a5d5fd39a7ac20c46bed0ad9cfea1f0feddef30d5d89797c1f499",
        ),
        (
            "joiner",
            "03781c98165a2385024c9cecdd2b6b13310d81db23a62c7da420782c2915cf81",
        ),
        (
            "tokens",
            "b818a60878b9aae978cbb8ad594acbd403d76d1af2e31ef4197c84e2dbdba27c",
        ),
    ];
    let registry_names = [
        entry.files.encoder.as_str(),
        entry.files.decoder.as_str(),
        entry.files.joiner.as_str(),
        entry.files.tokens.as_str(),
    ];
    for (index, (key, expected_sha)) in expected.iter().enumerate() {
        assert_eq!(def["files"][key]["sha256"], *expected_sha);
        assert_eq!(def["files"][key]["name"], registry_names[index]);
    }

    let derived_url = format!(
        "https://github.com/SentimentalK/echolet/releases/download/model-{id}-{rev}/model-{id}-{rev}.tar.zst",
        id = def["id"].as_str().unwrap(),
        rev = def["revision"].as_str().unwrap()
    );
    assert_eq!(Some(derived_url.as_str()), entry.source.url.as_deref());
}

#[test]
fn r2_registry_entry_builds_installable_manifest() {
    let registry =
        ModelRegistry::from_str(include_str!("../models/registry.json")).expect("registry parses");
    let entry = registry.get_model(XASR_960_ID).expect("960ms entry present");
    let manifest = entry.to_manifest();

    assert_eq!(manifest.id, entry.id);
    assert_eq!(manifest.languages, entry.languages);
    assert_eq!(manifest.encoder, entry.files.encoder);
    assert_eq!(manifest.decoder, entry.files.decoder);
    assert_eq!(manifest.joiner, entry.files.joiner);
    assert_eq!(manifest.tokens, entry.files.tokens);
    assert_eq!(manifest.family, entry.family);
    assert_eq!(manifest.model_type, entry.runtime.model_type);

    let dir = unique_tmp_dir("r2");
    fs::create_dir_all(&dir).expect("temp dir");
    for name in [&manifest.encoder, &manifest.decoder, &manifest.joiner, &manifest.tokens] {
        fs::write(dir.join(name), b"content").expect("write model file");
    }
    manifest.validate_files(&dir).expect("all files present");
    fs::remove_file(dir.join(&manifest.joiner)).expect("remove joiner");
    let err = manifest
        .validate_files(&dir)
        .expect_err("missing joiner must fail");
    assert!(err.contains("Joiner ONNX model"));

    let manifest_path = dir.join("model.json");
    manifest.save_to_file(&manifest_path).expect("save manifest");
    let loaded = ModelManifest::from_file(&manifest_path).expect("load manifest");
    assert_eq!(loaded, manifest);

    fs::remove_dir_all(&dir).expect("cleanup temp dir");
}

#[test]
fn r3_panel_group_lists_both_bilingual_models() {
    let registry =
        ModelRegistry::from_str(include_str!("../models/registry.json")).expect("registry parses");
    let state = build_control_surface_state(
        &registry,
        Some(XASR_480_ID),
        &installed_state(),
        &HashSet::new(),
        &HashMap::new(),
        &EcholetConfig::default(),
        RuntimeState::Ready,
        false,
    );

    assert_eq!(state.model_groups.len(), 2);
    assert_eq!(state.model_groups[0].id, "zh-en");
    assert_eq!(state.model_groups[0].label, "Chinese + English");
    assert_eq!(state.model_groups[0].models.len(), 2);
    assert_eq!(state.model_groups[0].models[0].id, XASR_480_ID);
    assert_eq!(state.model_groups[0].models[1].id, XASR_960_ID);
    assert_eq!(state.model_groups[1].id, "en");
    assert_eq!(state.model_groups[1].models.len(), 3);
    assert!(state.model_groups.iter().all(|g| g.id != "multilingual"));

    let row_480 = state.find_model(XASR_480_ID).expect("480 row");
    assert!(row_480.selected);
    assert_eq!(row_480.primary_action, ModelPrimaryAction::None);
    assert_eq!(row_480.verification_label, "Echolet Verified");

    let row_960 = state.find_model(XASR_960_ID).expect("960 row");
    assert!(row_960.installed);
    assert!(!row_960.selected);
    assert_eq!(row_960.primary_action, ModelPrimaryAction::Select);
    assert!(row_960.enabled);
    assert_eq!(row_960.verification_label, "Experimental");

    let vm = DesktopPanelViewModel::from_control_surface(&state);
    assert_eq!(vm.model_groups.len(), 2);
    assert_eq!(vm.models.len(), 5);
    assert_eq!(vm.models[0].label, "X-ASR 0.16B");
    assert_eq!(vm.models[0].action_label, "Selected");
    assert_eq!(vm.models[1].label, "X-ASR 0.16B (960ms)");
    assert_eq!(vm.models[1].action_label, "Select");
    assert!(vm.models[1].action_enabled);
    assert_eq!(vm.models[1].group_label, "Chinese + English");
    assert!(vm.models[1].status_text.contains("586 MB"));

    let uninstalled = build_control_surface_state(
        &registry,
        None,
        &HashSet::new(),
        &HashSet::new(),
        &HashMap::new(),
        &EcholetConfig::default(),
        RuntimeState::NoModel,
        false,
    );
    let uninstalled_960 = uninstalled.find_model(XASR_960_ID).expect("960 row");
    assert_eq!(
        uninstalled_960.primary_action,
        ModelPrimaryAction::Download
    );
    let uninstalled_vm = DesktopPanelViewModel::from_control_surface(&uninstalled);
    let vm_960 = uninstalled_vm
        .models
        .iter()
        .find(|m| m.id == XASR_960_ID)
        .expect("960 vm row");
    assert_eq!(vm_960.action_label, "Download");
}

#[cfg_attr(
    target_os = "macos",
    ignore = "macOS requires the main thread for a Slint window"
)]
#[test]
fn r3_panel_renders_both_model_rows() {
    let (mut runtime, _rx) = init_runtime();
    let panel = runtime.ensure_panel().expect("panel initializes");

    let state = ready_state();
    let vm = DesktopPanelViewModel::from_control_surface(&state);
    SlintControlSurfaceAdapter::apply_to_panel(panel, &vm);

    let groups = panel.get_model_groups();
    assert_eq!(groups.row_count(), 2);
    let group = groups.row_data(0).expect("bilingual group");
    assert_eq!(group.label, "Chinese + English");
    assert_eq!(group.models.row_count(), 2);
    let row_480 = group.models.row_data(0).expect("480 row");
    assert_eq!(row_480.id, XASR_480_ID);
    assert_eq!(row_480.label, "X-ASR 0.16B");
    let row_960 = group.models.row_data(1).expect("960 row");
    assert_eq!(row_960.id, XASR_960_ID);
    assert_eq!(row_960.label, "X-ASR 0.16B (960ms)");
    assert_eq!(row_960.action_label, "Select");
}
