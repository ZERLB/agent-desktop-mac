# agent-desktop for Mac

A fork of [vercel-labs/agent-desktop](https://github.com/vercel-labs/agent-desktop) for daily use on a Mac. It fixes what failed in real use on macOS 26: systems that are not in English, web pages, and working next to a person who is using the same Mac. New commits from the original are merged as they arrive.

The commands, the JSON and the license (Apache-2.0) are the same. The full guide, with every fix and how it was tested, is in Spanish: [LEEME.md](LEEME.md).

## Install

`npm install -g agent-desktop` and Homebrew install the original. This fork is built from source on a Mac with Apple silicon, with [Rust](https://rustup.rs) and the Xcode command line tools:

```sh
git clone https://github.com/ZERLB/agent-desktop-mac
cd agent-desktop-mac
sh zerlb/herramientas/compilar.sh --instalar ~/agent-desktop
~/agent-desktop/agent-desktop permissions --guide
```

The build takes about 2 GB. The folder you choose gets two programs, `agent-desktop` and its helper: keep them together. To update, run `git pull` and the script again. The previous programs stay in `anterior/`.

## What it fixes

**Systems that are not in English**

- Notification Center opens in any language, and its notifications can be dismissed and answered in macOS 26.
- `launch` takes the translated name of an app, such as Calculadora, and searches ignore accents. The original has both since December 2026, from proposals made here.

**Web pages in Safari, Chrome, Edge and Electron apps**

- `type` and `set-value` reach form fields and rich editors that used to drop the text.
- `select` chooses the option in lists made by the page instead of leaving its text in the field, and says so when the list does not offer it. `scroll` works from an element of the page.
- Each cell of a table appears once, under its row. Browsers publish it twice, by row and by column, which doubled the snapshot and made `find` fail on a button inside a row.
- A "Copy" button reaches the clipboard from a window behind others.
- Chrome and Edge opened in the background show their page, not only the tab strip.
- In very long pages, `snapshot` returns what it read when time runs out, and `find` and `wait --text` reach the end.

**Reading more for less**

- `snapshot --text` gives one line for each element, with form errors, hints and open lists: about a quarter of the JSON.
- A window screenshot has the size of the window, and `element-at --window-xy X,Y` turns a point of it into a ref.

**Sharing the Mac with a person**

- With several windows of one app, an agent stays on the window it read last.
- An app that jumps to the front during a command goes back behind.
- Windows have their titles without the Screen Recording permission.

**Errors that say what to do next**

- A mistyped option gets the list of options that the command takes.
- An empty or malformed ref gets its cause, such as zsh turning `"@$SNAP:e5"` into `@5`.

## Proposed to the original

Merged: translated app names ([#800](https://github.com/vercel-labs/agent-desktop/pull/800)) and searches without accents ([#803](https://github.com/vercel-labs/agent-desktop/pull/803)). Open: window titles ([#1024](https://github.com/vercel-labs/agent-desktop/pull/1024)), the tab strip ([#1025](https://github.com/vercel-labs/agent-desktop/pull/1025)), mistyped options ([#1026](https://github.com/vercel-labs/agent-desktop/pull/1026)) and malformed refs ([#1027](https://github.com/vercel-labs/agent-desktop/pull/1027)).

## Taken from open proposals

On 23 December 2026 we read the 105 open pull requests of the original one by one and merged the 36 that help on a Mac, with their authors in the history: `element-at`, the text view, relations between elements, text styles, web lists, permissions on macOS 27.3, a truer cursor, keyboard shortcuts and faster window reads. [LEEME.md](LEEME.md) lists them.

## Tests

On 23 December 2026, on macOS 26 in Spanish: 4,578 automated tests, and 59 steps with Calculator, TextEdit and Finder in the background. Windows and Linux are only built and tested by GitHub Actions; this fork does not support them.

[Every change from the original](https://github.com/vercel-labs/agent-desktop/compare/main...ZERLB:agent-desktop-mac:main). Something fails in this fork? [Open an issue](https://github.com/ZERLB/agent-desktop-mac/issues).
