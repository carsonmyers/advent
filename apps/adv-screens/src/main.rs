//! `adv-screens [OUT_DIR]` (default `docs/images`): renders the README screenshots headlessly.
//!
//! Both front ends run on a real engine (`AppCore`) over an invented demo year ([`world`]); the
//! day-6 puzzle is solved by a real solution process (`adv-screens-demo`, Rust SDK) whose BFS
//! fills the visualization. Nothing opens on screen:
//! * the GUI is drawn offscreen with egui_kittest + wgpu into PNGs;
//! * the TUI is drawn into ratatui's `TestBackend` and written as SVG ([`svg`]).
//!
//! Run it through `cargo xtask screenshots`, which builds both binaries first.

mod maze;
mod svg;
mod world;

use adv_app::{AppCore, Command, InputKindKey, ProgressStatus};
use adv_core::PuzzleId;
use adv_gui::{AdvApp, AuthStatus};
use adv_tui::{Action, App, TuiOptions, View, apply_effects, draw, new_app, update};
use egui_kittest::Harness;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use world::{TODAY, YEAR};

fn day() -> PuzzleId {
    PuzzleId::aoc(YEAR, TODAY)
}

/// Whether the latest `real` (or sample) run of part 1 has finished.
fn finished(core: &AppCore, real: bool) -> bool {
    core.with_session(&day(), |s| {
        s.runs_for(1).any(|r| (r.key.input == InputKindKey::Real) == real && !r.running && r.outcome.is_some())
    })
    .unwrap_or(false)
}

fn lb_loaded(core: &AppCore) -> bool {
    let v = core.leaderboards(YEAR);
    v.status == ProgressStatus::Known && !v.boards.is_empty() && v.boards.iter().all(|b| b.data.is_some())
}

fn deadline(secs: u64, what: &str) -> impl FnMut() {
    let end = Instant::now() + Duration::from_secs(secs);
    let what = what.to_string();
    move || {
        if Instant::now() > end {
            panic!("timed out waiting for {what}");
        }
        std::thread::sleep(Duration::from_millis(30));
    }
}

/// The harness wraps the UI in an 8-point outer margin; the window size is enlarged by it and the
/// margin is cut off here, so the image is exactly the app.
const MARGIN: f32 = 8.0;
const PPP: f32 = 1.0;
/// Where in the real run's timeline the GUI shot is taken (fraction of its frames).
const FRAME_AT: f64 = 0.7;

fn save_png(img: image::RgbaImage, path: &Path) -> anyhow::Result<()> {
    let m = (MARGIN * PPP).round() as u32;
    let img = image::imageops::crop_imm(&img, m, m, img.width() - 2 * m, img.height() - 2 * m).to_image();
    img.save(path)?;
    println!("[ ok ] {}", path.display());
    Ok(())
}

fn gui(out: &Path, demo: &Path) -> anyhow::Result<()> {
    let tmp = tempfile::tempdir()?;
    let project = world::project(tmp.path(), demo)?;
    let mut app = AdvApp::with_core(world::start(&project)?);
    app.set_dark(true);
    app.set_auth_status(AuthStatus::LoggedIn(Some("Robin".into())));
    app.open(day());
    let mut h = Harness::builder()
        .with_size([1600.0 + 2.0 * MARGIN, 900.0 + 2.0 * MARGIN])
        .with_pixels_per_point(PPP)
        // A lint for UI tests (unnamed combo boxes); not what these images are about.
        .with_accessibility_check(false)
        .with_context_setup(adv_gui::install_symbol_fallback)
        .wgpu()
        .build_ui_state(|ui, app: &mut AdvApp| app.show(ui), app);
    let mut tick = deadline(60, "the GUI sample run");
    while !finished(h.state().core().unwrap(), false) {
        h.step();
        tick();
    }
    h.state().core().unwrap().send(Command::RunReal { part: day().part(1), solution: None });
    let mut tick = deadline(60, "the GUI real run");
    while !finished(h.state().core().unwrap(), true) {
        h.step();
        tick();
    }
    h.run_steps(5);
    // Scrub to a frame where the search is well under way (frontier and explored cells).
    let frames = h
        .state()
        .core()
        .unwrap()
        .with_session(&day(), |s| {
            s.runs_for(1).find(|r| r.key.input == InputKindKey::Real).map(|r| r.timeline.len()).unwrap_or(0)
        })
        .unwrap_or(0);
    {
        use egui_kittest::kittest::Queryable;
        h.get_by_role(egui::accesskit::Role::Slider).set_value_accesskit((frames as f64 * FRAME_AT).floor());
    }
    h.run_steps(20);
    save_png(h.render().map_err(anyhow::Error::msg)?, &out.join("gui.png"))?;

    h.state_mut().open_leaderboards();
    let mut tick = deadline(30, "the GUI leaderboards");
    while !lb_loaded(h.state().core().unwrap()) {
        h.step();
        tick();
    }
    h.run_steps(20);
    // Just the window, with a little of the app around it.
    let rect = {
        use egui_kittest::kittest::Queryable;
        h.query_all_by_role(egui::accesskit::Role::Window).map(|n| n.rect()).reduce(|a, b| a.union(b))
    };
    let img = h.render().map_err(anyhow::Error::msg)?;
    match rect {
        Some(r) => {
            let r = r.expand(12.0);
            let (x0, y0) = ((r.min.x.max(0.0) * PPP) as u32, (r.min.y.max(0.0) * PPP) as u32);
            let (x1, y1) = (((r.max.x * PPP) as u32).min(img.width()), ((r.max.y * PPP) as u32).min(img.height()));
            let crop = image::imageops::crop_imm(&img, x0, y0, x1 - x0, y1 - y0).to_image();
            crop.save(out.join("gui-leaderboard.png"))?;
            println!("[ ok ] {}", out.join("gui-leaderboard.png").display());
        }
        None => save_png(img, &out.join("gui-leaderboard.png"))?,
    }
    Ok(())
}

/// One iteration of the TUI's event loop, minus the terminal.
fn step(app: &mut App, core: &AppCore) {
    apply_effects(app, core);
    for ev in core.drain_events() {
        app.on_event(ev);
    }
    app.sync(core);
    update(app, Action::Tick(Instant::now()));
}

fn tui_svg(app: &mut App, core: &AppCore, (w, h): (u16, u16), path: &Path) -> anyhow::Result<()> {
    let mut term = Terminal::new(TestBackend::new(w, h))?;
    term.draw(|f| draw(f, app, core))?;
    std::fs::write(path, svg::render(term.backend().buffer(), "adv — terminal UI"))?;
    println!("[ ok ] {}", path.display());
    Ok(())
}

fn tui(out: &Path, demo: &Path) -> anyhow::Result<()> {
    let tmp = tempfile::tempdir()?;
    let project = world::project(tmp.path(), demo)?;
    let core = world::start(&project)?;
    let mut app = new_app(&core, &TuiOptions { open: Some(day()) });
    let mut tick = deadline(60, "the TUI sample run");
    while !finished(&core, false) {
        step(&mut app, &core);
        tick();
    }
    update(&mut app, Action::RunReal);
    let mut tick = deadline(60, "the TUI real run");
    while !finished(&core, true) {
        step(&mut app, &core);
        tick();
    }
    for _ in 0..5 {
        step(&mut app, &core);
    }
    update(&mut app, Action::FocusPane);
    update(&mut app, Action::SetView(View::Output));
    step(&mut app, &core);
    // The status line would still say "running part 1 on the real input…".
    app.status = None;
    tui_svg(&mut app, &core, (132, 36), &out.join("tui.svg"))?;

    update(&mut app, Action::SetView(View::Description));
    step(&mut app, &core);
    app.status = None;
    tui_svg(&mut app, &core, (132, 36), &out.join("tui-description.svg"))?;

    update(&mut app, Action::Leaderboards);
    let mut tick = deadline(30, "the TUI leaderboards");
    let shown = |app: &App| {
        app.leaderboards
            .as_ref()
            .is_some_and(|v| v.listed && !v.boards.is_empty() && v.boards.iter().all(|b| b.data.is_some()))
    };
    while !shown(&app) {
        step(&mut app, &core);
        tick();
    }
    app.status = None;
    tui_svg(&mut app, &core, (100, 26), &out.join("tui-leaderboard.svg"))?;
    Ok(())
}

fn main() -> anyhow::Result<()> {
    let out = PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| "docs/images".into()));
    std::fs::create_dir_all(&out)?;
    let demo = std::env::current_exe()?.with_file_name(format!("adv-screens-demo{}", std::env::consts::EXE_SUFFIX));
    if !demo.is_file() {
        anyhow::bail!("{} is missing: build it first (cargo build -p adv-screens --bins)", demo.display());
    }
    tui(&out, &demo)?;
    gui(&out, &demo)?;
    Ok(())
}
