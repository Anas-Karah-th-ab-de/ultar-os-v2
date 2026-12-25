//! A photo is named by the person's clock: the zone the app launcher hands over
//! (`ULTAR_ZONE`). One test alone in its process, because it sets the environment.
#![allow(clippy::unwrap_used)]

use std::time::Instant;
use ultar_camera::app::{CameraApp, Notice, Opener};
use ultar_camera::frame::Frame;
use ultar_camera::source::Source;
use ultar_camera::store::Places;
use ultar_i18n::Lang;
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::{InputMode, ThemeKind};
use ultar_ui::ui::Ui;
use ultar_ui::Size;

/// One picture, then nothing.
struct Once(Option<Vec<u8>>);

impl Source for Once {
    fn take(&mut self) -> Option<Vec<u8>> {
        self.0.take()
    }
}

#[test]
fn a_photo_is_named_by_the_clock_of_the_person() {
    std::env::set_var("ULTAR_ZONE", "Asia/Damascus");
    let dir = std::env::temp_dir().join(format!("ultar-camera-zone-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("media-pictures")).unwrap();
    let ui = Ui::new(
        PaintEnv::new(Lang::En, ThemeKind::Dark),
        InputMode::Pointer,
        Size::new(900.0, 600.0),
        ultar_camera::i18n::translator(Lang::En),
    )
    .unwrap();
    let grey = Frame::new(64, 48, vec![90; 64 * 48 * 3]).unwrap();
    let jpeg = grey.to_jpeg(90, false).unwrap();
    let opener: Opener =
        Box::new(move |_| Ok(Box::new(Once(Some(jpeg.clone()))) as Box<dyn Source>));
    let mut app = CameraApp::new(ui, opener, Places::in_areas(&dir)).unwrap();
    app.poll(Instant::now()).unwrap();
    // 22:30:00 UTC on 2 December: past midnight in Damascus (UTC+3)
    app.shoot(1_796_250_600, Instant::now()).unwrap();
    assert_eq!(
        app.notice(),
        &Notice::Saved("Foto_2026-12-03_01-30-00.jpg".into())
    );
    std::fs::remove_dir_all(dir).unwrap();
}
