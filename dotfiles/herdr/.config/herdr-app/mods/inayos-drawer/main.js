// A left-edge drawer of spaces in alphabetical order, each followed by its agents.
// At rest only the edge column shows: each space's avatar and each agent's icon with
// its status. Hovering slides out the names, agents set in under their space.
import { View, div, svg, image } from "gpui-kit";
import { v_flex, h_flex } from "gpui-base";
import { theme, run, spaces, agents, shared, setAgentOrder, settings } from "herdr";

// Herdr insets a float 12 px from the edge and frames it 5 px above and below.
const fullHeight = () => {
  const vp = globalThis.window?.viewport_size?.();
  return vp ? Math.max(200, vp.height / (settings().zoom ?? 1) - 2 * 12 - 10) : null;
};

const icon = (name) => `mods/workspace-chrome/${name}.svg`;
// The layout's peek shows 46 px of the edge column.
const EDGE = 48, NAMES = 210;
// The spaces mod's avatar colors, in the stylesheet's pastels.
const MARK = { ansi6: "#8fe3ef", ansi3: "#ffb38a", ansi4: "#9cc8f0", ansi5: "#b296cc", ansi2: "#9ee6c8", ansi1: "#f1c6dd" };
const clean = (s) => (s ?? "").replace(/^[^\p{L}\p{N}\p{Ps}\p{Pi}]+/u, "").trim();
const stop = (_e, cx) => cx.stop_propagation();
// Herdr keeps this computer's spaces first, then each machine's, and space.move stays
// inside a machine's block: sort by name within it.
// Herdr's script engine has no Intl, so names compare lowercased.
const byName = { compare: (a, b) => a.toLowerCase().localeCompare(b.toLowerCase()) };
const sorted = (sp) => [...sp].sort((a, b) =>
  (a.machine === null ? 0 : 1) - (b.machine === null ? 0 : 1)
  || byName.compare(a.machine ?? "", b.machine ?? "") || byName.compare(a.name, b.name));

export default class Drawer extends View {
  // Puts Herdr's own space order in the alphabetical order, so the keys that go to the
  // next space follow the drawer. A move can lose a sync conflict: the same batch is
  // sent again only after a second, which also stops a refused move from looping.
  order(sp, target) {
    const order = sp.map(s => s.id), ids = target.map(s => s.id);
    if (order.every((id, i) => id === ids[i])) { this.ordering = null; return; }
    const key = JSON.stringify([order, ids]);
    if (this.ordering?.key === key && Date.now() - this.ordering.at < 1000) return;
    this.ordering = { key, at: Date.now() };
    for (let i = 0; i < ids.length; i++) {
      const from = order.indexOf(ids[i]);
      if (from === i) continue;
      run("space.move", { id: ids[i], index: i + 1 });
      order.splice(i, 0, order.splice(from, 1)[0]);
    }
  }

  render() {
    const t = theme();
    // The edge cell keeps what must show at rest; the rest only shows when open.
    // At rest Herdr shows only the edge column, cut at its right: the active mark
    // stays a rounded square around the avatar so nothing looks sliced.
    // An agent row's mark sits a little right of its space's centered avatar, after a
    // small tree corner that says it belongs to the space above. Names stay aligned.
    const row = (id, active, action, edge, rest, sub = false) => h_flex().id(id).h(36).items_center().rounded(8).cursor_pointer()
      .text_color(active ? t.foreground : t.muted).hover(s => s.bg(t.hover))
      .on_mouse_down("left", stop).on_click(action)
      .child(h_flex().w(EDGE).h_full().flex_none().items_center().justify_center()
        .when(sub, el => el.child(div().w(10).flex_none().text_size(15).text_color(t.dim).child("└")))
        .child(div().size(sub ? 24 : 34).rounded(sub ? 6 : 8).flex().items_center().justify_center()
          .bg(active ? t.selected : "#00000000").child(edge)))
      .child(h_flex().w(NAMES).flex_none().min_w(0).gap(8).pl(14).pr(8).items_center().children(rest));
    const header = (label, extra) => h_flex().h(24).items_center().text_size(11.5).text_color(t.dim)
      .child(h_flex().w(EDGE).flex_none().justify_center().child(div().w(14).h(1).bg(t.border)))
      .child(h_flex().w(NAMES).pl(14).pr(8).items_center().child(div().flex_1().child(label)).when(Boolean(extra), el => el.child(extra)));
    const dot = (status) => status === "blocked" || status === "done" ? div().size(7).rounded_full().bg(t[status]) : null;

    const colors = shared("space.colors") ?? {};
    const spaceRow = (s) => {
      const c = colors[s.id] ?? "ansi6", fill = c.startsWith("#") ? c : (MARK[c] ?? t[c]);
      const mark = dot(s.status);
      const avatar = div().relative().size(22).rounded(6).bg(fill).flex().items_center().justify_center()
        .text_size(11.5).font_semibold().text_color("#1c1528").child([...s.name][0]?.toUpperCase() ?? "?")
        .when(Boolean(mark), el => el.child(mark.absolute().top(-2).right(-2)));
      return row(`space-${s.id}`, s.active, () => run("space.select", { id: s.id }), avatar,
        [div().flex_1().min_w(0).truncate().child(s.name)]);
    };
    const agentRow = (a) => {
      const p = a.program;
      const glyph = p?.icon ? (p.tint ? svg(p.icon).size(16).text_color(t.muted) : image(p.icon).size(16)) : div().size(16);
      const status = a.status === "working"
        ? svg(icon("spinner")).size(11).text_color(t.working).spin(900)
        : a.status === "blocked" || a.status === "done" ? div().size(7).rounded_full().bg(t[a.status]) : div().size(5).rounded_full().bg(t.idle);
      const edge = div().relative().size(18).flex().items_center().justify_center().child(glyph)
        .child(div().absolute().bottom(-3).right(-3).size(12).flex().items_center().justify_center().child(status));
      // The set-in guide line marks the agent as part of the space above it.
      return row(`agent-${a.address}`, a.focused, () => run("agent.focus", { terminal: a.address }), edge,
        [div().flex_1().min_w(0).truncate().text_color(t.dim).child(clean(a.title) || a.tab_name)], true);
    };

    const sp = spaces(), shown = sorted(sp);
    this.order(sp, shown);
    const list = agents();
    const under = (id) => list.filter(a => a.space === id);
    // An agent whose space is not listed still shows, after the spaces.
    const known = new Set(sp.map(s => s.id));
    const loose = list.filter(a => !known.has(a.space));
    const groups = shown.map(s => [s, under(s.id)]);
    setAgentOrder([...groups.flatMap(([, as]) => as), ...loose].map(a => a.address));
    const rows = [...groups.flatMap(([s, as]) => [spaceRow(s), ...as.map(agentRow)]), ...loose.map(agentRow)];

    const newSpace = div().id("space-new").size(20).flex().items_center().justify_center().rounded(5).cursor_pointer()
      .text_color(t.dim).hover(s => s.bg(t.hover).text_color(t.foreground)).tooltip("Nouvel espace")
      .on_mouse_down("left", stop).on_click(() => run("space.new")).child(svg(icon("plus")).size(13));

    const h = fullHeight();
    return v_flex().w(EDGE + NAMES).py(6).gap(2).text_size(13).when(h !== null, el => el.h(h))
      .child(header("Espaces", newSpace)).children(rows);
  }
}
