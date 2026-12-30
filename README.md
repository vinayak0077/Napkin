# Napkin

A small, dark notepad for Windows, written in Rust on the raw Win32 API. No UI framework.

## Features

- Custom-drawn editor with a dark and teal theme
- New, Open, Save and Save As
- Keeps unsaved text when you close it, and reopens your last note
- Recent list of your last 12 notes
- Undo, redo, copy, cut, paste and mouse selection
- Keeps a file’s line endings (CRLF or LF)

## Shortcuts

| Keys | Action |
| --- | --- |
| Ctrl+N | New note |
| Ctrl+O | Open |
| Ctrl+S | Save |
| Ctrl+Shift+S | Save As |
| Ctrl+R | Recent notes |
| Esc | Close the Recent list |
| Ctrl+Z / Ctrl+Y | Undo / redo |
| Ctrl+A / C / X / V | Select all / copy / cut / paste |

## Build

1. Install Rust from <https://rustup.rs>, including the C++ Build Tools if asked.
2. In the folder with `Cargo.toml`, run `cargo build --release`.
3. The app is at `target\release\napkin.exe`.

## Your notes

Drafts are stored as plain, unencrypted text in `%LOCALAPPDATA%\Napkin`. Don’t keep passwords in them.

## Known limits

- UTF-8 files only
- No tabs, find and replace, word wrap or scrollbars
- Open and Save use the standard Windows file windows
- If a file has an unsaved draft and another program edits it, saving from Napkin overwrites that edit
- Windows may warn about or block the app because it isn’t signed
