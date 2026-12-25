//! # ultar-pdf – the PDF reader of Ultar OS
//!
//! Opens a PDF of the user (`files://<area>/<path>[#page=N]`, handed over by Files), shows
//! the pages continuously with zoom, fit and rotate, searches with every hit highlighted and
//! lets the user select and copy text. Rendering runs in a worker thread with a memory-limited
//! cache, so a long document stays smooth. Arabic first: the interface mirrors in RTL, the page
//! itself stays as the document lays it out.
//!
//! | Module | |
//! |---|---|
//! | [`state`], [`layout`] | the pure logic: zoom, fit, rotation, page geometry |
//! | [`text`], [`search`] | the text layer of a page, search with Arabic normalisation, selection |
//! | [`doc`], [`worker`], [`cache`] | the document, its render worker and the picture cache |
//! | [`apart`], `wire` | the PDF library, in a process without rights: what it is asked, and what stands for the document here |
//! | [`app`], [`build`], [`paint`], [`input`] | the window: state, tree, pictures, keys/pointer/touch |
//! | [`keys`], [`touch`] | the shortcut map and the finger gestures |
//! | [`edit`], [`edit_build`], [`look`] | changing the document: highlight, note, signature, form fields, night mode |
//! | `edit_black` | parts of a page blacked out for good |
//! | [`app_text`] | the text bar: copy (also as a table), read the text of scanned pages |
//! | `hold`, `hold_build` | what is picked on the page: moved, sized, deleted, filled in |
//! | [`action`] | what the helper may do in the window (APP-RULES §9) |
//! | [`helper`] | what it may do with a file, over the bus (`--helper`) |
//! | [`library`] | words across all of the person's documents, for the helper |
//! | [`place`], [`service`] | where a URI lives and the recent files; the mesh report |

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]

pub mod action;
pub mod apart;
pub mod app;
mod app_open;
mod app_search;
pub mod app_text;
mod app_wants;
pub mod build;
pub mod cache;
pub mod doc;
pub mod edit;
mod edit_black;
pub mod edit_build;
mod edit_fields;
pub mod edit_save;
pub mod edit_sign;
mod edit_tools;
pub mod helper;
mod hold;
mod hold_build;
pub mod i18n;
pub mod input;
pub mod keys;
pub mod layout;
pub mod library;
pub mod look;
pub mod names;
pub mod paint;
pub mod place;
pub mod print;
mod probe;
pub mod raster;
mod said;
pub mod search;
pub mod service;
pub mod state;
pub mod text;
pub mod tiles;
pub mod touch;
mod wire;
pub mod worker;
