# KDE Plasma

This document describes the KDE Plasma setup of the InayOS desktop profile: the `kde-plasma` module in `crates/modules/src/kde_plasma.rs` and the `plasma` dotfile package.

## Packages

The module installs the Plasma desktop package by package instead of through `plasma-meta`: every package that `plasma-meta` holds except `plasma-browser-integration`, plus `plasma-disks`, `drkonqi` and `flatpak-kcm`. `verify` fails when one is missing.

The module enables Plasma Login Manager, `plasmalogin.service`, without starting it, so the installed system boots to its login screen. `verify` fails when it is not enabled. The `printing` module adds CUPS with KDE's printer settings.

## Theme and settings

The module applies the `inayos.desktop` global theme of the `plasma` package with personal settings: the Lilas color scheme, the pink accent color, IBM Plex fonts, the MacTahoe cursor, input settings and window rules. The theme holds a copy of Breeze Dark's `contents/defaults`, so it applies Breeze Dark's colors, icons, styles and splash screen, and its default layout is the InayOS panel layout.

The `plasma` package installs the Lilas color scheme, a dark lilac scheme that replaces the blue-grey of Breeze Dark. The module applies it after the global theme, because the global theme applies the Breeze Dark colors, and applies the accent after the scheme, because the accent recolors it. Its colors come from the desktop video and from the user's preference for pastel mint and lilac:

| Role                              | Color     |
| --------------------------------- | --------- |
| Window background                 | `#241c33` |
| Lists and text areas              | `#1c1528` |
| Buttons, headers and title bars   | `#2e2442` |
| Text                              | `#f1e8f8` |
| Secondary text                    | `#b8a7cc` |
| Lilac, for focus and active items | `#b296cc` |
| Mint, for positive messages       | `#9ee6c8` |
| Orange, for warnings              | `#ffb38a` |
| Pink, for errors                  | `#ff6b8b` |
| Sky blue, for links               | `#9cc8f0` |
| Accent, for selection             | `#ff4ead` |

Breeze draws menus at 80% opacity, and KWin blurs what shows behind them. The blur strength is 3 out of 15, so the wallpaper stays recognizable behind the bars and menus.

Meta+Left and Meta+Right switch to the desktop on the left or right, and Meta+Up opens Overview, as Control and the arrows do on macOS. Windows stay maximized, so these keys no longer tile a window to a side, and Meta+W no longer opens Overview. The Kanata key that opened Overview sends Meta+Up. KWin rewrites the label of each shortcut in the session's language, so `verify` compares only the keys.

KRunner opens in the middle of the screen instead of under the top edge, and completes what you type from its history at once. Dolphin hides its menu bar. The open and save dialogs show hidden files in a detailed tree, with folders first.

The session uses a US keyboard layout whose right Alt key is the Compose key: press and release it, then type a sequence such as `'` `e` for é. The login and lock screens keep the system layout from `localectl`.

The interface uses IBM Plex Sans and the fixed-width font is BlexMono Nerd Font Mono, the IBM Plex Mono copy with Nerd Font icons. The `plasma` package's fontconfig file makes IBM Plex Sans, IBM Plex Serif and BlexMono Nerd Font Mono the defaults for programs that ask for sans-serif, serif or monospace text. The module also installs Noto CJK, because the IBM Plex fonts have no Chinese, Japanese or Korean characters.

The same file smooths text with the panel's red, green and blue subpixels and aligns glyphs slightly to the pixel grid. Its `environment.d` file sets `FREETYPE_PROPERTIES` for the session so that FreeType darkens thin strokes at small sizes, which fills text out on a screen of about 110 to 140 pixels per inch. FreeType darkens only CFF fonts such as IBM Plex Sans and Serif, and fonts its autohinter aligns, so BlexMono, a TrueType font, keeps its strokes. The user chose this rendering over grayscale smoothing with stronger alignment after comparing both. Subpixel smoothing has no effect on a see-through background, GTK 4 ignores it, and a program that draws its own text, such as Herdr, may ignore both settings. `verify` fails when sans-serif text does not resolve to subpixel smoothing.

## Display scale

`inayos-display-scale` gives every connected display the scale that KWin would choose for a display it has never seen, times the user's preference. The size a person perceives depends on the display's physical size, which the display reports, and on the distance to the eyes, which nothing measures. KWin's `OutputConfigurationStore::chooseScale` therefore assumes a target density for each kind of display: 125 pixels per inch for a laptop panel, 130 for a tablet, 135 for a phone, 96 for an external display and 30.5 for one over 500 mm tall, taken as a television. It divides the display's density by that target on each axis, keeps at least 800 logical pixels (360 on a phone, 720 on a tablet), takes the smaller axis, rounds to the nearest 5 %, turns anything below 120 % into 100 % and snaps to a whole scale within 0.06. The script copies that function and multiplies KWin's estimate by the preference before rounding.

The preference, 1.10, is the script's only own value. It comes from the user's eye: the user zoomed 25 % on both a laptop panel of 141 pixels per inch and a 27-inch display of 109 pixels per inch, where KWin's unrounded estimate is 1.13 on each, and 1.25 ÷ 1.13 ≈ 1.10. Both displays get 125 %. An earlier version assumed viewing distances of 60 and 71 cm instead; the user rejected values that stand for facts nobody measured. A display that reports no physical size, such as a projector or a virtual display, keeps its scale.

The user service `inayos-display-scale.service` runs it at each Plasma login, and the KWin script `inayos-panels` runs it before the panel layout when displays change. It sets each display again every time, so a scale chosen by hand in the system settings lasts only until the next login or display change. KWin keeps the scales in `~/.config/kwinoutputconfig.json`, which the module records before the first run so that `remove` puts the earlier scales back.

## Cursor

The pointer is MacTahoe Cursors, the rounded macOS Tahoe pointer from [vinceliuice's MacTahoe icon theme](https://github.com/vinceliuice/MacTahoe-icon-theme/tree/main/cursors), under the GPL-3.0 license that the theme folder carries. It replaces the Breeze pointer at size 32: MacTahoe draws a smaller arrow than Breeze at the same size, and at 32 its arrow is a little larger than the Breeze arrow at 24.

The theme is not in the Arch repositories. The repository keeps it, already built, in `dotfiles/assets/kde-plasma/cursors/mactahoe-cursors.tar.xz`: an archive keeps the links between cursor names, which the embedded files would turn into copies, and it weighs 350 KB instead of 28 MB. The module unpacks it into `/usr/share/icons/MacTahoe-cursors`, because Plasma's cursor tool does not look in `~/.local/share/icons`, and `remove` deletes that folder. `verify` fails when the folder lacks its default cursor.

The archive comes from commit `839848b9a8a38a92a6936e30c4abe35cc6f2546d` of that repository, with two fixes:

- The theme folder holds `dist/`, then `src/scalable/` as `cursors_scalable/`, then each SVG that `src/cursorSVG` names and the `progress` and `wait` frames, as the `cursors/install.sh` script means to. The script itself deletes the folder before each cursor, so it leaves only the last SVG, and KWin, which draws the SVG cursors, then shows no MacTahoe cursor.
- Each SVG cursor takes the hotspot of its bitmap cursor's 32-pixel image, since the SVGs are drawn on a 32-unit canvas. The hotspots of `src/scalable/` come from another theme and put the click about a pixel off the arrow tip.
- The hand's hotspot sits on its fingertip, at 13.5 by 7.5 on the 32-unit canvas, in the SVG cursors and at every size of the bitmap cursor. The theme puts it at 16 by 6, where a centered hand would have its fingertip, so the click landed about three pixels right of the finger and two above it.

## Wallpapers

The desktop and the lock screen play muted, looping videos through the Smart Video Wallpaper Reborn plugin, which the module installs from the AUR with the FFmpeg backend of Qt Multimedia.

`dotfiles/assets/wallpapers/` keeps the videos as downloaded from MoeWalls, in 3840 by 2160 pixels, so they stay sharp on any display. A copy scaled to one display looked blurred on a larger one. The binary embeds them, and the module copies them to `~/.local/share/wallpapers/inayos/`.

The desktop plays `anime-cat-girl-lying-down-in-bed.mp4`. The layout script sets it on every desktop the first time it runs, together with the plugin and its battery threshold, so a wallpaper the user picks later stays. The video pauses behind a maximized or fullscreen window and on battery below 30%.

The lock screen plays `lofi-pink-town.mp4`. The module sets it in `kscreenlockerrc` on every install, and `verify` checks it.

## Panel layout

The `plasma` package owns the panel layout, the file `contents/layouts/org.kde.plasma.desktop-layout.js` of the `inayos.desktop` global theme in `~/.local/share/plasma/look-and-feel`. `inayos-plasma-layout` sends it to Plasma. The layout gives every display a top bar and a dock. The top bar holds a KDE session menu (the `inayos.session` widget), the global menu, the tray and the clock. The dock holds a one-click Overview icon and the task icons. The Overview icon, `inayos-overview`, draws a row of desktops above windows of different sizes in the bar's text color, at the size of an application icon. A new dock pins Overview, Helium and Herdr. A rebuilt dock keeps its own pins, except that the pins of T3 Code, VSCodium and Ghostty make way for one Herdr pin, and Chrome's pin makes way for Helium. Every dock drops the pins of LyX and Qalculate, which the profile no longer installs. The task widget shows a blank icon for a pin whose application is missing, so the InayOS desktop profile installs each pinned application.

The session menu shows a one-color Tux in the bar's text color. The drawing comes from CachyOS's char-white icon theme, which is GPL, so the widget is GPL. Its labels reuse the translations that KDE installs, so the widget stores no text in any language and follows the system language.

The tray keeps every Plasma widget in its popup, so the bar shows only the icons of applications.

The first run replaces every existing panel. Later runs add bars for new displays and reset the managed ones. `inayos-plasma-layout.service` runs the command at each Plasma login. Plasma accepts scripts before it has loaded its desktops, and loses the panels that such a script makes, so the command first waits until a desktop exists.

The install also runs the command, which changes the panels only while Plasma runs. In installer mode the install does not run it.

When Plasma starts without a panel file, `plasma-org.kde.plasma.desktop-appletsrc`, it runs the default layout of the global theme that `kdeglobals` names, so a new user's first login builds the bars and the dock from the same file. Installer mode never creates the panel file, because a file with desktops in it skips the default layout. In that run Plasma's output only reaches its debug log, so when a widget is missing or the script fails, the layout loads Plasma's own default panel instead of leaving the desktop without panels. The layout command and its service then add bars for displays plugged in later, because Plasma adds desktops, not panels, for a new display.

The layout marks the bars it manages with the panel keys `inayosRole`, `inayosScreen` and `inayosLayoutVersion`. It also counts a bar that myconfig, the earlier name of InayOS, marked with `myconfigRole`, `myconfigScreen` and `myconfigLayoutVersion` as managed, and writes the new keys on it. Such a dock keeps its pins, and its Overview pin moves from `myconfig-overview.desktop` to `inayos-overview.desktop`. Its top bar still holds the `myconfig.session` widget, so the layout fills the top bar again.

The module records the panel file before the first run. Plasma keeps its panels in memory and saves them when it stops, so `remove` stops a running Plasma shell, restores the recorded file, and starts the shell again.

## Bar behavior

On a display that shows a fullscreen window or a window maximized in both directions, the top bar hides, and the window takes the whole height. Elsewhere the top bar stays visible. The dock stays hidden until the pointer reaches the bottom edge.

The top bar reserves no space on the screen: windows go below it, so switching desktops never resizes them. A window that would sit under the bar moves down just below it when it opens, when it is dropped there, and when it leaves the maximized, fullscreen or Keep Above state. Windows set to Keep Above are left where they are and show over the bar, so a picture-in-picture window can sit in a top corner.

The KWin script `inayos-panels` handles this behavior. It shows a hidden bar while the pointer is at its screen edge, within two pixels, so a click in the last pixels of a fullscreen window still reaches the window, and hides it again once the pointer and the bar's menus are gone. It starts `inayos-plasma-layout.service` when displays change, and it closes Overview after a desktop switch.

Plasma 6.8 crashes when a panel of an unplugged display is changed, so both scripts leave those panels alone.
