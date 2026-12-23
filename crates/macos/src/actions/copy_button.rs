//! Pressing the copy button of a page in a background window.
//!
//! A browser lets a page write the clipboard only while its document has the
//! focus, which a page that was once left does not have again until its
//! application handles input as the active one does. The press still runs the
//! button's handler, and the browser refuses the write inside it, so the
//! command reports a press and the clipboard keeps its old content.
//!
//! The application is therefore kept awake for the press, but only on a button
//! whose label says that it copies. Going back to rest takes the focus from the
//! page, and a list or a menu that any other button opened could close with it.

use agent_desktop_core::Deadline;
use std::time::Duration;

use crate::system::window::window_key::KeyboardClaim;
use crate::tree::AXElement;

const LABEL_ATTRIBUTES: [&str; 3] = ["AXTitle", "AXDescription", "AXHelp"];
const COPY_WORDS: [&str; 9] = [
    "copy", "copiar", "copia", "copier", "copie", "kopieren", "kopiera", "kopier", "copiare",
];
const COPY_SCRIPTS: [&str; 4] = ["复制", "複製", "コピー", "복사"];

/// How long the application stays awake after the press, for the page to run
/// the handler the press only queued.
const HANDLER_GRACE: Duration = Duration::from_millis(200);

/// Keeps an application awake until its page has run the pressed handler.
pub(crate) struct AwakeForCopy {
    _claim: KeyboardClaim,
}

impl Drop for AwakeForCopy {
    fn drop(&mut self) {
        std::thread::sleep(HANDLER_GRACE);
    }
}

/// Wakes the application of `element` for one press, when the element is a copy
/// button of a page whose runtime can lack the focus. `None` changes nothing.
pub(crate) fn wake_for_copy(element: &AXElement, deadline: Deadline) -> Option<AwakeForCopy> {
    let read = |attribute| {
        crate::tree::surface_read::string(element, attribute, deadline)
            .ok()
            .flatten()
    };
    if read("AXRole").as_deref() != Some("AXButton")
        || !LABEL_ATTRIBUTES
            .into_iter()
            .filter_map(read)
            .any(|label| says_copy(&label))
        || !crate::tree::web_content::focuses_in_background(element, deadline)
    {
        return None;
    }
    let pid =
        crate::system::app::app_ops::pid_from_element(element, deadline).filter(|pid| *pid > 0)?;
    crate::system::window::window_key::wake(pid, deadline)
        .map(|claim| AwakeForCopy { _claim: claim })
}

/// Whether `label` holds the verb "copy" as a word, in the languages a button is
/// commonly labelled in.
fn says_copy(label: &str) -> bool {
    let label = label.to_lowercase();
    COPY_SCRIPTS.into_iter().any(|verb| label.contains(verb))
        || label
            .split(|ch: char| !ch.is_alphanumeric())
            .any(|word| COPY_WORDS.contains(&word))
}

#[cfg(test)]
mod tests {
    use super::says_copy;

    #[test]
    fn a_copy_label_is_recognized_in_several_languages() {
        for label in [
            "Copy",
            "Copy link",
            "Copiar clave",
            "Copier le lien",
            "Link kopieren",
            "Copia",
            "复制链接",
            "リンクをコピー",
        ] {
            assert!(says_copy(label), "{label}");
        }
    }

    #[test]
    fn other_labels_do_not_wake_the_application() {
        for label in [
            "",
            "Menu",
            "Photocopy",
            "Copyright 2026",
            "Copilot",
            "Recopilar",
            "Scope",
        ] {
            assert!(!says_copy(label), "{label}");
        }
    }
}
