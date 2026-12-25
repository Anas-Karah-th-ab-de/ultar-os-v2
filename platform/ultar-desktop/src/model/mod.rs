//! State of the desktop without drawing: apps and windows, time and calendar, quick
//! settings, notifications, search. Everything here is plain data with pure functions, so
//! that the views and the click handling can be tested without a compositor.

pub mod apps;
pub mod autohide;
pub mod beside;
pub mod calc;
pub mod calendar;
pub mod calls;
pub mod characters;
pub mod clips;
pub mod desk_files;
pub mod drive_name;
pub mod faces;
pub mod figure;
pub mod file_search;
pub mod helper;
pub mod history;
pub mod leave;
pub mod media;
pub mod mesh;
pub mod metrics;
pub mod notes;
pub mod places;
pub mod prefs;
pub mod quick;
pub mod search;
pub mod services;
pub mod signs;
pub mod start;
pub mod state;
pub mod store;
pub mod suggest;
pub mod time;
pub mod wallpaper;
pub mod wifi;

pub use start::StartView;
pub use state::{BarPlace, Desktop, Open, QuickPage, Shape};
