//! Uses identical inputs and rendering paths for both authored screens.

use oxiview_style::{AppearanceMode, linear::LinearPalette};
use oxiview_window::Scheduler;
use snake::{
    application::{Action, Config, Counters, SnakeApp, screen},
    game::Difficulty,
    replay,
};
use std::{
    error::Error,
    fs,
    path::Path,
    sync::{Arc, atomic::Ordering},
};

#[test]
fn both_screens_recolor_retained_chrome_and_keep_board_geometry() -> Result<(), Box<dyn Error>> {
    for screen in [screen, snake_oxi::screen] {
        let counters = Arc::new(Counters::default());
        let mut app = SnakeApp::with_screen(Config::default(), Arc::clone(&counters), screen)?;
        let board = app.ui().slots.board.get().ok_or("missing board")?;
        let [overlay_branch] = app.tree().children(board)? else {
            return Err("missing overlay branch".into());
        };
        let [menu] = app.tree().children(*overlay_branch)? else {
            return Err("missing ready menu".into());
        };
        let [backdrop, _] = app.tree().children(*menu)? else {
            return Err("missing menu backdrop and content".into());
        };
        let (menu, backdrop) = (*menu, *backdrop);
        let action_bounds = app.control_bounds(Action::Primary)?;
        let restart = app
            .ui()
            .slots
            .button(Action::NewGame)
            .get()
            .ok_or("missing restart")?;
        let pace = app
            .ui()
            .slots
            .button(Action::Difficulty(Difficulty::Classic))
            .get()
            .ok_or("missing pace control")?;
        let artwork = app.tree().style(board)?.clone();
        let bounds = app.board_bounds()?;
        let light = LinearPalette::light();
        let dark = LinearPalette::dark();
        assert_eq!(app.tree().bounds(backdrop)?, app.tree().bounds(menu)?);
        assert!(!app.tree().style(backdrop)?.hit_test);
        assert_eq!(app.tree().style(backdrop)?.background, light.elevated);
        assert_eq!(
            app.tree().style(backdrop)?.border_color,
            light.border_subtle
        );
        assert_eq!(app.tree().style(restart)?.background, light.elevated);
        assert_eq!(app.tree().style(pace)?.background, light.accent_container);

        app.tree_mut().set_appearance_mode(AppearanceMode::Dark)?;
        app.flush_screen(&mut Scheduler::default())?;
        assert_eq!(app.tree().style(backdrop)?.background, dark.elevated);
        assert_eq!(app.tree().style(backdrop)?.border_color, dark.border_subtle);
        assert_eq!(app.control_bounds(Action::Primary)?, action_bounds);
        assert_eq!(app.tree().style(restart)?.background, dark.elevated);
        assert_eq!(app.tree().style(restart)?.border_color, dark.border_subtle);
        assert_eq!(app.tree().style(pace)?.background, dark.accent_container);
        assert_eq!(app.tree().style(board)?, &artwork);
        assert_eq!(app.board_bounds()?, bounds);
        assert_eq!(counters.screen_mounts.load(Ordering::SeqCst), 1);
        assert_eq!(counters.overlay_mounts.load(Ordering::SeqCst), 1);
    }
    Ok(())
}

#[test]
fn replay_matches_every_image_and_counter() -> Result<(), Box<dyn Error>> {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/xtask")
        .join(format!("snake-oxi-parity-{}", std::process::id()));
    let config = Config::default();
    let original = replay::run(config, &directory.join("rust"))?;
    let mut authored = replay::run_with_screen(config, &directory.join("oxi"), snake_oxi::screen)?;
    assert_eq!(original.images.len(), 6);
    assert_eq!(authored.images.len(), original.images.len());
    for (expected, actual) in original.images.iter().zip(&mut authored.images) {
        assert_eq!(
            Path::new(&expected.path).file_name(),
            Path::new(&actual.path).file_name()
        );
        assert!(
            fs::read(&expected.path)? == fs::read(&actual.path)?,
            "different rendered images at {} and {}",
            expected.path,
            actual.path
        );
        // Each executable keeps its own artifact directory.
        actual.path.clone_from(&expected.path);
    }
    assert_eq!(authored, original);
    fs::remove_dir_all(directory)?;
    Ok(())
}
