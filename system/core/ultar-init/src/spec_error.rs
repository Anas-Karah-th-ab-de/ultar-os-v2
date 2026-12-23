//! Why a service file is refused (part of [`super`]).

/// Why a service file was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpecError {
    /// Not readable.
    Read(String),
    /// Not TOML or an unknown key.
    Syntax(String),
    /// A name that is not `a-z 0-9 - _` (1–32 characters).
    Name,
    /// An unknown right.
    Right(String),
    /// A value out of its bounds (named).
    Bound(&'static str),
    /// A path that is not absolute.
    Path,
}

impl std::fmt::Display for SpecError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Read(detail) => write!(f, "unreadable: {detail}"),
            Self::Syntax(detail) => write!(f, "syntax: {detail}"),
            Self::Name => f.write_str("invalid name"),
            Self::Right(name) => write!(f, "unknown right {name}"),
            Self::Bound(what) => write!(f, "{what} out of bounds"),
            Self::Path => f.write_str("path not absolute"),
        }
    }
}
