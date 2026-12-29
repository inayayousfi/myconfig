# Games

This document describes the `games` module of the InayOS desktop profile, `crates/modules/src/games.rs`.

The module installs the game launchers: Steam, the official Epic Games launcher, Heroic for GOG and Epic games, and Lutris. MangoHud shows the frame rate over a game that asks for it.

## Windows games

Windows games run through Proton. The versions of Proton are in one folder, `~/.local/share/Steam/compatibilitytools.d`, where Steam, Heroic, Lutris and `umu-run` find them. The Epic Games launcher uses its own Proton.

ProtonPlus manages that folder. In its window, choose Steam to add or remove a version. Its Lutris target installs into a folder of Lutris that the other launchers do not read.

The module installs one version, `Proton-GE Latest`. `inayos-update` updates it in place, under the same name. A game that a newer Proton breaks can use a numbered version, added in ProtonPlus and chosen in the game's settings; updates leave numbered versions alone.

`Proton-GE Latest` is the default of Heroic and Lutris. Steam uses Valve's Proton unless a game's properties name another version. A default changed in a launcher stays when the module runs again.

ProtonPlus works on the Steam folder only when `steamclient.dll` and `steamclient64.dll` are in it, which Steam downloads at its first start. Before that start, the module creates both files empty while ProtonPlus runs, and deletes them afterwards.

## Order

The module comes after `drivers`. Steam needs a Vulkan driver, and pacman picks the first one of its list when none is installed.
