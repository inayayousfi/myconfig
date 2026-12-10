# Helium

This document describes the `helium` module, `crates/modules/src/helium.rs`.

Helium is a Chromium browser, packaged in the AUR as `helium-browser-bin`. The module installs it on CachyOS and keeps the look and behaviour chosen in its settings.

Helium does not have a configuration file that can be stowed. Its settings are one JSON file, `~/.config/net.imput.helium/Default/Preferences`, which Helium rewrites whole while it runs and once more as it exits. A link there would be replaced by a plain file at the first change. The module therefore writes the chosen keys into that file with `ctx.set` on a `Setting::JsonKey`, which records the previous value of each key in `state.json`, so `myconfig remove` puts them back.

The keys the module holds:

- `helium.browser.zen_mode`, `layout`, `centered_location_bar`, `minimal_location_bar`, `vertical_right_aligned` and `zen_mode_top_chrome_pinned`: the zen layout, with the tabs in a sidebar on the left and the location bar floating over the page.
- `helium.browser.new_tab_next_to_active` and `rounded_frame`: a new tab opens beside the current one, and the page has no rounded corners.
- `browser.custom_chrome_frame`: Helium draws its own window frame instead of the system one.
- `vertical_tabs.expand_on_hover` and `vertical_tabs.uncollapsed_width`: the sidebar, shown at 200 pixels.
- `browser.show_home_button` and `download.prompt_for_download`.
- `session.restore_on_startup`, `1`: the previous session comes back at each start.
- `enable_do_not_track` and `helium.global_privacy_control`: both privacy signals are sent.
- `extensions.theme.system_theme`, `2`: the colours of the Qt theme, which on this desktop is the Lilas scheme. Chromium's own choice of a system theme is `0`, and Helium stops Chromium from taking it from the desktop, so `2` stays.
- `extensions.ui.developer_mode` and `extensions.pinned_by_default`: the extensions page keeps its developer mode on, and a newly installed extension does not appear on the toolbar by itself, which Helium does by default.

Because Helium writes the file itself, the module refuses to install while Helium runs, reading its singleton lock, `~/.config/net.imput.helium/SingletonLock`, which names the running process. Close Helium, then install again. `verify` reports the keys that differ.

A setting named with dots reaches a nested key, so `helium.browser.zen_mode` is the `zen_mode` key of the `browser` object of the `helium` object, and the keys beside it stay as they are.
