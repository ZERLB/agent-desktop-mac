use crate::NodeDescriptor;
use crate::input::key_combo::KeyCombo;

/// One shortcut's explicit state machine, from platform evidence to the
/// published state.
///
/// Platform text enters as `ObservedPlatform`; a chord already in the `press`
/// vocabulary enters as `ObservedPress`. `parse`, `require_key` and
/// `check_blocked` move one state to the next, and the terminal states are
/// `Absent`, `Raw`, `Blocked` and `Chord`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShortcutState {
    /// No shortcut evidence.
    Absent,
    /// Platform text that is not one sendable chord, published verbatim.
    Raw(String),
    /// Platform text waiting to be parsed.
    ObservedPlatform { text: String, raw: String },
    /// A chord in the press vocabulary waiting for platform checks.
    ObservedPress { chord: String },
    /// One parsed chord waiting for key validation.
    Parsed {
        combo: KeyCombo,
        raw: Option<String>,
    },
    /// The platform blocks the chord, so nothing is published.
    Blocked,
    /// The published chord in the `press` vocabulary.
    Chord(String),
}

impl ShortcutState {
    /// Starts from a platform candidate: `text` is the chord form and `raw`
    /// is the platform's own text, kept when the candidate is not one chord.
    pub fn observe_platform(text: &str, raw: &str) -> Self {
        let text = text.trim();
        let raw = raw.trim();
        if text.is_empty() || raw.is_empty() {
            return Self::Absent;
        }
        if text
            .chars()
            .any(|character| character.is_whitespace() || character == ',')
        {
            return Self::Raw(raw.to_owned());
        }
        Self::ObservedPlatform {
            text: text.to_owned(),
            raw: raw.to_owned(),
        }
    }

    /// Starts from a chord already in the press vocabulary.
    pub fn observe_press(chord: &str) -> Self {
        let chord = chord.trim();
        if chord.is_empty() {
            Self::Absent
        } else {
            Self::ObservedPress {
                chord: chord.to_owned(),
            }
        }
    }

    /// Parses observed text into a chord, or a terminal failure.
    pub fn parse(self) -> Self {
        match self {
            Self::ObservedPlatform { text, raw } => match parse(&text) {
                Some(mut combo) => {
                    combo.key = key_name(&combo.key);
                    Self::Parsed {
                        combo,
                        raw: Some(raw),
                    }
                }
                None => Self::Raw(raw),
            },
            Self::ObservedPress { chord } => match parse(&chord) {
                Some(combo) => Self::Parsed { combo, raw: None },
                None => Self::Absent,
            },
            other => other,
        }
    }

    /// Requires the parsed key to be one the platform can send.
    pub fn require_key(self, key_sendable: impl FnOnce(&str) -> bool) -> Self {
        match self {
            Self::Parsed { combo, raw } if !key_sendable(&combo.key) => match raw {
                Some(raw) => Self::Raw(raw),
                None => Self::Absent,
            },
            other => other,
        }
    }

    /// Applies the platform's blocked-combo policy and formats the chord.
    pub fn check_blocked(
        self,
        meta_name: &'static str,
        blocked: impl FnOnce(&KeyCombo) -> bool,
    ) -> Self {
        match self {
            Self::Parsed { combo, .. } if blocked(&combo) => Self::Blocked,
            Self::Parsed { combo, .. } => Self::Chord(combo.to_shortcut(meta_name)),
            other => other,
        }
    }

    /// Runs the machine from platform text to a published state.
    pub fn from_platform_text(
        text: &str,
        raw: &str,
        meta_name: &'static str,
        key_sendable: impl FnOnce(&str) -> bool,
        blocked: impl FnOnce(&KeyCombo) -> bool,
    ) -> Self {
        Self::observe_platform(text, raw).run(meta_name, key_sendable, blocked)
    }

    /// Runs the machine from a press-vocabulary chord to a published state.
    pub fn from_press_chord(
        chord: &str,
        meta_name: &'static str,
        key_sendable: impl FnOnce(&str) -> bool,
        blocked: impl FnOnce(&KeyCombo) -> bool,
    ) -> Self {
        Self::observe_press(chord).run(meta_name, key_sendable, blocked)
    }

    fn run(
        self,
        meta_name: &'static str,
        key_sendable: impl FnOnce(&str) -> bool,
        blocked: impl FnOnce(&KeyCombo) -> bool,
    ) -> Self {
        self.parse()
            .require_key(key_sendable)
            .check_blocked(meta_name, blocked)
    }

    /// Writes the terminal states to a node's descriptor.
    pub fn apply_to(self, descriptor: &mut NodeDescriptor) {
        match self {
            Self::Raw(raw) => descriptor.shortcut_raw = Some(raw),
            Self::Chord(chord) => descriptor.shortcut = Some(chord),
            Self::Absent
            | Self::Blocked
            | Self::ObservedPlatform { .. }
            | Self::ObservedPress { .. }
            | Self::Parsed { .. } => {}
        }
    }
}

fn parse(text: &str) -> Option<KeyCombo> {
    KeyCombo::parse(&text.to_lowercase()).ok()
}

/// Maps the key spellings platforms publish to the names `press` accepts.
fn key_name(key: &str) -> String {
    match key {
        "esc" => "escape",
        "enter" => "return",
        "del" | "delete" => "forwarddelete",
        "backspace" => "delete",
        "spacebar" => "space",
        "bracketleft" => "leftbracket",
        "bracketright" => "rightbracket",
        "page_up" | "prior" => "pageup",
        "page_down" | "next" => "pagedown",
        "apostrophe" => "quote",
        other => other,
    }
    .to_owned()
}

#[cfg(test)]
#[path = "shortcut_tests.rs"]
mod tests;
