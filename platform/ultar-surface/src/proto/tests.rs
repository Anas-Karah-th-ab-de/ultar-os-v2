use super::*;
use crate::wire::HEADER;

fn mimes() -> Vec<String> {
    vec!["text/plain;charset=utf-8".into(), "image/png".into()]
}

#[rustfmt::skip] // one request per line reads like a table
fn sample_requests() -> Vec<Request> {
    let s = SurfaceId(3);
    vec![
        Request::Hello { version: 1, app_id: "org.ultar.files".into(), shared_memory: true },
        Request::CreateSurface { surface: s, role: Role::Toplevel },
        Request::CreateSurface { surface: s, role: Role::Popup { parent: SurfaceId(1), x: -4, y: 9 } },
        Request::CreateSurface { surface: s, role: Role::Panel { edge: Edge::End, size: 56 } },
        Request::CreateSurface { surface: s, role: Role::InputPanel },
        Request::CreateSurface { surface: s, role: Role::Lock },
        Request::CreateSurface { surface: s, role: Role::Background },
        Request::CreateSurface { surface: s, role: Role::Overlay },
        Request::DestroySurface { surface: s },
        Request::SetTitle { surface: s, title: "الملفات – Files".into() },
        Request::SetSizeLimits { surface: s, min: (100, 50), max: (0, 0) },
        Request::CreateShmBuffer { buffer: BufferId(1), width: 2, height: 3, stride: 8, format: PixelFormat::Argb8888 },
        Request::CreateInlineBuffer { buffer: BufferId(2), width: 2, height: 3, format: PixelFormat::Xrgb8888 },
        Request::WritePixels { buffer: BufferId(2), rect: Rect::new(0, 1, 1, 1), data: vec![1, 2, 3, 4] },
        Request::DestroyBuffer { buffer: BufferId(2) },
        Request::Attach { surface: s, buffer: BufferId(1) },
        Request::Damage { surface: s, rects: vec![Rect::new(0, 0, 2, 3), Rect::new(1, 1, 1, 1)] },
        Request::Commit { surface: s, configure: 9 },
        Request::Frame { surface: s },
        Request::SetState { surface: s, state: WindowState::Maximized },
        Request::SetState { surface: s, state: WindowState::Minimized },
        Request::Move { surface: s, serial: 5 },
        Request::Resize { surface: s, serial: 5, edges: ResizeEdges(ResizeEdges::TOP) },
        Request::Pong { serial: 77 },
        Request::SetSelection { serial: 1, mimes: mimes() },
        Request::ReadSelection { serial: 2, mime: "text/plain".into() },
        Request::SendData { transfer: TransferId(4), data: vec![0; 10], last: true },
        Request::StartDrag { serial: 3, mimes: mimes() },
        Request::ReadDrop { mime: "image/png".into() },
        Request::TextInput { surface: s, enabled: true, purpose: 2 },
        Request::ImeKey { key: ImeKey::Backspace },
        Request::ImeCommit { text: "سلام\n".into() },
        Request::Capture { output: OutputId(0) },
        Request::Unlock { surface: s },
        Request::RequestActivation { serial: 4 },
        Request::Activate { surface: s, token: u64::MAX - 3 },
        Request::ListWindows,
        Request::ShellFocus { surface: s },
        Request::ShellFocus { surface: SurfaceId(0) },
        Request::SetPanelHidden { surface: s, hidden: true },
        Request::PickerFrame { surface: s, ticket: "0123456789abcdef".into() },
        Request::WindowAction { window: 7, action: WindowAction::Activate },
        Request::WindowAction { window: 7, action: WindowAction::Minimize },
        Request::WindowAction { window: 7, action: WindowAction::ToggleMaximize },
        Request::WindowAction { window: u32::MAX, action: WindowAction::Close },
        Request::SetDisplayMode { mode: DisplayModeRequest::Extend },
        Request::SetDisplayMode { mode: DisplayModeRequest::Mirror },
        Request::SetDisplayMode { mode: DisplayModeRequest::Single(OutputId(2)) },
        Request::SetKeyboardLayout { index: 1 },
        Request::SetKeyboardLayouts { names: vec!["ar".into(), "de".into()] },
        Request::WindowThumbnail { window: 7, max_width: 448, max_height: 288 },
        Request::WindowThumbnail { window: 1, max_width: MAX_THUMBNAIL_SIDE, max_height: 1 },
        Request::SwitchWorkspace { index: 2 },
        Request::MoveToWorkspace { window: 7, index: ALL_WORKSPACES },
        Request::WindowToOutput { window: 7, output: OutputId(2) },
        Request::WindowBeside { window: 7, beside: 3 },
        Request::SurfaceOnOutput { surface: s, output: OutputId(2) },
        Request::WindowAction { window: 7, action: WindowAction::ToggleOnTop },
        Request::WindowAction { window: 7, action: WindowAction::Move },
        Request::WindowAction { window: 7, action: WindowAction::Resize },
        Request::CreateSurface { surface: s, role: Role::SystemDialog },
        Request::ConfigureOutputs { setup: Setup { serial: 3, arrangement: Arrangement::Single, provisional_ms: 15_000, outputs: vec![OutputSetup { output: OutputId(1), included: true, primary: true, mode: OutputMode { width: 800, height: 600, refresh_mhz: 60_000 }, scale_milli: 1000, position: (0, 0), transform: Transform::Rotate90 }] } },
        Request::ConfirmOutputs { serial: 3 },
        Request::IdentifyOutputs { numbers: vec![(OutputId(0), 1), (OutputId(1), 2)], ms: 5000 },
        Request::DetectOutputs,
    ]
}

#[rustfmt::skip] // one event per line reads like a table
fn sample_events() -> Vec<Event> {
    let s = SurfaceId(8);
    vec![
        Event::Welcome { version: 1, transport: Transport::Inline, rights: Rights::SHELL, max_buffer_bytes: 1 << 28 },
        Event::Welcome { version: 1, transport: Transport::SharedMemory, rights: Rights::NONE, max_buffer_bytes: 9 },
        Event::Output(OutputInfo { id: OutputId(1), x: 1920, y: 0, width: 3840, height: 2160, scale_milli: 2000, refresh_millihertz: 60000, primary: false, name: "HDMI-A-1".into() }),
        Event::OutputRemoved { output: OutputId(1) },
        Event::Configure(Configure { surface: s, serial: 4, width: 800, height: 600, scale_milli: 1250, state: WindowState::Fullscreen, activated: true, rtl: true }),
        Event::BufferReleased { buffer: BufferId(2) },
        Event::FrameDone { surface: s, time_ms: 16 },
        Event::PointerEnter { surface: s, x: 256, y: -256 },
        Event::PointerLeave { surface: s },
        Event::PointerMotion { surface: s, x: 1, y: 2 },
        Event::PointerButton { surface: s, button: 0x110, pressed: true, serial: 3 },
        Event::PointerAxis { surface: s, dx: 0, dy: 48 * 256 },
        Event::KeyboardFocus { surface: s, focused: false },
        Event::Key { surface: s, code: 30, state: 1, modifiers: Modifiers(Modifiers::SHIFT), character: 'ش' as u32, serial: 9 },
        Event::TouchDown { surface: s, id: 1, x: 5, y: 6, serial: 10 },
        Event::TouchMove { surface: s, id: 1, x: 7, y: 8 },
        Event::TouchUp { surface: s, id: 1 },
        Event::TouchCancel { surface: s },
        Event::Text { surface: s, text: "مرحبا".into() },
        Event::CloseRequested { surface: s },
        Event::SelectionOffer { mimes: mimes() },
        Event::SendRequest { transfer: TransferId(1), mime: "text/plain".into() },
        Event::Data { transfer: TransferId(1), data: b"abc".to_vec(), last: false },
        Event::TransferCancelled { transfer: TransferId(1) },
        Event::DropOffer { surface: s, x: 1, y: 1, mimes: mimes() },
        Event::Ping { serial: 12 },
        Event::ImeState { active: true, purpose: 1 },
        Event::CaptureData { output: OutputId(0), width: 2, height: 1, row: 0, data: vec![0; 8], last: true },
        Event::Error { code: ErrorCode::Malformed },
        Event::Error { code: ErrorCode::TooSlow },
        Event::ActivationToken { token: 0x1234_5678_9abc },
        Event::SessionLocked { locked: true },
        Event::WindowList { windows: vec![] },
        Event::WindowList {
            windows: vec![WindowEntry { id: 3, app_id: "org.ultar.test.ui".into(), title: "نافذة".into(), mapped: true, shared_memory: true }],
        },
        Event::ShellKey { code: 125, modifiers: Modifiers(Modifiers::SUPER), serial: 9 },
        Event::WindowsChanged { windows: vec![] },
        Event::WindowsChanged {
            windows: vec![ShellWindow { id: 4, app_id: "org.ultar.files".into(), title: "الملفات".into(), state: WindowState::Minimized, focused: false, unresponsive: true, output: OutputId(1), workspace: ALL_WORKSPACES, waiting: true, on_top: true, closing: true }],
        },
        Event::KeyboardLayouts { names: vec![], active: 0 },
        Event::KeyboardLayouts { names: vec!["ar".into(), "en".into()], active: 1 },
        Event::ShellFocusLost { surface: s },
        Event::WindowThumbnail { window: 3, width: 2, height: 1, data: vec![7; 8] },
        Event::WindowThumbnail { window: 3, width: 0, height: 0, data: vec![] },
        Event::Workspaces { current: 1, count: 2 },
        Event::WindowMenu { window: 7, x: -5, y: 640 },
        Event::FreeHalf { window: 7, half: (-640, 0, 640, 744) },
        Event::EdgeSwipe { edge: SwipeEdge::Bottom, held: true },
        Event::EdgeSwipe { edge: SwipeEdge::Side, held: false },
        Event::OutputDetails(Box::new(OutputDetails { id: OutputId(2), connector: "eDP-1".into(), identity: OutputIdentity { manufacturer: "BOE".into(), product: 0x0abc, serial: 0, name: String::new() }, internal: true, size_mm: (344, 194), preferred: OutputMode { width: 1920, height: 1080, refresh_mhz: 60_000 }, current: OutputMode { width: 1920, height: 1080, refresh_mhz: 60_000 }, modes: vec![OutputMode { width: 1920, height: 1080, refresh_mhz: 60_000 }], picture: PICTURE })),
        Event::OutputSetupDone { serial: 3, outcome: SetupOutcome::Refused(SetupRefusal::Busy) },
        Event::OutputSetupDone { serial: 4, outcome: SetupOutcome::RevertedTimeout },
        Event::OutputsDetected { count: 2 },
    ]
}

fn split(frame: &[u8]) -> (u16, &[u8]) {
    (u16::from_le_bytes([frame[4], frame[5]]), &frame[HEADER..])
}

const PICTURE: OutputPicture = OutputPicture {
    brightness: Some(300),
    primaries: Some([(655, 338), (307, 614), (154, 61), (320, 337)]),
    gamma_centi: 220,
    hdr_display: true,
    hdr_plane: false,
};

/// The brightness and the colours of an output.
fn picture_requests() -> Vec<Request> {
    let output = OutputId(1);
    let mut map = ColourMap {
        matrix: [65_536, -120, 0, 0, 65_536, 0, 7, 0, 60_000],
        curves: [[0; CURVE_SAMPLES]; 3],
    };
    for (i, v) in map.curves[2].iter_mut().enumerate() {
        *v = i as u16 * 257;
    }
    vec![
        Request::ConfigureBrightness {
            output,
            permille: 1000,
        },
        Request::ConfigureColour { output, map: None },
        Request::ConfigureColour {
            output,
            map: Some(Box::new(map)),
        },
    ]
}

fn input_requests() -> Vec<Request> {
    vec![
        Request::ConfigurePointer {
            speed: -4,
            natural_scroll: true,
            swap_buttons: true,
            acceleration: false,
            size: PointerSize::Larger,
            double_click_ms: 700,
        },
        Request::ConfigureKeyRepeat {
            enabled: true,
            delay_ms: 500,
            per_second: 25,
        },
        Request::ConfigureIdle(IdleTimes {
            screen_off_s: 300,
            dim_s: 120,
            lock_s: 300,
        }),
        Request::ConfigureWindows(WindowRules::default()),
        Request::ConfigureDwell { ms: 800 },
        Request::KeepAwake {
            surface: SurfaceId(3),
            on: true,
        },
        Request::ConfigureVisual {
            zoom: true,
            zoom_percent: 400,
            filter: ColourFilter::Tritanopia,
        },
        Request::VisualAlert { ms: 200 },
        Request::ConfigureKeyboard {
            switch_shortcut: SwitchShortcut::CtrlShift,
            per_window: true,
        },
    ]
}

#[test]
fn every_request_round_trips_and_truncation_fails() {
    let phone = [
        Request::SetPhoneMode { on: true },
        Request::WindowAction {
            window: 3,
            action: WindowAction::Back,
        },
    ];
    let input = input_requests().into_iter().chain(picture_requests());
    let bridge = [
        Request::BridgeSetSelection { mimes: mimes() },
        Request::ClipboardPaste { serial: 77 },
        Request::BridgeReadSelection {
            mime: "image/png".into(),
        },
    ];
    let s = SurfaceId(3);
    let shapes = CursorShape::ALL.map(|shape| Request::SetCursorShape { surface: s, shape });
    let all = sample_requests().into_iter().chain(phone).chain(input);
    for request in all.chain(bridge).chain(shapes) {
        let frame = request.encode().unwrap();
        let (op, body) = split(&frame);
        assert_eq!(Request::decode(op, body).unwrap(), request);
        if !body.is_empty() {
            assert!(
                Request::decode(op, &body[..body.len() - 1]).is_err(),
                "{request:?}"
            );
        }
        let mut longer = body.to_vec();
        longer.push(0);
        assert!(Request::decode(op, &longer).is_err());
    }
    assert!(Request::decode(0, &[]).is_err());
    assert!(Request::decode(999, &[]).is_err());
}

/// Two branches had given out 80 and 81 for four requests (24.12.2026): a program that wanted
/// the picture of a window would have kept the screen awake. Every number with a name of its own
/// stands for one request, and none is one of those written out in the decoder.
#[test]
fn each_number_stands_for_one_request() {
    let named = [
        super::shell::PICKER_FRAME,
        super::app_look::REQUEST_OPCODE,
        super::ease::REQUEST_OPCODE,
        super::clip_origin::REQUEST_OPCODE,
        super::marks::MARK_WINDOW,
        super::marks::SENSOR_MARKS,
        super::capture::CAPTURE_MASKED,
        super::front_window::REQUEST_OPCODE,
        super::drag::REQUEST_OPCODE,
        super::places::ASK_OPCODE,
        super::places::PUT_OPCODE,
        super::helper_sign::REQUEST_OPCODE,
        super::remote::CAPTURE_WINDOW,
        super::remote::VIEWER_INPUT,
        super::behaviour::KEEP_AWAKE,
        super::behaviour::CONFIGURE_DWELL,
        super::CLIPBOARD_PASTE,
        super::window_menu::WINDOW_TO_OUTPUT,
        super::beside::WINDOW_BESIDE,
        super::placed::SURFACE_ON_OUTPUT,
    ];
    let tree = super::tree_codec::FIRST_REQUEST..=super::tree_codec::LAST_REQUEST;
    let mut seen: Vec<u16> = (1..=48).chain(56..=64).chain(tree).collect();
    for number in named {
        assert!(!seen.contains(&number), "{number}");
        seen.push(number);
    }
}

#[test]
fn an_unknown_cursor_shape_is_refused() {
    let request = Request::SetCursorShape {
        surface: SurfaceId(3),
        shape: CursorShape::NotAllowed,
    };
    let frame = request.encode().unwrap();
    let (op, body) = split(&frame);
    assert_eq!((op, body), (61, &[3, 0, 0, 0, 9][..]));
    assert!(Request::decode(61, &[3, 0, 0, 0, 10]).is_err());
    assert!(Request::decode(61, &[3, 0, 0, 0, 255]).is_err());
    assert_eq!(CursorShape::default(), CursorShape::Default);
}

#[test]
fn the_pointer_configuration_accepts_the_old_and_the_new_form() {
    // The old form: speed and scroll direction only; the rest are the schema's defaults.
    let old = Request::decode(44, &[(-4i8) as u8, 1]).unwrap();
    assert_eq!(
        old,
        Request::ConfigurePointer {
            speed: -4,
            natural_scroll: true,
            swap_buttons: false,
            acceleration: true,
            size: PointerSize::Normal,
            double_click_ms: DEFAULT_DOUBLE_CLICK_MS,
        }
    );
    // The new form carries every field.
    let new = Request::ConfigurePointer {
        speed: 3,
        natural_scroll: false,
        swap_buttons: true,
        acceleration: false,
        size: PointerSize::Large,
        double_click_ms: 250,
    };
    let frame = new.encode().unwrap();
    let (op, body) = split(&frame);
    assert_eq!(body.len(), 7);
    assert_eq!(Request::decode(op, body).unwrap(), new);
    // Bad values of either form are refused.
    assert!(
        Request::decode(44, &[11, 0]).is_err(),
        "speed above the limit"
    );
    assert!(Request::decode(44, &[0, 2]).is_err(), "not a bool");
    assert!(Request::decode(44, &[0, 0, 0, 0, 3, 0, 0]).is_err(), "size");
    assert!(
        Request::decode(44, &[0, 0, 0, 2, 0, 0, 0]).is_err(),
        "not a bool"
    );
    assert!(
        Request::decode(44, &[0, 0, 0, 0, 0, 199, 0]).is_err(),
        "double-click time below the limit"
    );
    assert!(
        Request::decode(44, &[0, 0, 0, 0, 0, 0xe9, 0x03]).is_err(),
        "double-click time above the limit (1001)"
    );
    // A new form cut in the middle of its added fields is truncated, not an old form.
    for len in 3..7 {
        assert!(Request::decode(44, &body[..len]).is_err(), "len {len}");
    }
}

#[test]
fn the_keyboard_configuration_refuses_unknown_keys() {
    assert_eq!(
        Request::decode(47, &[1, 1]).unwrap(),
        Request::ConfigureKeyboard {
            switch_shortcut: SwitchShortcut::AltShift,
            per_window: true,
        }
    );
    assert!(Request::decode(47, &[3, 0]).is_err(), "unknown shortcut");
    assert!(Request::decode(47, &[0, 2]).is_err(), "not a bool");
    assert!(Request::decode(47, &[0]).is_err(), "truncated");
}

#[test]
fn every_event_round_trips_and_truncation_fails() {
    let bridge = [
        Event::SelectionChange {
            mimes: mimes(),
            confidential: true,
        },
        Event::SelectionChange {
            mimes: Vec::new(),
            confidential: false,
        },
    ];
    for event in sample_events().into_iter().chain(bridge) {
        let frame = event.encode().unwrap();
        let (op, body) = split(&frame);
        assert_eq!(Event::decode(op, body).unwrap(), event);
        assert!(
            Event::decode(op, &body[..body.len() - 1]).is_err(),
            "{event:?}"
        );
    }
    assert!(Event::decode(0, &[]).is_err());
    assert!(Event::decode(500, &[1]).is_err());
}

#[test]
fn limits_are_enforced_when_decoding() {
    // 33 damage rectangles.
    let mut body = 1u32.to_le_bytes().to_vec();
    body.push(33);
    body.extend(std::iter::repeat_n(0u8, 33 * 16));
    assert!(Request::decode(11, &body).is_err());
    // 9 MIME types.
    let mut body = 1u32.to_le_bytes().to_vec();
    body.push(9);
    assert!(Request::decode(18, &body).is_err());
    // Unknown role (8 is the call screen), edge, state, format.
    assert!(Request::decode(2, &[1, 0, 0, 0, 8]).is_ok());
    assert!(Request::decode(2, &[1, 0, 0, 0, 9]).is_err());
    assert!(Request::decode(2, &[1, 0, 0, 0, 2, 4, 0, 0, 0, 0]).is_err());
    assert!(Request::decode(14, &[1, 0, 0, 0, 4]).is_err());
    assert!(Request::decode(7, &[1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 2]).is_err());
}

#[test]
fn shell_messages_refuse_bad_values() {
    // Unknown window action and display mode.
    assert!(Request::decode(31, &[1, 0, 0, 0, 8]).is_err());
    assert!(Event::decode(41, &[2, 0]).is_err(), "unknown edge");
    assert!(Request::decode(41, &[2]).is_err(), "not a bool");
    // SetPanelHidden: surface and a strict bool, nothing less and nothing after it.
    assert!(Request::decode(64, &[1, 0, 0, 0, 1]).is_ok());
    assert!(Request::decode(64, &[1, 0, 0, 0, 2]).is_err(), "not a bool");
    assert!(Request::decode(64, &[1, 0, 0, 0]).is_err(), "cut short");
    assert!(
        Request::decode(64, &[1, 0, 0, 0, 1, 0]).is_err(),
        "too long"
    );
    assert!(Request::decode(32, &[3, 0, 0, 0, 0]).is_err());
    // 65 shell windows, 9 layouts, active layout out of range.
    assert!(Event::decode(33, &[65]).is_err());
    assert!(Event::decode(34, &[9]).is_err());
    assert!(Event::decode(34, &[1, 2, 0, b'a', b'r', 1]).is_err());
    // A list longer than the limit is cut when encoding.
    let many: Vec<ShellWindow> = (0..70)
        .map(|i| ShellWindow {
            workspace: 0,
            waiting: false,
            on_top: false,
            closing: false,
            id: i,
            app_id: String::new(),
            title: String::new(),
            state: WindowState::Normal,
            focused: false,
            unresponsive: false,
            output: OutputId(0),
        })
        .collect();
    let frame = Event::WindowsChanged { windows: many }.encode().unwrap();
    let (op, body) = split(&frame);
    match Event::decode(op, body).unwrap() {
        Event::WindowsChanged { windows } => assert_eq!(windows.len(), MAX_SHELL_WINDOWS),
        other => panic!("{other:?}"),
    }
    assert!(Modifiers(Modifiers::CAPS_LOCK).has(Modifiers::CAPS_LOCK));
}

#[test]
fn rights_and_roles() {
    assert!(Rights::ALL.contains(Rights::CAPTURE));
    assert!(!Rights::SHELL.contains(Rights::CAPTURE));
    assert_eq!(Rights::SHELL.union(Rights::CAPTURE).0, 9);
    assert_eq!(Role::Toplevel.required_rights(), Rights::NONE);
    assert_eq!(Role::Lock.required_rights(), Rights::LOCK_SCREEN);
    assert_eq!(Role::InputPanel.required_rights(), Rights::INPUT_METHOD);
    assert_eq!(Role::Overlay.required_rights(), Rights::OVERLAY);
    assert_eq!(Role::SystemDialog.required_rights(), Rights::SYSTEM_DIALOG);
    assert_eq!(Role::CallScreen.required_rights(), Rights::CALL_SCREEN);
    assert!(Rights::ALL.contains(Rights::CALL_SCREEN));
    assert!(Rights::ALL.contains(Rights::CLIPBOARD_BRIDGE));
    assert!(!Rights::SHELL.contains(Rights::CLIPBOARD_BRIDGE));
    assert!(!Rights::SHELL.contains(Rights::CLIPBOARD_HISTORY));
    assert!(Rights::ALL.contains(Rights::CLIPBOARD_HISTORY));
    assert_eq!(
        Role::Panel {
            edge: Edge::Top,
            size: 1
        }
        .required_rights(),
        Rights::SHELL
    );
    assert!(Modifiers(Modifiers::CTRL | Modifiers::SUPER).has(Modifiers::SUPER));
}

#[test]
fn thumbnails_and_workspaces_out_of_bounds_are_refused() {
    let request = |max_width: u16| Request::WindowThumbnail {
        window: 1,
        max_width,
        max_height: 8,
    };
    let big = request(MAX_THUMBNAIL_SIDE + 1).encode().unwrap();
    assert!(
        Request::decode(38, &big[HEADER..]).is_err(),
        "side above 512"
    );
    let zero = request(0).encode().unwrap();
    assert!(Request::decode(38, &zero[HEADER..]).is_err(), "side 0");
    // pixels that do not match the size
    let bad = Event::WindowThumbnail {
        window: 1,
        width: 2,
        height: 2,
        data: vec![0; 8],
    };
    let frame = bad.encode().unwrap();
    assert!(Event::decode(39, &frame[HEADER..]).is_err());
    for (current, count) in [(0u8, 0u8), (2, 2), (0, MAX_WORKSPACES as u8 + 1)] {
        let e = Event::Workspaces { current, count };
        let frame = e.encode().unwrap();
        assert!(
            Event::decode(40, &frame[HEADER..]).is_err(),
            "{current}/{count}"
        );
    }
    let w = ShellWindow {
        id: 9,
        app_id: String::new(),
        title: String::new(),
        state: WindowState::Normal,
        focused: false,
        unresponsive: false,
        output: OutputId(0),
        workspace: MAX_WORKSPACES as u8,
        waiting: false,
        on_top: false,
        closing: false,
    };
    let frame = Event::WindowsChanged { windows: vec![w] }.encode().unwrap();
    assert!(
        Event::decode(33, &frame[HEADER..]).is_err(),
        "workspace out of range"
    );
}
