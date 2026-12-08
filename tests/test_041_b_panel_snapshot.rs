
use echolet::actions::AppAction;
use echolet::config::EcholetConfig;
use echolet::models::registry::ModelRegistry;
use echolet::ui::control_surface::{build_control_surface_state, RuntimeState};
use echolet::ui::desktop::adapter::{DesktopPanelViewModel, SlintControlSurfaceAdapter};
use echolet::ui::desktop::controller::DesktopPanelRuntime;
use slint::ComponentHandle;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

const XASR_480_ID: &str = "echolet-xasr-zh-en-480ms-689ff18c584d29910da37b6fe904db0c1489c9d1";
const XASR_960_ID: &str = "echolet-xasr-zh-en-960ms-689ff18c584d29910da37b6fe904db0c1489c9d1";

#[cfg_attr(
    target_os = "macos",
    ignore = "macOS requires the main thread for a Slint window"
)]
#[test]
fn panel_snapshot_both_bilingual_models() {
    let Ok(path) = std::env::var("ECHOLET_PANEL_SNAPSHOT") else {
        return;
    };
    if path.trim().is_empty() {
        return;
    }

    std::thread::Builder::new()
        .name("panel-snapshot-041b".to_string())
        .spawn(move || render_snapshot(&path))
        .expect("snapshot thread spawns")
        .join()
        .expect("snapshot thread succeeds");
}

fn render_snapshot(path: &str) {
    let backend = i_slint_backend_testing::TestingBackend::new(
        i_slint_backend_testing::TestingBackendOptions {
            mock_time: true,
            threading: true,
            renderer_name: Some("software".into()),
        },
    );
    slint::platform::set_platform(Box::new(backend)).expect("snapshot platform");

    let (tx, _rx) = crossbeam_channel::unbounded::<AppAction>();
    let (_handle, init) = DesktopPanelRuntime::init(tx);
    let mut runtime = DesktopPanelRuntime::from_init(init);
    let panel = runtime.ensure_panel().expect("panel initializes");

    let registry =
        ModelRegistry::from_str(include_str!("../models/registry.json")).expect("registry parses");
    let installed = HashSet::from([XASR_480_ID.to_string(), XASR_960_ID.to_string()]);
    let state = build_control_surface_state(
        &registry,
        Some(XASR_480_ID),
        &installed,
        &HashSet::new(),
        &HashMap::new(),
        &EcholetConfig::default(),
        RuntimeState::Ready,
        false,
    );
    let vm = DesktopPanelViewModel::from_control_surface(&state);
    assert_eq!(vm.model_groups.len(), 2);
    assert_eq!(vm.model_groups[0].label, "Chinese + English");
    assert_eq!(vm.model_groups[0].models.len(), 2);
    assert_eq!(vm.model_groups[0].models[0].id, XASR_480_ID);
    assert_eq!(vm.model_groups[0].models[1].id, XASR_960_ID);
    SlintControlSurfaceAdapter::apply_to_panel(panel, &vm);

    panel.show().expect("panel shows");
    panel
        .window()
        .set_size(slint::LogicalSize::new(416.0, 780.0));
    slint::platform::update_timers_and_animations();

    let snapshot = panel.window().take_snapshot().expect("snapshot renders");
    let width = snapshot.width();
    let height = snapshot.height();
    assert_eq!((width, height), (416, 780));

    let mut rgba = Vec::with_capacity(width as usize * height as usize * 4);
    for pixel in snapshot.as_slice() {
        rgba.extend_from_slice(&[pixel.r, pixel.g, pixel.b, pixel.a]);
    }

    let path = Path::new(path);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("snapshot directory");
    }
    {
        let file = fs::File::create(path).expect("snapshot file");
        let mut encoder = png::Encoder::new(file, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().expect("png header");
        writer.write_image_data(&rgba).expect("png data");
    }

    let decoder = png::Decoder::new(std::io::BufReader::new(
        fs::File::open(path).expect("reopen snapshot"),
    ));
    let reader = decoder.read_info().expect("read png info");
    let info = reader.info();
    assert_eq!((info.width, info.height), (416, 780));

    println!("panel snapshot: {} (416x780)", path.display());
}
