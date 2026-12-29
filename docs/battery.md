# Battery

This document describes the `battery` module of the InayOS desktop profile, `crates/modules/src/battery.rs`, its files in `dotfiles/assets/battery`, and the `inayos-low-battery` program in `apps/low-battery`.

The module makes a laptop battery last more years, and keeps a low battery from ending in a sudden power loss. UPower, the system service that watches the batteries, does the first and the last of these jobs:

- **Charge limit.** The battery stops charging at about 80 %. The machine's firmware decides the exact level, and a machine whose firmware has no limit charges to 100 %. Plasma's power settings turn the limit off and on, and the module leaves that choice alone when it runs again.
- **Warnings.** `inayos-low-battery` shows a notification every two minutes below 20 %, and every minute below 10 %, while nothing charges the battery. Plugging in the charger closes it.
- **Power-off.** At 2 %, UPower powers the system off cleanly. It does so with or without an open session. Open programs lose what was not saved.

`inayos-low-battery` reads the percentage from UPower, so the warnings and the power-off agree. It runs as the user unit `inayos-low-battery.service` with the graphical session, and exits at once on a machine without a battery.

Plasma has its own critical level, 5 %, where it would put the computer to sleep. A sleeping computer keeps using its battery and UPower does not run in it, so the module sets Plasma to only show its message there. Do not give Plasma an action back while UPower owns the power-off.
