//! The client ↔ compositor protocol: typed requests and events.
//!
//! One Unix stream connection per client. The first request is
//! [`Request::Hello`], the first event [`Event::Welcome`]. After that both
//! sides send frames in any order. Descriptors (`SCM_RIGHTS`) are accepted
//! only together with [`Request::CreateShmBuffer`].

mod app_look;
mod behaviour;
pub mod beside;
mod capture;
mod clip_origin;
mod cursor;
mod drag;
mod ease;
mod event;
mod event_codec;
mod front_window;
mod helper_sign;
mod ime;
mod input_config;
mod key_helpers;
mod look;
mod marks;
mod outputs;
mod picture;
pub mod placed;
mod places;
mod remote;
mod request;
mod request_decode;
mod shell;
#[cfg(test)]
mod tests;
mod tree;
mod tree_codec;
mod tree_roles;
mod types;
mod visual;
pub mod window_menu;
mod windows;

pub use app_look::{AppLook, FONT_PERCENT, MAX_ACCENT, MAX_PACK_ID};
pub use behaviour::{IdleTimes, WindowRules, MAX_DWELL_MS, MAX_IDLE_S, MIN_DWELL_MS};
pub use capture::CAPTURE_MASKED;
pub use clip_origin::{ClipOrigin, MAX_ORIGIN_NAME};
pub use cursor::CursorShape;
pub use drag::DragEvent;
pub use ease::AppEase;
pub use event::{Configure, ErrorCode, Event, OutputInfo};
pub use front_window::FrontWindow;
pub use helper_sign::{Glow, HelperSign};
pub use ime::ImeKey;
pub use input_config::{
    PointerSize, SwitchShortcut, DEFAULT_DOUBLE_CLICK_MS, MAX_DOUBLE_CLICK_MS,
    MAX_KEY_REPEATS_PER_SECOND, MAX_KEY_REPEAT_DELAY_MS, MAX_POINTER_SPEED, MIN_DOUBLE_CLICK_MS,
    MIN_POINTER_SPEED,
};
pub use key_helpers::ComposeKey;
pub use look::{LookLang, MAX_LOOK_LANG};
pub use marks::Sensors;
pub use outputs::{
    Arrangement, OutputDetails, OutputIdentity, OutputMode, OutputSetup, Setup, SetupOutcome,
    SetupRefusal, Transform, MAX_CONNECTOR, MAX_IDENTIFY_MS, MAX_OUTPUT_MODES, MAX_PRODUCT_NAME,
    MAX_PROVISIONAL_MS, MAX_SETUP_OUTPUTS,
};
pub use picture::{ColourMap, OutputPicture, CURVE_SAMPLES, MAX_MATRIX_ENTRY};
pub use places::{Dock, PlacesRequest, Spot, WindowPlace, MAX_PLACES, MAX_PLACE_DISPLAYS, WHOLE};
pub use remote::{ViewerInput, MAX_VIEWER_TEXT};
pub use request::Request;
use shell::PICKER_FRAME;
pub use shell::{
    DisplayModeRequest, ShellWindow, SwipeEdge, WindowAction, ALL_WORKSPACES, MAX_LAYOUTS,
    MAX_LAYOUT_NAME, MAX_PICKER_TICKET, MAX_SHELL_WINDOWS, MAX_THUMBNAILS_PER_SECOND,
    MAX_THUMBNAIL_SIDE, MAX_WORKSPACES,
};
pub use tree::{
    tree_parts, LookAt, LookOutcome, TreeAction, TreeAssembly, TreeChunk, TreeEnd, TreeEvent,
    TreeNode, TreeRequest, TreeSurface, TreeWindow, WholeTree, MAX_TREE_NODES, MAX_TREE_PART,
    MAX_TREE_PART_BYTES, MAX_TREE_TEXT, MAX_TREE_VALUE,
};
pub use tree_roles::{TreeRole, TreeStates};
pub use types::*;
pub use visual::{
    ColourFilter, DEFAULT_ZOOM_PERCENT, MAX_FLASH_MS, MAX_ZOOM_PERCENT, MIN_ZOOM_PERCENT,
};
pub use windows::{WindowEntry, MAX_LISTED_WINDOWS};
