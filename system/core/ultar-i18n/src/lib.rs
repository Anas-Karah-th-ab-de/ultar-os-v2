//! `ultar-i18n` – the one translation and locale system of Ultar OS v2.
//!
//! **Area:** system core (area 3 of the plan, `system/kern/`). Every other area – boot chain, kernel
//! emergency console, installer, services, platform, apps and CLI tools – takes its user-visible text
//! from here instead of carrying its own tables.
//!
//! Arabic is the reference language; Arabic and English are built in, every other language (German
//! too) is a data pack read at run time – adding a language needs no build. The crate offers:
//!
//! * message catalogs in a small Fluent-like text format ([`Catalog`], [`Message`]),
//! * languages as data ([`Lang`] → [`LangInfo`] from `lang.toml`, the [`registry`] of packs),
//! * program parts and language packs ([`packs`], [`part!`]),
//! * a [`Translator`] with the fallback chain *requested language → English → Arabic*,
//! * plural rules as a CLDR table ([`plural`]) including the six Arabic forms,
//! * text direction and logical layout sides ([`Direction`], [`Side`]),
//! * numbers that always use Western digits 0–9 ([`numbers`]),
//! * Gregorian and Hijri calendar helpers ([`calendar`], [`datefmt`]),
//! * how the person reads dates, times and numbers (`session`, with the `std` feature),
//! * time zones (`tz`) and a stretch of every day by their clock (`daily`, both with `std`),
//! * Arabic text utilities for search and sorting ([`arabic`], [`collation`]),
//! * names of strangers – files, drives, devices – in which nothing is hidden ([`plain_name`]),
//!   and what a sound device is called ([`sound`]),
//! * catalog completeness checks ([`check`], and [`check_dir`] with the `std` feature),
//! * the form of address of German texts ([`address`]).
//!
//! The core is `no_std` + `alloc`; the default feature `std` only adds environment detection and the
//! directory checker used by the `ultar-i18n-check` binary.
//!
//! ```
//! use ultar_i18n::{Arg, Lang, Translator};
//!
//! let tr = Translator::new(Lang::Ar);
//! assert_eq!(tr.t("action.cancel"), "إلغاء");
//! assert_eq!(tr.t_args("count.files", &[("count", Arg::Int(2))]), "ملفان");
//! ```
#![cfg_attr(not(feature = "std"), no_std)]
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]
#![warn(missing_docs)]

extern crate alloc;

pub mod address;
pub mod arabic;
pub mod bidi;
pub mod calendar;
pub mod catalog;
pub mod check;
#[cfg(feature = "std")]
pub mod check_dir;
pub mod collation;
#[cfg(feature = "std")]
pub mod daily;
pub mod datefmt;
pub mod embedded;
pub mod error;
pub mod lang;
pub mod langinfo;
pub mod numbers;
pub mod packs;
mod parser;
pub mod pattern;
pub mod plural;
pub mod registry;
#[cfg(feature = "std")]
pub mod session;
pub mod sound;
#[cfg(feature = "std")]
pub mod tooling;
pub mod translator;
#[cfg(feature = "std")]
pub mod tz;
pub mod units;
pub mod unseen;
#[cfg(feature = "std")]
mod zones;

pub use arabic::normalize_for_search;
pub use bidi::{contains_rtl, first_strong_direction};
pub use calendar::{Date, HijriDate, WeekStart, Weekday};
pub use catalog::Catalog;
pub use check::{missing_keys, placeholder_mismatches, PlaceholderMismatch};
pub use collation::{collation_key, compare, CollationKey};
pub use error::{ParseError, ParseErrorKind};
pub use lang::{direction, Direction, Lang, PhysicalSide, Side};
pub use langinfo::LangInfo;
pub use packs::Part;
pub use pattern::{Arg, Message};
pub use plural::PluralCategory;
pub use translator::Translator;
pub use unseen::plain_name;
