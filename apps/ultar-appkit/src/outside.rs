//! What the running app asks others for: the launcher for a sheet the person chooses or a place for
//! a file, the camera service for pictures while a code is read. The window's loop calls
//! [`Outside::turn`]; nothing here waits: files are read and written and pictures looked at on
//! threads of their own.

use crate::import;
use crate::run::{App, Note};
use crate::scan::{Scanner, Seen};
use crate::window::{self, Built};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver};
use std::time::Duration;
use ultar_bus::messages::camera::Prepare;
use ultar_bus::messages::sysdialog::CALL_TIMEOUT_MS;
use ultar_bus::{Client, ClientOptions};
use ultar_pick::{Kept, Picked, Picker, Purpose};
use ultar_ui::ui::{Ui, UiError};

/// Largest sheet read.
const MAX_SHEET: u64 = 32 * 1024 * 1024;

/// A sheet that was read: the file's name and what is in it.
type Sheet = (String, Option<Vec<Vec<String>>>);

/// What the person is choosing a file for.
enum Choosing {
    /// A sheet for this table.
    Sheet(String),
    /// A place for these bytes.
    Save(Vec<u8>),
}

/// The app's ways out.
pub struct Outside {
    app_id: String,
    bus: Option<PathBuf>,
    camera: Option<PathBuf>,
    picker: Picker,
    choosing: Option<Choosing>,
    /// The sheet that is being read, and the table it is for.
    reading: Option<(String, Receiver<Sheet>)>,
    /// The file that is being written.
    writing: Option<Receiver<Note>>,
    scanner: Option<Scanner>,
}

impl Outside {
    /// The ways of the app `app_id`: the socket of the bus and of the camera service, where the
    /// launcher gave the app one.
    pub fn new(app_id: &str, bus: Option<PathBuf>, camera: Option<PathBuf>) -> Outside {
        Outside {
            app_id: app_id.to_owned(),
            picker: Picker::connect(bus.as_deref(), app_id),
            bus,
            camera,
            choosing: None,
            reading: None,
            writing: None,
            scanner: None,
        }
    }

    /// Tells the app what it may offer.
    pub fn offer(&self, app: &mut App) {
        app.intake.files = self.picker.available();
        app.intake.camera = self.camera.is_some();
    }

    /// Whether the camera's pictures are shown: the window looks more often then.
    pub fn watching(&self) -> bool {
        self.scanner.is_some()
    }

    /// Asks for what the app wants, hands over what came and shows the camera's picture. `true`:
    /// the window has to be built again.
    pub fn turn(&mut self, app: &mut App, ui: &mut Ui, built: &Built) -> Result<bool, UiError> {
        self.choose(app);
        self.chosen();
        let read = self.read(app);
        let written = self.written(app);
        Ok(self.camera(app, ui, built)? || read || written)
    }

    /// Opens the Files window for what the app wants; one choice at a time.
    fn choose(&mut self, app: &mut App) {
        let sheet = app.intake.sheet.take();
        let save = app.intake.save.take();
        if self.choosing.is_some() {
            return;
        }
        if let Some((name, bytes)) = save {
            self.choosing = Some(Choosing::Save(bytes));
            let start = ultar_pick::save_start(&name);
            self.picker.ask_answered(Purpose::Save, start);
        } else if let Some(table) = sheet {
            self.choosing = Some(Choosing::Sheet(table));
            self.picker.ask_answered(Purpose::File, String::new());
        }
    }

    /// The person chose; without a choice the button stays and nothing is said.
    fn chosen(&mut self) {
        let Some(picked) = self.picker.take() else {
            return;
        };
        match (self.choosing.take(), picked) {
            (Some(Choosing::Sheet(table)), Picked::Open(file, name)) => {
                self.reading = Some((table, read(file, name)));
            }
            (Some(Choosing::Save(bytes)), Picked::Save(file, name)) => {
                self.writing = Some(write(file, name, bytes));
            }
            _ => {}
        }
    }

    fn read(&mut self, app: &mut App) -> bool {
        let came = |(_, r): &(String, Receiver<Sheet>)| r.try_recv().ok();
        let Some((file, grid)) = self.reading.as_ref().and_then(came) else {
            return false;
        };
        if let Some((table, _)) = self.reading.take() {
            app.sheet_read(&table, &file, grid.as_deref());
        }
        true
    }

    fn written(&mut self, app: &mut App) -> bool {
        let Some(note) = self.writing.as_ref().and_then(|w| w.try_recv().ok()) else {
            return false;
        };
        self.writing = None;
        app.note = Some(note);
        true
    }

    fn camera(&mut self, app: &mut App, ui: &mut Ui, built: &Built) -> Result<bool, UiError> {
        if app.intake.scan.is_none() {
            // the camera is let go
            self.scanner = None;
            return Ok(false);
        }
        if self.scanner.is_none() {
            let prepare = self.prepare();
            self.scanner = Some(Scanner::start(self.camera.as_deref(), prepare));
        }
        let seen = self.scanner.as_ref().map(Scanner::take).unwrap_or_default();
        for seen in seen {
            match seen {
                Seen::Shot(shot) => window::show(ui, built, &shot)?,
                Seen::Code(code) => app.code_read(&code),
                Seen::Fault(why) => app.camera_failed(why),
            }
        }
        if app.intake.scan.is_none() {
            self.scanner = None;
        }
        Ok(self.scanner.is_none())
    }

    /// Wakes the camera service; the first time it asks the person whether this app may see
    /// pictures, so the answer may take as long as the system dialog waits.
    fn prepare(&self) -> impl FnOnce() + Send + 'static {
        let (bus, app_id) = (self.bus.clone(), self.app_id.clone());
        move || {
            let Some(bus) = bus else { return };
            if let Ok(client) = Client::connect(&bus, ClientOptions::named(&app_id)) {
                let wait = Duration::from_millis(CALL_TIMEOUT_MS + 1_000);
                // a refusal is told by the camera's socket
                let _ = client.call(&Prepare {}, wait);
                client.close();
            }
        }
    }
}

/// Reads the chosen file beside the window.
fn read(file: Kept, name: String) -> Receiver<Sheet> {
    let (tell, reading) = channel();
    let work = move || {
        let bytes = ultar_pick::read_bounded(&mut file.file(), MAX_SHEET);
        let bytes = bytes.ok().flatten();
        let book = bytes.and_then(|b| import::book_from(&b, &name));
        let grid = book.and_then(|b| import::grid_of(&b));
        let _ = tell.send((name, grid));
    };
    let _ = std::thread::Builder::new().name("sheet".into()).spawn(work);
    reading
}

/// Writes into the new file at the chosen place, whole or not at all, beside the window.
fn write(mut file: Kept, name: String, bytes: Vec<u8>) -> Receiver<Note> {
    let (tell, writing) = channel();
    let work = move || {
        let note = match file.save(&bytes) {
            Ok(()) => Note::Written(name),
            Err(_) => {
                file.discard();
                Note::Failed
            }
        };
        let _ = tell.send(note);
    };
    let _ = std::thread::Builder::new().name("paper".into()).spawn(work);
    writing
}
