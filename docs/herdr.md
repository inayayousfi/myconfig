# Herdr

This document describes the Herdr modules, `crates/modules/src/herdr.rs`, and the `herdr` package.

[Herdr](https://herdr.dev) has two programs. herdr-core, whose command is `hc`, is a background server that keeps terminals and agents running while no window shows them. The Herdr app is a desktop window on top of it, and it reaches the herdr-core of other machines over SSH.

The `herdr-core` module installs herdr-core on every Linux profile. Arch and CachyOS install the AUR package `herdr-core-bin`. The Ubuntu Devbox profile installs Herdr's release archive through `crates/modules/src/release_archive.rs`, checked against the SHA-256 pinned in the module, and links `herdr-core` and `hc` into `~/.local/bin`.

The `herdr` module installs the app, the AUR package `herdr-app-bin`, on CachyOS only. It stows the `herdr` package into `~/.config/herdr-app`:

- `settings.json` turns telemetry off and sets the Lilas theme and the BlexMono font for every layout that leaves them unset.
- `themes/lilas.json` holds the terminal palette and the panel colors from `stylesheet.md` at the repository root.
- `layouts/myconfig.json` is the window: the theme, the font, window blur and one see-through background, the KDE window color at 85% opacity, shared by the terminals and the gaps. The tab bar and the left columns add a lilac tint that matches KDE title bars. The layout holds the three mods below around Herdr's tab block and its Files and Changes panel. A lone terminal has no pane frame or title line; the tab bar shows its folder.
- `mods/myconfig-drawer` is a drawer floating at the left edge. It lists the spaces in alphabetical order, each followed by its agents, and moves Herdr's own spaces into that order so that the keys for the next and previous space follow it. At rest only its edge column shows: each space's avatar and, a little to the right after a `└` tree corner, each agent's program icon with its status. Hovering slides out the space names and the agent titles over the terminals. It spans the window's height.
- `mods/myconfig-buttons` is a fixed column of icon buttons beside the drawer: go to, the command palette, new tab, split right and down, the Files and Changes panel, and settings.
- `mods/myconfig-tabs` is a copy of Herdr's `tabs` mod without its new-tab, Files and Changes buttons.
- `keys.json` holds Herdr's default shortcuts plus Ctrl+B, which opens the `leader` mod.
- `mods/leader` is a leader key in the tmux way: after Ctrl+B, one key runs one action, with nothing to hold. `b` opens Herdr's Go to menu, `t` opens a tab, `=` and `-` split right and down, `x` closes the pane, `f` zooms it, `h` `j` `k` `l` move between panes, `n` and `p` go to the next and previous tab, `1` to `9` go to a tab, the up and down arrows go to the previous and next agent, and Space opens the command palette. Ctrl+B again sends a real Ctrl+B to the terminal, and Esc cancels. The list of keys shows after half a second, as which-key does. On an AZERTY layout, the digit row and the `)` key do what they do at the same place on a US layout.

Herdr keeps its own shortcuts up to date only while `keys.json` is untouched, so a shortcut that a new Herdr release adds must be copied into the package by hand.

Herdr asks for window blur only through KDE's `org_kde_kwin_blur` protocol. KWin in Plasma 6.8 offers `ext_background_effect_manager_v1` instead, so the window stays see-through without blur.

Herdr's own spaces and agents lists draw only a numbered rail when narrow, and a floating block shows a single mod, so the drawer draws its own lists. It does not offer their right-click menus, dragging to reorder, or sub-agents. Herdr cuts the resting drawer at its peek width, so its right corners do not show.

Herdr replaces its own layouts, themes and mods on every start, and writes type files into every mod folder. `~/.config/herdr-app`, its `layouts`, `themes` and `mods` folders and each mod folder of the package stay real directories. Herdr writes its settings through the links, so a change made in its settings screen lands in the deployed package.

Herdr keeps the shown layout in `shared.json`, beside its other shared state. The module sets its `layout` key to `myconfig`, and `remove` puts back the earlier value.

Right-clicks in a Herdr terminal open Herdr's menu unless the terminal carries the label `herdr.right-click=program`. The Zsh plugin sets that label in every Herdr shell, so programs that use the mouse, such as Neovim, receive right-clicks. Shift+right-click always opens Herdr's menu.

The `ai` package ships the `herdr` agent skill, which tells agents to run helpers, background tasks and long commands through `hc` when they run inside Herdr.
