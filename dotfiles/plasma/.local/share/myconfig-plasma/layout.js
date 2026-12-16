// Raising this version rebuilds the bars that an older layout made.
const layoutVersion = "2";
// The layout command says whether it has applied this layout before, and
// whether the installer asks to pin the Overview icon again.
const firstRun = typeof myconfigFirstRun === "undefined" ? true : myconfigFirstRun;
const ensureOverview = typeof myconfigEnsureOverview === "undefined" ? false : myconfigEnsureOverview;

const overviewLauncher = "applications:myconfig-overview.desktop";
const herdrLauncher = "applications:herdr-app.desktop";
const heliumLauncher = "applications:helium.desktop";
// Every dock drops these pins, and the pin beside each takes its place.
const replacedLaunchers = [
    ["applications:t3code.desktop", herdrLauncher],
    ["applications:vscodium.desktop", herdrLauncher],
    ["applications:com.mitchellh.ghostty.desktop", herdrLauncher],
    ["applications:google-chrome.desktop", heliumLauncher],
];
// A new dock starts with these pins. The task widget shows a blank icon for a
// pin whose application is not installed, so each one needs a module that
// installs it.
const defaultLaunchers = [
    overviewLauncher,
    heliumLauncher,
    herdrLauncher,
];
// Every dock drops the pins of these applications, which the profile no longer
// installs, so that no blank icon stays behind.
const retiredLaunchers = [
    "applications:lyx.desktop",
    "applications:io.github.Qalculate.qalculate-qt.desktop",
];
// The kde-plasma module installs the video wallpaper plugin and the videos. The
// layout command passes the home directory, which the video path needs.
const home = typeof myconfigHome === "undefined" ? "" : myconfigHome;
const wallpaperPlugin = "luisbocanegra.smart.video.wallpaper.reborn";
const wallpaperVideo = `file://${home}/.local/share/wallpapers/myconfig/anime-cat-girl-lying-down-in-bed.mp4`;
// The video pauses below this battery level, and behind maximized windows.
const wallpaperPauseBatteryLevel = 30;
const topWidgetTypes = [
    "myconfig.session",
    "org.kde.plasma.appmenu",
    "org.kde.plasma.panelspacer",
    "org.kde.plasma.systemtray",
    "org.kde.plasma.digitalclock",
];
const dockWidgetTypes = [
    "org.kde.plasma.icontasks",
];

const missingWidgetTypes = topWidgetTypes.concat(dockWidgetTypes).filter(type => !knownWidgetTypes.includes(type));
if (missingWidgetTypes.length > 0) {
    print(`MYCONFIG_PLASMA_LAYOUT=missing:${missingWidgetTypes.join(",")}`);
} else {
    function readPanel(panel, key, fallback) {
        panel.currentConfigGroup = [];
        return String(panel.readConfig(key, fallback));
    }

    function markPanel(panel, role, screen) {
        panel.currentConfigGroup = [];
        panel.writeConfig("myconfigRole", role);
        panel.writeConfig("myconfigScreen", screen);
        panel.writeConfig("myconfigLayoutVersion", layoutVersion);
    }

    function hasWidgets(panel, types) {
        const widgets = panel.widgets();
        return widgets.length === types.length && widgets.every((widget, index) => widget.type === types[index]);
    }

    function tasksOf(panel) {
        return panel.widgets().find(widget => widget.type === "org.kde.plasma.icontasks");
    }

    function launchersIn(tasks) {
        if (!tasks) {
            return [];
        }
        tasks.currentConfigGroup = ["General"];
        return tasks.readConfig("launchers", []);
    }

    function launchersOf(panel) {
        return launchersIn(tasksOf(panel));
    }

    function withOverview(launchers) {
        return launchers.includes(overviewLauncher) ? launchers : [overviewLauncher].concat(launchers);
    }

    function withReplacements(launchers) {
        const kept = [];
        launchers.forEach(launcher => {
            const replaced = replacedLaunchers.find(pair => pair[0] === launcher);
            if (!replaced) {
                kept.push(launcher);
                return;
            }
            // The pin that replaces it keeps its place, once.
            if (kept.includes(replaced[1]) || launchers.includes(replaced[1])) {
                return;
            }
            kept.push(replaced[1]);
        });
        return kept;
    }

    function configureTasks(tasks, launchers) {
        tasks.currentConfigGroup = ["General"];
        tasks.writeConfig("launchers", launchers);
        tasks.writeConfig("showOnlyCurrentScreen", true);
        tasks.writeConfig("showOnlyCurrentActivity", true);
        tasks.writeConfig("showOnlyCurrentDesktop", false);
        tasks.writeConfig("fill", false);
    }

    // The tray keeps every Plasma widget in its popup, so the bar shows only
    // the icons of applications. A new tray does not know its widgets yet,
    // so every installed widget type goes in the hidden list: the tray
    // ignores the ones it does not hold.
    function configureTray(panel) {
        const tray = panel.widgets().find(widget => widget.type === "org.kde.plasma.systemtray");
        if (!tray) {
            return;
        }
        tray.currentConfigGroup = ["General"];
        const hidden = tray.readConfig("hiddenItems", []);
        const widgets = knownWidgetTypes
            .concat(tray.readConfig("knownItems", []), tray.readConfig("extraItems", []))
            .filter((type, index, all) => all.indexOf(type) === index && !hidden.includes(type));
        tray.writeConfig("hiddenItems", hidden.concat(widgets));
        tray.writeConfig("shownItems", tray.readConfig("shownItems", []).filter(item => !widgets.includes(item) && !hidden.includes(item)));
    }

    function fillTop(panel) {
        panel.widgets().slice().forEach(widget => widget.remove());
        topWidgetTypes.forEach(type => panel.addWidget(type));
    }

    // Plasma still lists a removed widget for a while, so a lookup by type
    // could find the old task widget: the new one is returned instead.
    function fillDock(panel, launchers) {
        panel.widgets().slice().forEach(widget => widget.remove());
        const tasks = panel.addWidget("org.kde.plasma.icontasks");
        configureTasks(tasks, launchers);
        return tasks;
    }

    function configureTop(panel, screen) {
        panel.screen = screen;
        panel.location = "top";
        panel.alignment = "left";
        panel.lengthMode = "fill";
        panel.height = 32;
        // The KWin script myconfig-panels switches the bar between these two
        // modes and does not learn about a run of this script, so a bar it
        // hid keeps hiding. The bar never reserves space.
        if (panel.hiding !== "autohide") {
            panel.hiding = "windowsgobelow";
        }
        panel.floating = false;
        panel.opacity = "translucent";
        markPanel(panel, "top", screen);
    }

    function configureDock(panel, screen) {
        panel.screen = screen;
        panel.location = "bottom";
        panel.alignment = "center";
        panel.lengthMode = "fit";
        panel.height = 48;
        panel.hiding = "autohide";
        panel.floating = true;
        panel.opacity = "translucent";
        markPanel(panel, "dock", screen);
    }

    const initialPanels = panels();
    const managed = initialPanels.filter(panel => readPanel(panel, "myconfigRole", "") !== "");
    // The first run replaces every panel, such as the ones an earlier theme made.
    const rebuildAll = firstRun && managed.length === 0;
    const retained = new Map();
    const stale = [];
    const oldLaunchers = new Map();
    // The pins of the distribution's own panels are dropped with them.
    if (!rebuildAll) {
        managed.forEach(panel => {
            const role = readPanel(panel, "myconfigRole", "");
            const screen = Number(readPanel(panel, "myconfigScreen", panel.screen));
            // Plasma keeps the panels of an unplugged display, and Plasma 6.8
            // crashes when such a panel is changed, so they are left alone.
            if (screen < 0 || screen >= screenCount) {
                return;
            }
            const key = `${role}:${screen}`;
            if ((role === "top" || role === "dock")
                && readPanel(panel, "myconfigLayoutVersion", "") === layoutVersion
                && !retained.has(key)) {
                retained.set(key, panel);
            } else {
                if (role === "dock" && !oldLaunchers.has(screen)) {
                    oldLaunchers.set(screen, launchersOf(panel));
                }
                stale.push(panel);
            }
        });
    }

    const created = [];
    try {
        for (let screen = 0; screen < screenCount; screen += 1) {
            let top = retained.get(`top:${screen}`);
            if (!top) {
                top = new Panel();
                created.push(top);
                fillTop(top);
            } else if (!hasWidgets(top, topWidgetTypes)) {
                fillTop(top);
            }
            configureTop(top, screen);
            configureTray(top);

            let dock = retained.get(`dock:${screen}`);
            let tasks;
            if (!dock) {
                dock = new Panel();
                created.push(dock);
                tasks = fillDock(dock, oldLaunchers.has(screen) ? withOverview(withReplacements(oldLaunchers.get(screen))) : defaultLaunchers);
            } else if (!hasWidgets(dock, dockWidgetTypes)) {
                tasks = fillDock(dock, launchersOf(dock));
            } else {
                tasks = tasksOf(dock);
            }
            const launchers = withReplacements(launchersIn(tasks)).filter(launcher => !retiredLaunchers.includes(launcher));
            configureTasks(tasks, ensureOverview ? withOverview(launchers) : launchers);
            configureDock(dock, screen);
        }

        (rebuildAll ? initialPanels : stale).forEach(panel => panel.remove());

        if (rebuildAll) {
            desktops().forEach(desktop => {
                desktop.wallpaperPlugin = wallpaperPlugin;
                desktop.currentConfigGroup = ["Wallpaper", wallpaperPlugin, "General"];
                desktop.writeConfig("VideoUrls", JSON.stringify([{ filename: wallpaperVideo, enabled: true, loop: true }]));
                desktop.writeConfig("PauseBatteryLevel", wallpaperPauseBatteryLevel);
            });
        }

        print(`MYCONFIG_PLASMA_LAYOUT=ok:version=${layoutVersion}:screens=${screenCount}`);
    } catch (error) {
        created.forEach(panel => panel.remove());
        print(`MYCONFIG_PLASMA_LAYOUT=error:${error}`);
    }
}
