// A leader key in the tmux way. keys.json opens this mod on Ctrl+B; the next key runs one
// action and closes it. The list of keys shows only after a pause, as which-key does.
// Ctrl+B again sends a real Ctrl+B to the terminal, and Esc cancels.

import { View, div } from "gpui-kit";
import { v_flex, h_flex } from "gpui-base";
import { run, hc, props, focused, closeOverlay, theme } from "herdr";

// How long the key list waits before it shows, in milliseconds.
const HELP_DELAY = 500;

// The keys, in the order the list shows them. `keys` holds every character that runs the
// action, so the same physical key also works on an AZERTY layout. An entry without `text`
// stays out of the list, and an entry without `keys` is only a line of the list.
const ACTIONS = [
  { label: "b", keys: ["b"], text: "Aller à…", act: () => run("mod.open", { name: "picker" }) },
  { label: "t", keys: ["t"], text: "Nouvel onglet", act: () => run("tab.new") },
  // On AZERTY, the key where US layouts have `-` types `)`.
  { label: "=", keys: ["="], text: "Découper à droite", act: () => run("pane.split", { direction: "right" }) },
  { label: "-", keys: ["-", ")"], text: "Découper en bas", act: () => run("pane.split", { direction: "down" }) },
  { label: "x", keys: ["x"], text: "Fermer le volet", act: () => run("pane.close") },
  { label: "f", keys: ["f"], text: "Agrandir le volet", act: () => run("pane.zoom") },
  { label: "h j k l", keys: [], text: "Aller au volet à gauche, en bas, en haut, à droite" },
  { label: "h", keys: ["h"], act: () => run("pane.go", { direction: "left" }) },
  { label: "j", keys: ["j"], act: () => run("pane.go", { direction: "down" }) },
  { label: "k", keys: ["k"], act: () => run("pane.go", { direction: "up" }) },
  { label: "l", keys: ["l"], act: () => run("pane.go", { direction: "right" }) },
  { label: "n", keys: ["n"], text: "Onglet suivant", act: () => run("tab.next") },
  { label: "p", keys: ["p"], text: "Onglet précédent", act: () => run("tab.prev") },
  { label: "↓", keys: ["down"], text: "Agent suivant", act: () => run("agent.next") },
  { label: "↑", keys: ["up"], text: "Agent précédent", act: () => run("agent.prev") },
  { label: "Espace", keys: ["space", " "], text: "Palette de commandes", act: () => run("app.palette") },
];

// The digit row: US layouts type 1 to 9, AZERTY types these characters without Shift.
// AZERTY's `-` on the 6 key splits down instead, so tab 6 there takes Shift+6.
const AZERTY_DIGITS = ["&", "é", "\"", "'", "(", "-", "è", "_", "ç"];

function tabIndex(char) {
  if (/^[1-9]$/.test(char)) return Number(char);
  const i = AZERTY_DIGITS.indexOf(char);
  return i >= 0 && char !== "-" ? i + 1 : null;
}

export default class Leader extends View {
  init(_props, cx) {
    // The terminal that had the keyboard before the leader opened.
    this.terminal = focused()?.terminal ?? null;
    this.showHelp = false;
    this.handle = cx.focus_handle();
    this.handle.focus();
    cx.timer.after(HELP_DELAY, (cx) => {
      this.showHelp = true;
      cx.notify();
    });
  }

  close() {
    closeOverlay(props().overlay);
  }

  onKey(e, cx) {
    const m = e.modifiers;
    if (e.key === "escape") {
      this.close();
    } else if (m.control && !m.alt && !m.platform && e.key === "b") {
      this.close();
      if (this.terminal) hc(["keys", this.terminal, "ctrl+b"]);
    } else if (!m.control && !m.alt && !m.platform) {
      const char = e.key_char ?? e.key;
      const action = ACTIONS.find((a) => a.keys.includes(e.key) || a.keys.includes(char));
      const index = action ? null : tabIndex(char);
      if (action) {
        this.close();
        action.act();
      } else if (index) {
        this.close();
        run("tab.select", { index });
      } else {
        // A key with no action, such as Shift alone, leaves the leader open.
        return;
      }
    } else {
      return;
    }
    cx.stop_propagation();
  }

  render(cx) {
    const t = theme();
    const root = div().id("leader").track_focus(this.handle).on_key_down((e, cx) => this.onKey(e, cx)).size_full();
    if (!this.showHelp) return root;
    const row = (label, text) =>
      h_flex()
        .gap(12)
        .items_center()
        .child(div().w(64).text_color(t.accent).font_semibold().child(label))
        .child(div().text_color(t.foreground).child(text));
    return root.child(
      v_flex()
        .p(14)
        .gap(6)
        .rounded(10)
        .border_1()
        .border_color(t.input)
        .bg(t.popover)
        .text_size(13)
        .child(div().pb(4).text_color(t.muted).child("Ctrl+B, puis…"))
        .children(ACTIONS.filter((a) => a.text).map((a) => row(a.label, a.text)))
        .child(row("1 … 9", "Aller à l'onglet"))
        .child(row("Ctrl+B", "Envoyer Ctrl+B au terminal"))
        .child(row("Échap", "Annuler")),
    );
  }
}
