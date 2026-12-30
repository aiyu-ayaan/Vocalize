//! Global, always-on-top, non-focus-stealing bottom-center pill HUD overlay.
//!
//! On Linux (GNOME Wayland/XWayland and X11), uses a lightweight GTK3 `WindowType.POPUP`
//! (`override_redirect`) subprocess under `GDK_BACKEND=x11` driven over stdin JSON lines.
//! Because `POPUP` windows are override-redirect:
//! - They NEVER steal keyboard focus from the destination app receiving injected text.
//! - They appear at exact bottom-center coordinates on the primary monitor (never centered by Mutter).
//! - They stay visible even when the main Vocalize window is minimized or running in `--background`.

use crate::types::DictationState;

#[cfg(target_os = "linux")]
mod linux_hud {
    use super::*;
    use std::io::Write;
    use std::process::{Child, ChildStdin, Command, Stdio};
    use tracing::debug;

    const HUD_SCRIPT: &str = r#"
import sys, json, math, threading, time
import gi
gi.require_version("Gtk", "3.0")
gi.require_version("Gdk", "3.0")
gi.require_version("PangoCairo", "1.0")
from gi.repository import Gtk, Gdk, GLib, Pango, PangoCairo
import cairo
try:
    gi.require_version("Atspi", "2.0")
    from gi.repository import Atspi
except Exception:
    Atspi = None

PILL_W = 520
PILL_H = 54
LEVELS = 40

# Same colours as Palette in src/ui/kit.rs.
def rgb(h):
    return tuple(int(h[i:i + 2], 16) / 255.0 for i in (0, 2, 4))

LIGHT = {"sheet": rgb("EDF3E9"), "rule": rgb("B4C8B3"), "soft": rgb("43564A"),
         "pen": rgb("2340A6"), "red": rgb("BE1E2D")}
DARK = {"sheet": rgb("172B22"), "rule": rgb("355043"), "soft": rgb("A3B9A9"),
        "pen": rgb("A9BCFF"), "red": rgb("C42B37")}
BOTTOM_MARGIN = 52

class PillHud(Gtk.Window):
    def __init__(self):
        super().__init__(type=Gtk.WindowType.POPUP)
        self.set_decorated(False)
        self.set_resizable(False)
        self.set_accept_focus(False)
        self.set_focus_on_map(False)
        self.set_skip_taskbar_hint(True)
        self.set_skip_pager_hint(True)
        self.set_keep_above(True)
        self.set_app_paintable(True)
        self.set_default_size(PILL_W, PILL_H)
        self.set_size_request(PILL_W, PILL_H)

        screen = self.get_screen()
        visual = screen.get_rgba_visual()
        if visual is not None and screen.is_composited():
            self.set_visual(visual)

        self.state = "idle"
        self.text = ""
        self.words = 0
        self.levels = [0.0] * LEVELS
        self.placed_at = 0.0
        self.dark = True
        self.t0 = time.monotonic()

        self.connect("draw", self.on_draw)
        GLib.timeout_add(33, self.on_tick)

    def _monitor_from_atspi(self, display):
        if Atspi is None:
            return None
        try:
            desktop = Atspi.get_desktop(0)
            if desktop is None:
                return None
            # Prefer a window whose app is NOT Vocalize and has ACTIVE state.
            candidates = []
            for i in range(desktop.get_child_count()):
                app = desktop.get_child_at_index(i)
                if app is None:
                    continue
                app_name = (app.get_name() or "").lower()
                if "vocalize" in app_name:
                    continue
                for j in range(app.get_child_count()):
                    win = app.get_child_at_index(j)
                    if win is None:
                        continue
                    st = win.get_state_set()
                    if not st.contains(Atspi.StateType.ACTIVE):
                        continue
                    comp = win.get_component_iface()
                    if comp is None:
                        continue
                    ext = comp.get_extents(Atspi.CoordType.SCREEN)
                    if ext.width <= 20 or ext.height <= 20:
                        continue
                    candidates.append(ext)

            if not candidates:
                return None

            # Use the last active window (most recently focused in AT-SPI order).
            ext = candidates[-1]
            # If global screen coordinates are non-zero (X11), look up directly by center.
            if ext.x != 0 or ext.y != 0:
                mon = display.get_monitor_at_point(
                    int(ext.x + ext.width // 2), int(ext.y + ext.height // 2)
                )
                if mon is not None:
                    return mon

            # On GNOME Wayland, Atspi reports surface-local (0, 0, w, h); match by monitor size.
            best_mon = None
            best_diff = 10**9
            for idx in range(display.get_n_monitors()):
                m = display.get_monitor(idx)
                g = m.get_geometry()
                diff = abs(g.width - ext.width) + abs(g.height - ext.height)
                if diff < best_diff:
                    best_diff = diff
                    best_mon = m
            if best_mon is not None and best_diff <= 200:
                return best_mon
        except Exception:
            pass
        return None

    def pick_target_monitor(self, display):
        # 1. If a real X11/XWayland window has focus (ignore Mutter's 1x1 guard window),
        #    follow that focused window's monitor.
        screen = display.get_default_screen()
        if screen is not None:
            try:
                aw = screen.get_active_window()
                if aw is not None:
                    fe = aw.get_frame_extents()
                    if fe.width > 20 and fe.height > 20 and fe.x > -50 and fe.y > -50:
                        mon = display.get_monitor_at_point(
                            fe.x + fe.width // 2, fe.y + fe.height // 2
                        )
                        if mon is not None:
                            return mon
            except Exception:
                pass

        # 2. On GNOME Wayland where native Wayland windows hide from X11 _NET_ACTIVE_WINDOW,
        #    query AT-SPI2 for the active window's screen/monitor.
        mon = self._monitor_from_atspi(display)
        if mon is not None:
            return mon

        # 3. Otherwise use the monitor under the pointer.
        try:
            seat = display.get_default_seat()
            if seat is not None:
                ptr = seat.get_pointer()
                if ptr is not None:
                    _, px, py = ptr.get_position()
                    mon = display.get_monitor_at_point(int(px), int(py))
                    if mon is not None:
                        return mon
        except Exception:
            pass

        # 4. Fallback to primary monitor / monitor 0.
        mon = display.get_primary_monitor()
        if mon is None and display.get_n_monitors() > 0:
            mon = display.get_monitor(0)
        return mon

    def position_bottom_center(self):
        display = Gdk.Display.get_default()
        if display is None:
            return
        mon = self.pick_target_monitor(display)
        if mon is None:
            return
        geo = mon.get_geometry()
        x = int(geo.x + (geo.width - PILL_W) / 2)
        y = int(geo.y + geo.height - PILL_H - BOTTOM_MARGIN)
        self.move(x, y)

    def apply_update(self, msg):
        st = msg.get("state", self.state)
        if "text" in msg:
            self.text = msg["text"]
        if "words" in msg:
            self.words = int(msg["words"])
        if "level" in msg:
            lvl = max(0.0, min(1.0, float(msg["level"])))
            self.levels = self.levels[1:] + [lvl]
        if "dark" in msg:
            self.dark = bool(msg["dark"])

        self.state = st
        if st == "idle":
            if self.get_visible():
                self.hide()
            self.text = ""
            self.words = 0
            self.levels = [0.0] * LEVELS
        else:
            # Finding the focused window asks every running app, so not on each audio level.
            now = time.monotonic()
            if not self.get_visible() or now - self.placed_at > 1.0:
                self.position_bottom_center()
                self.placed_at = time.monotonic()
            if not self.get_visible():
                self.show_all()
                self.position_bottom_center()
            self.queue_draw()
        return False

    def on_tick(self):
        if self.get_visible():
            self.queue_draw()
        return True

    def layout(self, cr, text, size):
        layout = PangoCairo.create_layout(cr)
        layout.set_font_description(
            Pango.FontDescription(f"Gentium Book Plus, Gentium, Serif {size}"))
        layout.set_text(text, -1)
        return layout

    def on_draw(self, widget, cr):
        w, h, r = float(PILL_W), float(PILL_H), 6.0
        c = DARK if self.dark else LIGHT
        listening = self.state == "listening"

        cr.set_operator(cairo.OPERATOR_SOURCE)
        cr.set_source_rgba(0, 0, 0, 0)
        cr.paint()
        cr.set_operator(cairo.OPERATOR_OVER)

        # A slip of the same paper as the main window
        cr.new_sub_path()
        cr.arc(w - r - 1, r + 1, r, -math.pi / 2, 0)
        cr.arc(w - r - 1, h - r - 1, r, 0, math.pi / 2)
        cr.arc(r + 1, h - r - 1, r, math.pi / 2, math.pi)
        cr.arc(r + 1, r + 1, r, math.pi, 3 * math.pi / 2)
        cr.close_path()
        cr.set_source_rgb(*c["sheet"])
        cr.fill_preserve()
        cr.set_source_rgb(*c["rule"])
        cr.set_line_width(1.0)
        cr.stroke()

        # Margin rule: red and thick only while the microphone records
        cr.set_source_rgb(*(c["red"] if listening else c["soft"]))
        cr.set_line_width(4.0 if listening else 1.0)
        cr.move_to(16.0, 1.5)
        cr.line_to(16.0, h - 1.5)
        cr.stroke()

        right = w - 16.0
        if self.words > 0:
            count = self.layout(cr, str(self.words), 11)
            cw, ch = count.get_pixel_size()
            right -= cw
            cr.set_source_rgb(*c["soft"])
            cr.move_to(right, (h - ch) / 2.0)
            PangoCairo.show_layout(cr, count)
            right -= 12.0

        text = " ".join(self.text.split())
        waiting = {"listening": "Listening", "loading": "Loading voice model"}
        label = self.layout(cr, text or waiting.get(self.state, "Finishing"), 14)
        left = 30.0
        room = right - left - (96.0 if listening else 0.0)
        if label.get_pixel_size()[0] > room:
            # Cut at the start, so the newest words stay visible.
            label.set_ellipsize(Pango.EllipsizeMode.START)
            label.set_width(int(room * Pango.SCALE))
            label.set_single_paragraph_mode(True)
        tw, th = label.get_pixel_size()
        cr.set_source_rgb(*(c["pen"] if text else c["soft"]))
        cr.move_to(left, (h - th) / 2.0)
        PangoCairo.show_layout(cr, label)

        # The voice runs into the words, as on the Dictate page (voice_stroke in playground.rs)
        if listening:
            start = left + tw + 12.0
            span = right - start
            t = time.monotonic() - self.t0
            x = 0.0
            cr.new_path()
            while x <= span:
                u = x / span
                pos = u * (LEVELS - 1)
                i = int(pos)
                nxt = self.levels[min(i + 1, LEVELS - 1)]
                level = self.levels[i] + (nxt - self.levels[i]) * (pos - i)
                shape = math.sin(x * 0.30 + t * 9.0) * 0.65 + math.sin(x * 0.17 + t * 5.0) * 0.35
                cr.line_to(start + x, h / 2.0 + shape * level * min(u * 5.0, 1.0) * 15.0)
                x += 1.5
            cr.set_source_rgb(*c["pen"])
            cr.set_line_width(2.0)
            cr.stroke()
        return False

hud = PillHud()

def stdin_reader():
    for line in sys.stdin:
        line = line.strip()
        if not line:
            continue
        try:
            msg = json.loads(line)
        except Exception:
            continue
        GLib.idle_add(hud.apply_update, msg)
    GLib.idle_add(Gtk.main_quit)

threading.Thread(target=stdin_reader, daemon=True).start()
Gtk.main()
"#;

    pub struct PillHudProcess {
        child: Option<Child>,
        stdin: Option<ChildStdin>,
        failed: bool,
    }

    impl PillHudProcess {
        pub fn new() -> Self {
            Self {
                child: None,
                stdin: None,
                failed: false,
            }
        }

        fn ensure_started(&mut self) -> bool {
            if self.failed {
                return false;
            }
            if self.stdin.is_some() {
                return true;
            }
            // Requires X11/XWayland DISPLAY for override-redirect non-focus-stealing POPUP
            if std::env::var_os("DISPLAY").is_none() {
                self.failed = true;
                return false;
            }
            match Command::new("python3")
                .args(["-u", "-c", HUD_SCRIPT])
                .env("GDK_BACKEND", "x11")
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
            {
                Ok(mut child) => {
                    self.stdin = child.stdin.take();
                    self.child = Some(child);
                    debug!("started GTK3 bottom-center pill HUD overlay");
                    self.stdin.is_some()
                }
                Err(err) => {
                    debug!("pill HUD helper unavailable: {err}");
                    self.failed = true;
                    false
                }
            }
        }

        fn send_json(&mut self, payload: &serde_json::Value) {
            if !self.ensure_started() {
                return;
            }
            if let Some(ref mut stdin) = self.stdin {
                if writeln!(stdin, "{payload}").is_err() || stdin.flush().is_err() {
                    self.stdin = None;
                    if let Some(mut c) = self.child.take() {
                        let _ = c.kill();
                        let _ = c.wait();
                    }
                    self.failed = true;
                }
            }
        }

        pub fn set_state(&mut self, state: DictationState, dark: bool) {
            let s = match state {
                DictationState::Idle => "idle",
                DictationState::LoadingModel => "loading",
                DictationState::Listening => "listening",
                DictationState::Finalizing => "finalizing",
            };
            // Don't spawn the helper just to tell it we're idle.
            if state == DictationState::Idle && self.stdin.is_none() {
                return;
            }
            self.send_json(&serde_json::json!({ "state": s, "dark": dark }));
        }

        pub fn set_text(&mut self, text: &str, words: usize) {
            if self.stdin.is_none() {
                return;
            }
            self.send_json(&serde_json::json!({ "text": text, "words": words }));
        }

        pub fn set_level(&mut self, level: f32) {
            if self.stdin.is_none() {
                return;
            }
            let visual = (level * 3.2).clamp(0.0, 1.0);
            self.send_json(&serde_json::json!({ "level": visual }));
        }
    }

    impl Drop for PillHudProcess {
        fn drop(&mut self) {
            self.stdin = None;
            if let Some(mut c) = self.child.take() {
                let _ = c.kill();
                let _ = c.wait();
            }
        }
    }
}

#[cfg(target_os = "linux")]
pub use linux_hud::PillHudProcess;

#[cfg(not(target_os = "linux"))]
pub struct PillHudProcess;

#[cfg(not(target_os = "linux"))]
impl PillHudProcess {
    pub fn new() -> Self {
        Self
    }
    pub fn set_state(&mut self, _state: DictationState, _dark: bool) {}
    pub fn set_text(&mut self, _text: &str, _words: usize) {}
    pub fn set_level(&mut self, _level: f32) {}
}
