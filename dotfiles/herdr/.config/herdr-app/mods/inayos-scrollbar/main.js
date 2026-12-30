// The scrollbar of the focused terminal, always shown at the window's right edge.
// With history to scroll, the thumb shows the position and goes where it is dragged.
// A full-screen program scrolls itself and tells Herdr no position: the thumb then rests in
// the middle, and pulling it presses Page Up or Page Down, faster the further it is pulled.
import { View, div } from "gpui-kit";
import { focused, panes, run, theme, window } from "herdr";

const MIN_THUMB = 48;
const HANDLE = 72;
const POLL_MS = 200;
const DRAG_MS = 30;
// A pull shorter than this share of the way scrolls nothing.
const REST = 0.08;
const SLOWEST_MS = 700;
const FASTEST_MS = 70;

const clamp = (n, low, high) => Math.min(Math.max(n, low), high);

function target() {
  const f = focused();
  if (!f?.terminal) return null;
  const pane = panes().find(p => p.pane === f.pane);
  return { terminal: f.terminal, scroll: pane?.terminal === f.terminal ? pane.scroll ?? null : null };
}

export default class Scrollbar extends View {
  init(_props, cx) {
    this.height = 0;
    this.drag = null;
    // Herdr does not redraw a mod when only the scroll numbers change.
    cx.timer.every(POLL_MS, (cx) => {
      if (this.drag || !window()?.visible) return;
      if (JSON.stringify(target()) !== this.drawn) cx.notify();
    });
    cx.timer.every(DRAG_MS, () => this.step());
  }

  // The thumb's length and top, as shares of the track.
  thumb(now) {
    const track = Math.max(this.height, 1);
    if (!now) return { length: 1, top: 0 };
    if (!now.scroll) {
      const length = Math.min(HANDLE / track, 1);
      return { length, top: (1 - length) / 2 };
    }
    const { total, len, offset } = now.scroll;
    if (total <= len) return { length: 1, top: 0 };
    const length = clamp(len / total, Math.min(MIN_THUMB / track, 1), 1);
    return { length, top: (offset / (total - len)) * (1 - length) };
  }

  press(e, cx) {
    cx.stop_propagation();
    const now = target();
    if (!now || !e.bounds?.height) return;
    const { length, top } = this.thumb(now), at = e.local_position.y / e.bounds.height;
    // A press beside the thumb brings its middle under the pointer.
    const grab = at >= top && at <= top + length ? at - top : length / 2;
    this.drag = { terminal: now.terminal, history: Boolean(now.scroll), length, grab, top: 0, paged: 0 };
    this.move(at, cx);
    this.step();
  }

  move(at, cx) {
    this.drag.top = clamp(at - this.drag.grab, 0, 1 - this.drag.length);
    cx.notify();
  }

  release(cx) {
    if (!this.drag) return;
    this.step();
    this.drag = null;
    cx.notify();
  }

  step() {
    const drag = this.drag;
    if (!drag) return;
    const now = target(), travel = 1 - drag.length;
    // The terminal lost the focus, or its program entered or left the full screen.
    if (now?.terminal !== drag.terminal || Boolean(now.scroll) !== drag.history) { this.drag = null; return; }
    if (travel <= 0) return;
    const terminal = drag.terminal;
    if (now.scroll) {
      const { total, len, offset } = now.scroll;
      const lines = Math.round((drag.top / travel) * (total - len)) - offset;
      if (lines) run("terminal.scroll", { terminal, lines });
      return;
    }
    const pull = (drag.top / travel) * 2 - 1, force = (Math.abs(pull) - REST) / (1 - REST);
    if (force <= 0) return;
    if (Date.now() - drag.paged < SLOWEST_MS * (FASTEST_MS / SLOWEST_MS) ** force) return;
    drag.paged = Date.now();
    run("terminal.send_key", { terminal, keys: pull < 0 ? "pageup" : "pagedown" });
  }

  render() {
    const t = theme(), now = target(), { length, top } = this.thumb(now);
    this.drawn = JSON.stringify(now);
    const shown = this.drag?.top ?? top, share = (n) => `${n * 100}%`;
    return div().id("scrollbar").size_full().relative().rounded(8).bg(t.input).cursor_pointer()
      .on_size_change((size, cx) => { this.height = size.height; cx.notify(); })
      .on_mouse_down("left", (e, cx) => this.press(e, cx))
      .on_window_mouse_move((e, cx) => {
        if (!this.drag) return;
        if (e.pressed_button !== "left") this.release(cx);
        else this.move(e.local_position.y / e.bounds.height, cx);
      })
      .on_window_mouse_up("left", (_e, cx) => this.release(cx))
      .child(div().id("thumb").absolute().left(3).right(3).top(share(shown)).h(share(this.drag?.length ?? length))
        .rounded(6).bg(this.drag ? t.accent : t.dim).hover(s => s.bg(this.drag ? t.accent : t.muted)));
  }
}
