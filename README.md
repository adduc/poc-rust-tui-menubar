# rust-tui-menubar

A proof of concept: a DOS-style TUI menu bar in Rust, using
[ratatui](https://github.com/ratatui/ratatui) + crossterm. `File`,
`Edit`, `View`, `Help` — underlined mnemonics, dropdown popups,
right-aligned shortcuts, checkmarks, separators, disabled
items, and a status bar.

Not a library and not meant to build on: one file (`src/main.rs`), no
config, no tests. The editor behind the menu bar is a tiny editable
buffer so menu actions are observable (undo/redo, cut/copy/paste,
dirty flag, exit-confirm). File operations are fakes — nothing is
read from or written to disk.

## Run

```sh
cargo run
```

## Screenshot

![rust-tui-menubar with the File menu open](screenshot.png)

## Keys

| Key | Action |
| --- | --- |
| `F10` or `Alt+F` / `Alt+E` / `Alt+V` / `Alt+H` | Open / toggle a menu |
| `←` / `→` | Move between menus while one is open |
| `↑` / `↓`, `Home` / `End` | Move within a menu (skips separators and disabled items) |
| `Enter` / `Space` | Activate the highlighted item |
| mnemonic letter | Activate that item directly, e.g. `s` for Save |
| `Esc` | Close the menu (or clear the selection) |
| `F1` | Help index |
| `Ctrl+N` / `Ctrl+O` / `Ctrl+S` | New / Open (cycles sample docs) / Save |
| `Ctrl+Z` / `Ctrl+Y` | Undo / redo |
| `Ctrl+A` / `Ctrl+C` / `Ctrl+X` / `Ctrl+V` | Select all / copy / cut / paste |
| `Ctrl+Q` or `Alt+X` | Quit (asks first if the buffer is dirty) |

Mouse works too: click a menu title, click a dropdown item, or click
in the editor to place the cursor.

View menu toggles the status bar and help panel, word wrap, and
switches between four themes: Dark (the default), DOS blue,
monochrome, and green phosphor.