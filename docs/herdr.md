# Herdr

This document describes the Herdr modules, `crates/modules/src/herdr.rs`, and the `herdr` package.

[Herdr](https://herdr.dev) has two programs. herdr-core, whose command is `hc`, is a background server that keeps terminals and agents running while no window shows them. The Herdr app is a desktop window on top of it, and it reaches the herdr-core of other machines over SSH.

The `herdr-core` module installs herdr-core on every Linux profile. Arch and CachyOS install the AUR package `herdr-core-bin`. The Ubuntu Devbox profile installs Herdr's release archive through `crates/modules/src/release_archive.rs`, checked against the SHA-256 pinned in the module, and links `herdr-core` and `hc` into `~/.local/bin`.

The `herdr` module installs the app, the AUR package `herdr-app-bin`, on CachyOS only. It stows the `herdr` package into `~/.config/herdr-app`:

- `settings.json` turns telemetry off and sets the Lilas theme and the BlexMono font for every layout that leaves them unset.
- `themes/lilas.json` holds the terminal palette and the panel colors from `stylesheet.md` at the repository root.
- `layouts/inayos.json` is the window: the theme, the font, window blur and one see-through background, the KDE window color at 85% opacity, shared by the terminals and the gaps. The terminals and Herdr's Files and Changes panel take the whole window. There is no tab bar and no pane header. A thin strip at the left edge and a hidden column beside it hold the explorer mod, the scrollbar stands at the right edge, and two thin bands at the top and bottom move the window when dragged.
- `mods/inayos-explorer` is the explorer. Its strip shows the explorer column when the pointer reaches the left edge, which narrows the terminals until the pointer leaves it, and lights up in the status color when an agent of a space you are not looking at waits for you or has finished. The explorer lists the spaces in alphabetical order, each with its terminals, and a click goes to one. An agent that waits for you or has finished is marked in words on its row and on its space's row. It moves Herdr's own spaces into that order so that the keys for the next and previous space follow it. Under the pointer, a space's row shows a new-tab button and a terminal's row shows split, zoom and close buttons. The field at the top opens the command palette, and the Actions menu holds the other actions. `inayos-explorer.open` opens it as the pointer does.
- `mods/inayos-scrollbar` is the scrollbar of the focused terminal, always shown at the right edge of the window. In a terminal with history, it shows the position, and a click or a drag goes there. A full-screen program such as Claude Code or Neovim scrolls itself and does not tell Herdr its position: the thumb then rests in the middle, and pulling it up or down sends Page Up or Page Down until it is released, faster the further it is pulled. `settings.json` turns off Herdr's own terminal scrollbar, which disappears in these programs.
- `keys.json` holds Herdr's default shortcuts plus Ctrl+B, which opens the `leader` mod.
- `mods/leader` is a leader key in the tmux way: after Ctrl+B, one key runs one action, with nothing to hold. `b` opens Herdr's Go to menu, `t` opens a tab, `=` and `-` split right and down, `x` closes the pane, `f` zooms it, `h` `j` `k` `l` move between panes, `n` and `p` go to the next and previous tab, `1` to `9` go to a tab, the up and down arrows go to the previous and next agent, and Space opens the command palette. Ctrl+B again sends a real Ctrl+B to the terminal, and Esc cancels. The list of keys shows after half a second, as which-key does. On an AZERTY layout, the digit row and the `)` key do what they do at the same place on a US layout.

Herdr keeps its own shortcuts up to date only while `keys.json` is untouched, so a shortcut that a new Herdr release adds must be copied into the package by hand.

Herdr asks for window blur only through KDE's `org_kde_kwin_blur` protocol. KWin in Plasma 6.8 offers `ext_background_effect_manager_v1` instead, so the window stays see-through without blur.

Herdr moves the app's window only from a layout block marked `window_drag`, never from a window opened over the terminals, so the explorer is a layout column. A press on its empty parts moves the window, and a double press maximizes it. It does not offer the right-click menus, dragging to reorder, or sub-agents of Herdr's own lists.

Herdr replaces its own layouts, themes and mods on every start, and writes type files into every mod folder. `~/.config/herdr-app`, its `layouts`, `themes` and `mods` folders and each mod folder of the package stay real directories. Herdr writes its settings through the links, so a change made in its settings screen lands in the deployed package.

Herdr keeps the shown layout in `shared.json`, beside its other shared state. The module sets its `layout` key to `inayos`, and `remove` puts back the earlier value.

Right-clicks in a Herdr terminal open Herdr's menu unless the terminal carries the label `herdr.right-click=program`. The Zsh plugin sets that label in every Herdr shell, so programs that use the mouse, such as Neovim, receive right-clicks. Shift+right-click always opens Herdr's menu.

The `ai` package ships the `herdr` agent skill, which tells agents to run helpers, background tasks and long commands through `hc` when they run inside Herdr.
