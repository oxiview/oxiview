//! Explicit, per-instance language selection for built-in demonstration labels.

/// Language of the built-in labels in a Luminous component.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LuminousLanguage {
    /// English is used unless a different language is requested.
    #[default]
    English,
    /// Simplified Chinese.
    Chinese,
}

impl LuminousLanguage {
    /// Selects a translation without allocating a string.
    #[must_use]
    pub const fn text(self, english: &'static str, chinese: &'static str) -> &'static str {
        match self {
            Self::English => english,
            Self::Chinese => chinese,
        }
    }
}
