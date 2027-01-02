// The scroll handle of the focused terminal, always shown at the window's right edge.
// The thumb rests in the middle. Pulling it up or down scrolls page by page until it is
// released, faster the further it is pulled, in a shell as in a full-screen program.
import { View, div } from "gpui-kit";
import { focused, panes, run, theme } from "herdr";

const THUMB = 72;
const STEP_MS = 20;
const OVERLAP = 3;
const SLOWEST_MS = 1000;
const FASTEST_MS = 60;

const clamp = (n, low, high) => Math.min(Math.max(n, low), high);

// Herdr scrolls the history it keeps, leaving a few lines from the previous screen as
// Page Up and Page Down do. Full-screen programs keep no history here and receive those keys.
function scrollPage(terminal, direction) {
  const pane = panes().find(p => p.terminal === terminal);
  if (pane?.scroll) run("terminal.scroll", { terminal, lines: direction * Math.max(1, pane.scroll.len - OVERLAP) });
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
    const drag = this.drag, length = this.length(), travel = 1 - length;
    if (!drag || travel <= 0 || focused()?.terminal !== drag.terminal) return;
    if (Math.abs(drag.top - travel / 2) * this.height < 1) return;
    const pull = (drag.top / travel) * 2 - 1, force = Math.abs(pull);
    if (Date.now() - drag.paged < SLOWEST_MS * (FASTEST_MS / SLOWEST_MS) ** force) return;
    drag.paged = Date.now();
    scrollPage(drag.terminal, pull < 0 ? -1 : 1);
  }

  render() {
    const t = theme(), length = this.length(), share = (n) => `${n * 100}%`;
    const held = Boolean(this.drag), top = this.drag?.top ?? (1 - length) / 2;
    return div().id("scrollbar").size_full().relative().bg(t.input).cursor_pointer()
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
