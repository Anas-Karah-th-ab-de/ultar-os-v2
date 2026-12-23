//! `zwp_text_input_v3`: the app says when one of its text fields has the keyboard and of what
//! kind it is; the compositor then shows its on-screen keyboard (as for the system's own
//! apps), and what is typed there – or put together with the compose key – reaches the field as
//! `commit_string`. Until 23.12.2026 no app from another system got the on-screen keyboard or its
//! text. Hardware keys stay keys (`wl_keyboard`).
//!
//! The text around the cursor, which apps offer for suggestions, is not passed on.

use crate::limits::MAX_INPUT_OBJECTS;
use crate::state::State;
use ultar_surface::proto::{Request, SurfaceId};
use wayland_protocols::wp::text_input::zv3::server::{
    zwp_text_input_manager_v3,
    zwp_text_input_manager_v3::ZwpTextInputManagerV3,
    zwp_text_input_v3,
    zwp_text_input_v3::{ContentHint, ContentPurpose, ZwpTextInputV3},
};
use wayland_server::backend::ClientId;
use wayland_server::protocol::wl_surface::WlSurface;
use wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource, WEnum,
};

/// Longest text of one `commit_string` (a Wayland message holds 4 KiB).
const MAX_COMMIT: usize = 3800;

/// Kinds of field as the compositor numbers them (`ultar-ime` `Purpose::code`).
mod kind {
    pub const TEXT: u8 = 0;
    pub const MULTILINE: u8 = 1;
    pub const PASSWORD: u8 = 2;
    pub const PIN: u8 = 3;
    pub const PHONE: u8 = 4;
    pub const NUMBER: u8 = 5;
    pub const EMAIL: u8 = 6;
    pub const URL: u8 = 7;
}

/// One text input object.
struct Input {
    res: ZwpTextInputV3,
    /// Asked for since the last commit.
    wants: Option<bool>,
    /// Kind said since the last commit.
    says: Option<u8>,
    /// In effect.
    enabled: bool,
    kind: u8,
    /// Commits so far: the serial of `done`.
    commits: u32,
}

/// The text inputs of the app.
#[derive(Default)]
pub struct TextInputs {
    list: Vec<Input>,
    /// The window the compositor was told a field of, and its kind.
    told: Option<(SurfaceId, u8)>,
}

fn kind_of(hint: WEnum<ContentHint>, purpose: WEnum<ContentPurpose>) -> u8 {
    let hint = match hint {
        WEnum::Value(h) => h,
        WEnum::Unknown(_) => ContentHint::empty(),
    };
    let secret = hint.intersects(ContentHint::HiddenText | ContentHint::SensitiveData);
    match purpose {
        WEnum::Value(ContentPurpose::Pin) => kind::PIN,
        WEnum::Value(ContentPurpose::Password) => kind::PASSWORD,
        // whatever else it says: a secret is nothing to learn from
        _ if secret => kind::PASSWORD,
        WEnum::Value(ContentPurpose::Digits | ContentPurpose::Number) => kind::NUMBER,
        WEnum::Value(ContentPurpose::Phone) => kind::PHONE,
        WEnum::Value(ContentPurpose::Email) => kind::EMAIL,
        WEnum::Value(ContentPurpose::Url) => kind::URL,
        _ if hint.contains(ContentHint::Multiline) => kind::MULTILINE,
        _ => kind::TEXT,
    }
}

impl GlobalDispatch<ZwpTextInputManagerV3, ()> for State {
    fn bind(
        _: &mut State,
        _: &DisplayHandle,
        _: &Client,
        resource: New<ZwpTextInputManagerV3>,
        _: &(),
        data_init: &mut DataInit<'_, State>,
    ) {
        data_init.init(resource, ());
    }
}

impl Dispatch<ZwpTextInputManagerV3, ()> for State {
    fn request(
        state: &mut State,
        client: &Client,
        _: &ZwpTextInputManagerV3,
        request: zwp_text_input_manager_v3::Request,
        _: &(),
        _: &DisplayHandle,
        data_init: &mut DataInit<'_, State>,
    ) {
        let zwp_text_input_manager_v3::Request::GetTextInput { id, .. } = request else {
            return;
        };
        if state.texts.list.len() >= MAX_INPUT_OBJECTS {
            let why = "too many text inputs";
            crate::state::refuse(&state.dh, client, crate::state::NO_MEMORY, why);
            return;
        }
        let res = data_init.init(id, ());
        if let Some(wl) = focused(state).filter(|wl| same_client(&res, wl)) {
            res.enter(&wl);
        }
        state.texts.list.push(Input {
            res,
            wants: None,
            says: None,
            enabled: false,
            kind: kind::TEXT,
            commits: 0,
        });
    }
}

impl Dispatch<ZwpTextInputV3, ()> for State {
    fn request(
        state: &mut State,
        _: &Client,
        res: &ZwpTextInputV3,
        request: zwp_text_input_v3::Request,
        _: &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, State>,
    ) {
        let on = focused(state).is_some_and(|wl| same_client(res, &wl));
        let Some(input) = state.texts.list.iter_mut().find(|i| &i.res == res) else {
            return;
        };
        match request {
            zwp_text_input_v3::Request::Enable => {
                input.wants = Some(true);
                input.says = Some(kind::TEXT);
            }
            zwp_text_input_v3::Request::Disable => input.wants = Some(false),
            zwp_text_input_v3::Request::SetContentType { hint, purpose } => {
                input.says = Some(kind_of(hint, purpose));
            }
            zwp_text_input_v3::Request::Commit => {
                input.commits = input.commits.wrapping_add(1);
                if let Some(kind) = input.says.take() {
                    input.kind = kind;
                }
                if let Some(wants) = input.wants.take() {
                    // without the keyboard it has nothing to enable
                    input.enabled = wants && on;
                }
                tell(state);
            }
            _ => {}
        }
    }

    fn destroyed(state: &mut State, _: ClientId, res: &ZwpTextInputV3, _: &()) {
        state.texts.list.retain(|i| &i.res != res);
        tell(state);
    }
}

fn same_client(a: &impl Resource, b: &impl Resource) -> bool {
    a.client().map(|c| c.id()) == b.client().map(|c| c.id())
}

/// The surface with the keyboard.
fn focused(state: &State) -> Option<WlSurface> {
    let id = state.seat.key_focus.as_ref()?;
    state.objects.surfaces.get(id).map(|s| s.wl.clone())
}

/// The compositor learns the field that has the keyboard, or that there is none.
fn tell(state: &mut State) {
    // a popup borrows the keyboard: for the compositor the window has it
    let window = state.seat.window_focus.as_ref();
    let native = window
        .and_then(|id| state.objects.surfaces.get(id))
        .and_then(|s| s.native());
    let kind = state.texts.list.iter().find(|i| i.enabled).map(|i| i.kind);
    let now = native.zip(kind);
    let before = state.texts.told;
    if now == before {
        return;
    }
    state.texts.told = now;
    // a window that is gone took its field with it: naming it would be an error
    let gone = |s: &SurfaceId| !state.objects.by_native.contains_key(s);
    let off = before
        .filter(|(s, _)| now.is_none_or(|n| n.0 != *s) && !gone(s))
        .map(|(surface, _)| (surface, false, kind::TEXT));
    let on = now.map(|(surface, kind)| (surface, true, kind));
    for (surface, enabled, purpose) in off.into_iter().chain(on) {
        let r = state.native.client.send(&Request::TextInput {
            surface,
            enabled,
            purpose,
        });
        state.native_result(r);
    }
}

/// The keyboard leaves `wl`: its fields are off until the app enables one again.
pub fn leave(state: &mut State, wl: &WlSurface) {
    for i in state
        .texts
        .list
        .iter_mut()
        .filter(|i| same_client(&i.res, wl))
    {
        i.res.leave(wl);
        i.enabled = false;
    }
    tell(state);
}

/// The keyboard is on `wl`.
pub fn enter(state: &mut State, wl: &WlSurface) {
    for i in state.texts.list.iter().filter(|i| same_client(&i.res, wl)) {
        i.res.enter(wl);
    }
}

/// The surface with the keyboard is gone without a `leave`.
pub fn lost(state: &mut State) {
    if state.seat.key_focus.is_none() {
        state.texts.list.iter_mut().for_each(|i| i.enabled = false);
        tell(state);
    }
}

/// Text from the on-screen keyboard or the compose key.
pub fn text(state: &State, text: &str) {
    let Some(input) = state.texts.list.iter().find(|i| i.enabled) else {
        return;
    };
    let mut rest = text;
    while !rest.is_empty() {
        let mut end = rest.len().min(MAX_COMMIT);
        while !rest.is_char_boundary(end) {
            end -= 1;
        }
        let (now, later) = rest.split_at(end);
        input.res.commit_string(Some(now.replace('\0', "")));
        input.res.done(input.commits);
        rest = later;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_secret_field_is_never_plain_text() {
        let v = |h, p| kind_of(WEnum::Value(h), WEnum::Value(p));
        let none = ContentHint::empty();
        assert_eq!(v(none, ContentPurpose::Normal), kind::TEXT);
        assert_eq!(v(none, ContentPurpose::Password), kind::PASSWORD);
        assert_eq!(
            v(ContentHint::HiddenText, ContentPurpose::Normal),
            kind::PASSWORD
        );
        assert_eq!(
            v(ContentHint::SensitiveData, ContentPurpose::Url),
            kind::PASSWORD
        );
        assert_eq!(v(ContentHint::HiddenText, ContentPurpose::Pin), kind::PIN);
        assert_eq!(
            v(ContentHint::Multiline, ContentPurpose::Normal),
            kind::MULTILINE
        );
        assert_eq!(kind_of(WEnum::Unknown(1), WEnum::Unknown(99)), kind::TEXT);
    }
}
