//! One turn of a window's loop: what the person did, background work, and items dragged between
//! windows of Files ([`crate::carry`]). The program and the test with two real windows
//! (`tools/files-e2e`) run the same.

use crate::{carry, App};
use std::cell::RefCell;
use std::fmt;
use std::time::Duration;
use ultar_surface::client::ClientError;
use ultar_surface::ui::drag::DragInput;
use ultar_surface::ui::UiWindow;
use ultar_ui::ui::UiError;

/// Why a window cannot go on.
#[derive(Debug)]
pub enum Fault {
    /// The compositor is gone or refused something.
    Window(ClientError),
    /// The widget tree.
    Tree(UiError),
}

impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Fault::Window(e) => e.fmt(f),
            Fault::Tree(e) => e.fmt(f),
        }
    }
}

impl From<ClientError> for Fault {
    fn from(e: ClientError) -> Fault {
        Fault::Window(e)
    }
}

impl From<UiError> for Fault {
    fn from(e: UiError) -> Fault {
        Fault::Tree(e)
    }
}

/// Runs `f` with the app while the window's tree is the app's own. Between two turns the window
/// holds the app's tree. The window is not borrowed meanwhile: what the app opens asks it for an
/// activation token ([`crate::service::front::Fronted`]).
pub fn with_app<T>(window: &RefCell<UiWindow>, app: &mut App, f: impl FnOnce(&mut App) -> T) -> T {
    std::mem::swap(window.borrow_mut().ui_mut(), &mut app.ui);
    let result = f(app);
    std::mem::swap(window.borrow_mut().ui_mut(), &mut app.ui);
    result
}

/// Waits at most `wait` for something to happen and does it; `false`: the window is closed.
pub fn turn(window: &RefCell<UiWindow>, app: &mut App, wait: Duration) -> Result<bool, Fault> {
    let mut front = window.borrow_mut();
    let size = front.ui_mut().size();
    let actions = front.dispatch(Some(wait))?;
    if front.window().close_requested() || app.is_done() {
        // a picker closed without a choice answers "cancelled"; one that answered is done
        app.closed();
        return Ok(false);
    }
    let keys = front.take_unhandled_keys();
    let key_input = front.last_input_was_key();
    drop(front);
    with_app(window, app, |app| {
        // what was pressed belongs to the window as it was drawn: before it is built anew
        app.actions(actions, key_input)?;
        if app.ui.size() != size {
            app.rebuild()?;
        }
        app.keys(keys)?;
        app.poll()
    })?;
    drags(window, app)?;
    for text in app.take_copied() {
        window.borrow_mut().offer_text(text)?;
    }
    window.borrow_mut().draw()?;
    Ok(true)
}

/// What is dragged out of this window goes on as a drag of the compositor; what is dragged over
/// it is answered.
fn drags(window: &RefCell<UiWindow>, app: &mut App) -> Result<(), Fault> {
    if let Some(items) = with_app(window, app, App::dragged_out) {
        let items = vec![(carry::ITEMS.to_owned(), items)];
        let over = window.borrow_mut().start_drag(items)?;
        with_app(window, app, |app| app.actions(over, false))?;
    }
    let inputs = window.borrow_mut().take_drag_events();
    for input in inputs {
        match input {
            DragInput::Over {
                pos,
                mimes,
                own_app,
            } => {
                let takes = with_app(window, app, |app| app.drag_over(pos, &mimes, own_app));
                window.borrow_mut().accept_drag(takes)?;
            }
            DragInput::Dropped {
                pos,
                mimes,
                own_app,
            } => {
                if with_app(window, app, |app| app.drag_landed(pos, &mimes, own_app)) {
                    window.borrow_mut().read_drop(carry::ITEMS)?;
                }
            }
            DragInput::Data(items) => {
                with_app(window, app, |app| app.drag_data(items.as_deref()))?;
            }
            DragInput::Gone => with_app(window, app, App::drag_gone),
            DragInput::Ended(taken) => app.drag_ended(taken),
            DragInput::Taken(_) => {}
        }
    }
    Ok(())
}
