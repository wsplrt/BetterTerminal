# BetterTerminal

A terminal for Windows that keeps up with your agents. Splits, tabs, a file tree and live glass, on Windows
Terminal's own ConPTY. Written from scratch in Rust with GPUI.

| | |
|---|---|
| **0.12 s** | to print 20,000 lines — the window keeps drawing throughout |
| **44 ms** | to paste a 4K screenshot, as the path of a PNG, off the UI thread |
| **½ the CPU** | under a flood of output — bundled ConPTY 1.25 against Windows' own |
| **0 % CPU** | while the window is idle — about 4 % with HyperGlass live behind it |

## Made for agents in the terminal

Coding agents such as Claude Code, Codex CLI, Gemini CLI and Antigravity CLI live in a terminal for hours and print a
lot. BetterTerminal is built around what they need:

- **Keys arrive as the program expects them.** The kitty keyboard protocol for programs that ask for it, so
  <kbd>Shift</kbd>+<kbd>Enter</kbd> makes a new line and <kbd>Ctrl</kbd>+<kbd>Shift</kbd> chords arrive intact.
  ConPTY's win32-input-mode for everything else, so PowerShell's own key handlers keep working. In a terminal,
  <kbd>Tab</kbd>, <kbd>Shift</kbd>+<kbd>Tab</kbd>, <kbd>Ctrl</kbd>+<kbd>B</kbd> and <kbd>Ctrl</kbd>+<kbd>C</kbd> are
  always the program's, and <kbd>Alt</kbd>+arrows reach it when there is no pane that way.
- **The wheel speaks the program's language.** A program that takes the mouse gets one report per wheel notch, as in
  Windows Terminal, and decides itself how far that goes.
- **Images paste.** <kbd>Ctrl</kbd>+<kbd>V</kbd> with an image on the clipboard pastes the path of a PNG made from it,
  in about 44 ms for a 4K screenshot. Copied files paste as their paths. <kbd>Alt</kbd>+<kbd>V</kbd> goes to the program
  untouched.
- **Tabs tell you who needs you.** A program's OSC 7501 status shows on its tab: a spinner while it works, a dot while
  it waits for you, a check that fades once you have seen it. A bell or an OSC 9 / OSC 777 / OSC 99 notification from
  a tab you are not looking at marks it, and the taskbar button flashes while BetterTerminal is in the background.
  Claude Code sends its notifications by name to a few terminals only; set `"preferredNotifChannel": "iterm2"` in its
  settings and they reach BetterTerminal too.
- **Colour from the first line.** Every shell starts with a fresh user environment, the way Windows Terminal does, so a
  `NO_COLOR` or another terminal's variables left in the parent process never reach your shell.
- **Long sessions stay fluid.** Output is read in large batches, text is shaped after the terminal lock is released,
  and the window asks for one frame per batch. A synchronized update (mode 2026) is drawn once it is complete.

## Fast on Windows

Windows terminals talk to programs through ConPTY. The version built into Windows is old, so BetterTerminal ships
Windows Terminal's own: **ConPTY 1.25** (`conpty.dll` and `OpenConsole.exe`) sits next to the exe and is loaded from
there. It measures each character's width the way Unix terminals do, and under a flood of output it takes about half
the CPU of the built-in one (21 to 25 % against 52 % on the same 20,000-line test).

The rest of the work happens off the UI thread: the PTY is read and answered on its own thread, pasted images are
encoded in the background, a resize reaches the program once the size settles. The screen is drawn as shaped runs of
text, never one element per cell, so a full screen of output costs about 0.07 ms under the terminal lock per frame.

## Splits, tabs and a file tree

- **Splits** open and close on a spring, dividers drag (double-click evens them), and a pane can be maximized.
- **Tabs** drag between panes and onto a pane's edge to make a new split.
- **The file tree** follows the active terminal's folder, watches the disk, and renames, creates, deletes to the
  Recycle Bin and copies paths. Drag a file onto a terminal, or in from File Explorer, to type its quoted path.
- **Shells**: PowerShell 7, Windows PowerShell, cmd, Git Bash, Nushell and every WSL distribution, found on their own.
  New tabs and splits open in the folder the shell reports (OSC 7, OSC 9;9).
- **What you had comes back**: the window's place, the sidebar, and the split layout with each terminal's shell and
  folder.

## Palette, settings and themes

Every action is a few letters away in the **command palette** (<kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>P</kbd>). Its theme
picker shows each theme on the whole window as you arrow through it.

**Settings** (<kbd>Ctrl</kbd>+<kbd>,</kbd>) apply as you change them, on a live terminal sample at the top: fonts,
cursor, accent, default shell, backdrop and how much tint lies over it, opacity, animations, language.

**Zed themes and icon themes** install from Zed's extension registry (Extensions, <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>X</kbd>)
and apply to the whole window, terminal colours included. Each one shows a preview before you install it; rest on one
of its themes to see it on the whole window, click it to install and use it.

**Your own themes**: Settings › Look › New theme starts from what is on screen. Pick the window, text, accent and
terminal colours and the 16 ANSI ones; the window follows as you go, and a contrast check flags hard-to-read text.
A saved theme is an ordinary Zed theme file in `%APPDATA%\betterterm\themes`, so it can be shared or opened in Zed.
Black works with every backdrop, HyperGlass included.

## A shared look

When [rustyfiles](https://github.com/gelenmedya/rustyfiles) is installed, BetterTerminal can read its theme, accent,
backdrop and theme folder (read-only, following changes within about two seconds), and puts the same live glass behind
its window when its backdrop is **HyperGlass**; "Terminal opacity" sets how much of it shows through. Every motion is a
spring, and all of them settle instantly when animations are off in rustyfiles, in Windows or in BetterTerminal.

BetterTerminal also runs on its own, without rustyfiles: it then uses its own settings, with Mica as the backdrop.

## Install

**On its own.** Download and run
[`BetterTerminal-win-Setup.exe`](https://github.com/wsplrt/BetterTerminal/releases/latest/download/BetterTerminal-win-Setup.exe)
([`BetterTerminal-win-arm64-Setup.exe`](https://github.com/wsplrt/BetterTerminal/releases/latest/download/BetterTerminal-win-arm64-Setup.exe)
on ARM). It installs for your user only, without asking for administrator rights, and adds it to the Start menu. New
versions download in the background and are applied the next time you start it. Remove it from **Settings › Apps** in
Windows.

**Without installing.** Download `BetterTerminal-<version>-x64.zip` (or `-arm64`) from the
[latest release](https://github.com/wsplrt/BetterTerminal/releases/latest), unzip it anywhere and run
`BetterTerminal.exe`. This copy does not update itself. Keep `conpty.dll` and `OpenConsole.exe` next to it: without
them BetterTerminal falls back to Windows' slower built-in ConPTY.

Settings are kept in `%APPDATA%\betterterm`.

## The default terminal

Windows 11 can hand new consoles to a terminal app instead of starting `conhost.exe`. Switch **Default terminal**
on in Settings › Terminal (or run "Use BetterTerminal as the default terminal" in the palette) and `cmd.exe`,
PowerShell, `wt`-less consoles and other console-subsystem programs open in BetterTerminal as tabs. The switch is
opt-in and reversible: turning it off (or running "Stop using BetterTerminal as the default terminal") puts the
choice back to Windows, or to Windows Terminal when its `OpenConsole` is the configured console host.

Two kinds of launch deliberately keep the legacy console: windows started elevated (right-click › Run as
administrator) and `conhost.exe -ForceV1`, which bypass the delegation by design. A console that cannot be
handed over falls back to `conhost.exe`, so a failure never leaves a window that cannot open a shell.

## Keys

| Keys | Does |
|---|---|
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>T</kbd> | new tab with the default shell; the arrow next to "+" picks another |
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>N</kbd> | new window |
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>W</kbd> | close the tab |
| <kbd>Alt</kbd>+<kbd>Shift</kbd>+<kbd>=</kbd> / <kbd>Alt</kbd>+<kbd>Shift</kbd>+<kbd>-</kbd> | split right / down (<kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>D</kbd> splits right too) |
| <kbd>Alt</kbd>+arrows | move to the pane in that direction |
| <kbd>Ctrl</kbd>+<kbd>Tab</kbd> / <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Tab</kbd> | next / previous tab |
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>PgDn</kbd> / <kbd>PgUp</kbd> | move the tab right / left |
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Enter</kbd> | maximize or restore the pane |
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>B</kbd> | file tree on or off (or click the logo); <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>E</kbd> focuses it |
| <kbd>Ctrl</kbd>+<kbd>=</kbd> / <kbd>Ctrl</kbd>+<kbd>-</kbd> / <kbd>Ctrl</kbd>+<kbd>0</kbd> | terminal font bigger / smaller / reset |
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>F</kbd> | find in the terminal |
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>C</kbd> / <kbd>Ctrl</kbd>+<kbd>V</kbd> | copy / paste (<kbd>Ctrl</kbd>+<kbd>C</kbd> copies when there is a selection) |
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>P</kbd> | command palette (<kbd>F1</kbd> too, outside a terminal) |
| <kbd>Ctrl</kbd>+<kbd>,</kbd> | settings |
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>X</kbd> | extensions |

Every other key goes to the shell. In a terminal <kbd>Tab</kbd>, <kbd>Ctrl</kbd>+<kbd>C</kbd>, <kbd>Ctrl</kbd>+<kbd>B</kbd>,
<kbd>Ctrl</kbd>+<kbd>W</kbd> and <kbd>F1</kbd> are always the program's.

## Build from source

You need Rust (stable) and the MSVC build tools.

```
git clone https://github.com/wsplrt/BetterTerminal
cd BetterTerminal
cargo build --release -p betterterm
```

The exe is `target\release\betterterm.exe`; the build copies `conpty.dll` and `OpenConsole.exe` next to it from
`crates/betterterm/vendor/conpty` (see `VENDORED.md` there). `cargo test --workspace` runs the tests, including VT
conformance and a real ConPTY session. Set `BETTERTERM_CONFIG_DIR` to a folder of your own to try changes without
touching your settings.

| Crate | What it is |
|---|---|
| `better-term` | the terminal: alacritty_terminal's grid and parser on ConPTY, the GPUI view, keys, mouse, links, find |
| `better-panes` | the split tree and tab bars, with drag and drop and a saved layout |
| `better-tree` | the file tree |
| `better-zed` | Zed themes and icon themes, and the extension registry client |
| `better-ui` | look, motion, translations and shared widgets |
| `betterterm` | the app: window, title bar, palette, settings |

## Thanks

BetterTerminal stands on [GPUI](https://github.com/zed-industries/zed) and gpui-component,
[alacritty_terminal](https://github.com/alacritty/alacritty), Windows Terminal's
[ConPTY](https://github.com/microsoft/terminal) and [Cal Sans UI](https://github.com/calcom/sans-ui) by Mark Davis,
whose UI cut is the interface font (renamed Better Sans). Their licences are in
[THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).

## License

[MIT](LICENSE)
