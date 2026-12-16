// The explorer, in two roles. As the thin strip at the window's left edge, it shows the
// explorer column when the pointer reaches it, and lights up when an agent of another space
// needs you. As the explorer column, it lists the spaces in alphabetical order with their
// terminals, and keeps every action behind its "⋯" button.
import { View, div, svg, image } from "gpui-kit";
import { v_flex, h_flex } from "gpui-base";
import {
  theme, run, spaces, panes, props, layout, home, shared, nextCommand,
  setAgentOrder, openOverlay, window,
} from "herdr";

function find(node, id) {
  if (node?.id === id) return node;
  for (const child of node?.children ?? []) {
    const found = find(child, id);
    if (found) return found;
  }
  return null;
}

const icon = (name) => `mods/workspace-chrome/${name}.svg`;
const MARGIN = 8;

const clean = (s) => (s ?? "").replace(/^[^\p{L}\p{N}\p{Ps}\p{Pi}]+/u, "").trim();
const stop = (_e, cx) => cx.stop_propagation();
// The spaces mod's avatar colors, in the stylesheet's pastels.
const MARK = { ansi6: "#8fe3ef", ansi3: "#ffb38a", ansi4: "#9cc8f0", ansi5: "#b296cc", ansi2: "#9ee6c8", ansi1: "#f1c6dd" };

// Herdr keeps this computer's spaces first, then each machine's, and space.move stays
// inside a machine's block: sort by name within it. Herdr's script engine has no Intl.
const byName = (a, b) => a.toLowerCase().localeCompare(b.toLowerCase());
const sorted = (sp) => [...sp].sort((a, b) =>
  (a.machine === null ? 0 : 1) - (b.machine === null ? 0 : 1)
  || byName(a.machine ?? "", b.machine ?? "") || byName(a.name, b.name));

// Each space's terminals, in tab order then pane order.
const terminalsOf = (space, ps) => space.tabs.flatMap(tab => ps.filter(p => p.tab === tab.id && p.terminal));

// The explorer is the layout's hidden `explorer` column. Being a layout block, its empty
// parts move the app's window, which Herdr does not allow from a window over the terminals.
// The column has no opening or closing animation: Herdr cannot animate a layout block's
// width, and sizing it step by step would resize the terminals at every step.
const openExplorer = () => run("layout.show", { id: "explorer" });

class Strip {
  // Puts Herdr's own space order in the alphabetical order, so the keys that go to the
  // next space follow the explorer. A move can lose a sync conflict: the same batch is
  // sent again only after a second, which also stops a refused move from looping.
  static order(view, sp, target) {
    const order = sp.map(s => s.id), ids = target.map(s => s.id);
    if (order.every((id, i) => id === ids[i])) { view.ordering = null; return; }
    const key = JSON.stringify([order, ids]);
    if (view.ordering?.key === key && Date.now() - view.ordering.at < 1000) return;
    view.ordering = { key, at: Date.now() };
    for (let i = 0; i < ids.length; i++) {
      const from = order.indexOf(ids[i]);
      if (from === i) continue;
      run("space.move", { id: ids[i], index: i + 1 });
      order.splice(i, 0, order.splice(from, 1)[0]);
    }
  }

  static render(view) {
    const t = theme(), sp = spaces(), shown = sorted(sp), ps = panes();
    Strip.order(view, sp, shown);
    setAgentOrder(shown.flatMap(s => terminalsOf(s, ps)).filter(p => p.status).map(p => p.terminal));
    // A space you are not looking at, with an agent waiting for you, else one that finished.
    const away = sp.filter(s => !s.active);
    const lit = away.some(s => s.status === "blocked") ? t.blocked : away.some(s => s.status === "done") ? t.done : null;
    return div().id("explorer-edge").size_full()
      .on_hover((hovered) => { if (hovered) openExplorer(); })
      .child(div().w(4).h_full().when(Boolean(lit), el => el.bg(lit)));
  }
}

class Explorer {
  static render(view) {
    const t = theme(), ps = panes(), w = window(), colors = shared("space.colors") ?? {};
    // Actions leave the explorer open: only the pointer leaving it hides it.
    const act = (f) => (_e, cx) => { cx.stop_propagation(); f(); };
    // An agent that waits for you or has finished says so in words, on its row and on its
    // space's row, so that the lit edge strip leads somewhere.
    const NEEDS = { blocked: "needs you", done: "done" };
    const pill = (s) => NEEDS[s] ? div().flex_none().px(6).py(1).rounded(4).bg(t[s]).text_size(11).font_semibold()
      .text_color("#1c1528").child(NEEDS[s]) : null;
    const status = (s) => s === "working" ? svg(icon("spinner")).size(11).text_color(t.working).spin(900) : pill(s);
    const control = (el) => el.cursor_pointer().hover(s => s.bg(t.hover)).on_mouse_down("left", stop);
    const ghost = (id, glyph, tip, action) => control(div().id(id).size(26).rounded(6).flex().items_center().justify_center()
      .text_color(t.dim).tooltip(tip).on_click(action)).child(glyph);

    const bar = h_flex().h(36).px(8).items_center().gap(2)
      .child(div().flex_1())
      .when(Boolean(w?.buttons), el => el
        .child(ghost("minimize", svg(icon("minus")).size(13), "Minimize", act(() => run("window.minimize"))))
        .child(ghost("maximize", svg(icon("square")).size(11), "Maximize", act(() => run("window.maximize"))))
        .child(ghost("close-window", svg(icon("x")).size(13), "Close", act(() => run("window.close")))));

    const search = control(h_flex().id("goto").mx(10).h(32).px(10).gap(8).items_center().rounded(8)
      .bg(t.input).border(1).border_color(t.border).text_color(t.dim)
      .on_click(act(() => run("app.palette"))))
      .child(svg(icon("search")).size(13))
      .child(div().flex_1().child("Run a command…"))
      .child(div().px(6).py(1).rounded(4).bg(t.hover).text_size(11).text_color(t.muted).child("Ctrl ⇧ P"));

    const header = h_flex().h(28).mt(14).pl(16).pr(10).items_center().text_size(11.5).font_semibold().text_color(t.dim)
      .child(div().flex_1().child("Spaces"))
      .child(ghost("space-new", svg(icon("plus")).size(13), "New space", act(() => run("space.new"))));

    const spaceRow = (s, first) => {
      const c = colors[s.id] ?? "ansi6", fill = c.startsWith("#") ? c : (MARK[c] ?? t[c]);
      const branch = s.branch && s.branch !== "main" && s.branch !== "master" ? s.branch : null;
      return control(h_flex().id(`space-${s.id}`).h(30).mx(6).when(!first, el => el.mt(8)).pl(10).pr(view.hotSpace === s.id ? 4 : 10).gap(10).items_center().rounded(6)
        .text_color(t.foreground).when(s.active, el => el.bg(t.selected))
        .on_hover((inside, cx) => {
          if (inside) view.hotSpace = s.id;
          else if (view.hotSpace === s.id) view.hotSpace = null;
          cx.notify();
        })
        .on_click(act(() => run("space.select", { id: s.id }))))
        .child(div().size(8).flex_none().rounded_full().bg(fill))
        .child(div().flex_1().min_w(0).truncate().font_semibold().child(s.name))
        .when(Boolean(branch), el => el.child(div().flex_none().max_w(110).truncate().text_size(11.5).text_color(t.dim).child(branch)))
        .when(Boolean(pill(s.status)), el => el.child(pill(s.status)))
        .when(view.hotSpace === s.id, el => el
          .child(ghost(`tab-new-${s.id}`, svg(icon("plus")).size(13), "New tab", act(() => run("tab.new", { space: s.id })))));
    };

    // The terminals of one tab, its splits, touch; a small gap starts the next tab.
    const terminalRow = (s, p, newTab) => {
      const prog = p.program;
      const glyph = prog?.icon ? (prog.tint ? svg(prog.icon).size(14).text_color(t.dim) : image(prog.icon).size(14)) : div().size(14);
      const label = p.name || (prog.agent ? clean(p.title) || prog.name : prog.name);
      // A shell's title repeats user@host before its folder: show the folder alone.
      const folder = p.cwd ? (p.cwd.startsWith(home()) ? "~" + p.cwd.slice(home().length) : p.cwd) : null;
      const detail = p.name || prog.agent ? null : prog.shell ? folder : p.title && p.title !== prog.name ? clean(p.title) : null;
      const here = s.active && p.focused, hot = view.hot === p.pane;
      // Hovering one split highlights every split of its tab.
      const linked = ps.find(x => x.pane === view.hot)?.tab === p.tab;
      // The pane's own actions show while the pointer is on its row.
      const tool = (glyph, tip, name, args = {}) => ghost(`${glyph}-${p.pane}`, svg(`mods/pane/${glyph}.svg`).size(12), tip,
        act(() => run(name, { pane: p.pane, ...args })));
      const tools = h_flex().flex_none()
        .child(tool("split-right", "Split right", "pane.split", { direction: "right" }))
        .child(tool("split-down", "Split down", "pane.split", { direction: "down" }))
        .child(tool(p.zoomed ? "unzoom" : "zoom", p.zoomed ? "Restore" : "Full screen", "pane.zoom"))
        .child(tool("close", "Close", "pane.close"));
      return control(h_flex().id(`pane-${p.pane}`).h(28).mx(6).when(newTab, el => el.mt(4)).pl(28).pr(hot ? 4 : 10).gap(8).items_center().rounded(6)
        .text_color(here ? t.foreground : t.muted).when(here, el => el.bg(t.selected)).when(linked, el => el.bg(t.hover))
        .on_hover((inside, cx) => {
          if (inside) view.hot = p.pane;
          else if (view.hot === p.pane) view.hot = null;
          cx.notify();
        })
        .on_click(act(() => run("pane.focus", { pane: p.pane }))))
        .child(div().flex_none().child(glyph))
        // The label gives way to the buttons and the status: it is cut short rather than them.
        .child(div().flex_shrink_1().min_w(0).max_w(detail && !hot ? 110 : 210).truncate().child(label))
        .child(div().flex_1().min_w(0).truncate().text_size(12).text_color(t.dim).child(hot ? "" : detail ?? ""))
        .when(hot, el => el.child(tools.flex_shrink_0()))
        .when(!hot && Boolean(status(p.status)), el => el.child(status(p.status)));
    };

    const tree = sorted(spaces()).flatMap((s, i) => [spaceRow(s, i === 0),
      ...terminalsOf(s, ps).map((p, j, all) => terminalRow(s, p, j > 0 && all[j - 1].tab !== p.tab))]);

    const ACTIONS = [
      ["New tab", "plus", () => openOverlay({ mod: "new-menu", kind: "popup", width: 250, height: 512 })],
      ["Go to…", "search", () => run("mod.open", { name: "picker" })],
      ["Split right", "panel-right", () => run("pane.split", { direction: "right" })],
      ["Split down", "panel-bottom", () => run("pane.split", { direction: "down" })],
      ["Files", "files", () => Explorer.panel("files")],
      ["Changes", "git-compare", () => Explorer.panel("changes")],
      ["Settings", "settings", () => run("app.settings")],
    ];
    const menu = v_flex().mx(6).mb(4).p(4).gap(1).rounded(8).bg(t.input).children(ACTIONS.map(([label, glyph, f]) =>
      control(h_flex().id(`action-${glyph}`).h(28).px(10).gap(10).items_center().rounded(6).text_color(t.muted).on_click(act(f)))
        .child(svg(icon(glyph)).size(14)).child(label)));
    const foot = h_flex().h(44).px(10).items_center().border_t(1).border_color(t.border)
      .child(control(h_flex().id("more").h(28).px(8).gap(8).items_center().rounded(6).text_color(t.dim)
        .when(Boolean(view.menu), el => el.bg(t.selected).text_color(t.foreground))
        .on_click((_e, cx) => { view.menu = !view.menu; cx.notify(); }))
        .child(div().text_size(16).child("⋯")).child(div().text_size(12.5).child("Actions")));

    // Presses that no control stops reach the block, which moves the window.
    return div().id("explorer-frame").size_full().p(MARGIN)
      .on_hover((inside) => { if (!inside) run("layout.hide", { id: "explorer" }); })
      .child(v_flex().id("explorer").size_full().rounded(12).bg(t.popover).border(1).border_color(t.border).shadow_lg()
        .text_size(13).overflow_hidden()
        .child(bar).child(search).child(header)
        .child(v_flex().id("explorer-tree").flex_1().min_h(0).overflow_y_scroll().pb(8).children(tree))
        .when(Boolean(view.menu), el => el.child(menu))
        .child(foot));
  }

  // Opens the side panel on one view, or closes it when that view already shows.
  static panel(id) {
    const root = layout(), panel = find(root, "panel"), body = find(root, "panel-body");
    if (panel && !panel.hidden && body?.active === id) run("layout.hide", { id: "panel" });
    else { run("layout.select", { stack: "panel-body", child: id }); run("layout.show", { id: "panel" }); }
  }
}

export default class ExplorerMod extends View {
  // The strip is always shown, so it also takes `myconfig-explorer.open`.
  init(props, cx) {
    if (props?.explorer) return;
    cx.spawn(async (cx) => {
      for (;;) {
        if (await nextCommand() === "open") openExplorer();
        cx.notify();
      }
    });
  }

  render() {
    return props()?.explorer ? Explorer.render(this) : Strip.render(this);
  }
}
