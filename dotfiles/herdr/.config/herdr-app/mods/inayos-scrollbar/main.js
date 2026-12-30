// The scroll handle of the focused terminal, always shown at the window's right edge.
// The thumb rests in the middle. Pulling it up or down scrolls page by page until it is
// released, faster the further it is pulled, in a shell as in a full-screen program.
import { View, div } from "gpui-kit";
import { focused, panes, run, theme } from "herdr";

const THUMB = 72;
const STEP_MS = 20;
// A pull shorter than this share of the way scrolls nothing.
const REST = 0.05;
const SLOWEST_MS = 450;
const FASTEST_MS = 45;

const clamp = (n, low, high) => Math.min(Math.max(n, low), high);

// Herdr scrolls the history it keeps. It keeps none for a full-screen program, which
// scrolls itself when it receives the page keys.
function scrollPage(terminal, direction) {
  const pane = panes().find(p => p.terminal === terminal);
  if (pane?.scroll) run("terminal.scroll", { terminal, pages: direction });
  else run("terminal.send_key", { terminal, keys: direction < 0 ? "pageup" : "pagedown" });
}

export default class Scrollbar extends View {
  init(_props, cx) {
    this.height = 0;
    this.drag = null;
    cx.timer.every(STEP_MS, () => this.step());
  }

  // The thumb's length, as a share of the track.
  length() {
    return Math.min(THUMB / Math.max(this.height, 1), 1);
  }

  press(e, cx) {
    cx.stop_propagation();
    const terminal = focused()?.terminal;
    if (!terminal || !e.bounds?.height) return;
    const length = this.length(), rest = (1 - length) / 2, at = e.local_position.y / e.bounds.height;
    // A press beside the thumb brings its middle under the pointer.
    const grab = at >= rest && at <= rest + length ? at - rest : length / 2;
    this.drag = { terminal, grab, top: rest, paged: 0 };
    this.move(at, cx);
    this.step();
  }

  move(at, cx) {
    this.drag.top = clamp(at - this.drag.grab, 0, 1 - this.length());
    cx.notify();
  }

  release(cx) {
    if (!this.drag) return;
    this.drag = null;
    cx.notify();
  }

  step() {
    const drag = this.drag, travel = 1 - this.length();
    if (!drag || travel <= 0 || focused()?.terminal !== drag.terminal) return;
    const pull = (drag.top / travel) * 2 - 1, force = (Math.abs(pull) - REST) / (1 - REST);
    if (force <= 0 || Date.now() - drag.paged < SLOWEST_MS * (FASTEST_MS / SLOWEST_MS) ** force) return;
    drag.paged = Date.now();
    scrollPage(drag.terminal, pull < 0 ? -1 : 1);
  }

  render() {
    const t = theme(), length = this.length(), share = (n) => `${n * 100}%`;
    const held = Boolean(this.drag), top = this.drag?.top ?? (1 - length) / 2;
    return div().id("scrollbar").size_full().relative().rounded(8).bg(t.input).cursor_pointer()
      .on_size_change((size, cx) => { this.height = size.height; cx.notify(); })
      .on_mouse_down("left", (e, cx) => this.press(e, cx))
      .on_window_mouse_move((e, cx) => {
        if (!this.drag) return;
        if (e.pressed_button !== "left") this.release(cx);
        else this.move(e.local_position.y / e.bounds.height, cx);
      })
      .on_window_mouse_up("left", (_e, cx) => this.release(cx))
      .child(div().id("thumb").absolute().left(3).right(3).top(share(top)).h(share(length))
        .rounded(6).bg(held ? t.accent : t.dim).hover(s => s.bg(held ? t.accent : t.muted)));
  }
}
