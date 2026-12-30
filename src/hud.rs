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
from gi.repository import Gtk, Gdk, GLib
import cairo
try:
    gi.require_version("Atspi", "2.0")
    from gi.repository import Atspi
except Exception:
    Atspi = None

PILL_W = 420
PILL_H = 50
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
        self.levels = [0.0] * 10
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
            self.levels = [0.0] * 10
        else:
            self.position_bottom_center()
            if not self.get_visible():
                self.show_all()
                self.position_bottom_center()
            self.queue_draw()
        return False

    def on_tick(self):
        if self.get_visible():
            self.queue_draw()
        return True

    def on_draw(self, widget, cr):
        w = float(PILL_W)
        h = float(PILL_H)
        r = h / 2.0

        cr.set_operator(cairo.OPERATOR_SOURCE)
        cr.set_source_rgba(0, 0, 0, 0)
        cr.paint()
        cr.set_operator(cairo.OPERATOR_OVER)

        # Pill path
        cr.new_sub_path()
        cr.arc(w - r, r, r - 1.0, -math.pi / 2, math.pi / 2)
        cr.arc(r, r, r - 1.0, math.pi / 2, 3 * math.pi / 2)
        cr.close_path()

        if self.dark:
            cr.set_source_rgba(0.07, 0.09, 0.15, 0.96)
        else:
            cr.set_source_rgba(1.0, 1.0, 1.0, 0.97)
        cr.fill_preserve()

        if self.state == "listening":
            border = (0.86, 0.15, 0.15, 0.95)
            dot = (0.86, 0.15, 0.15, 1.0)
            fallback = "Listening..."
        elif self.state == "loading":
            border = (0.96, 0.62, 0.04, 0.95)
            dot = (0.96, 0.62, 0.04, 1.0)
            fallback = "Loading model..."
        else:
            border = (0.15, 0.39, 0.92, 0.95)
            dot = (0.15, 0.39, 0.92, 1.0)
            fallback = "Finalizing..."

        cr.set_source_rgba(*border)
        cr.set_line_width(1.6)
        cr.stroke()

        # Pulsing indicator dot
        cx, cy = 24.0, h / 2.0
        if self.state == "listening":
            pulse = 0.5 + 0.5 * math.sin((time.monotonic() - self.t0) * 5.0)
            cr.arc(cx, cy, 5.0 + pulse * 3.5, 0, 2 * math.pi)
            cr.set_source_rgba(dot[0], dot[1], dot[2], 0.32)
            cr.fill()
        cr.arc(cx, cy, 5.0, 0, 2 * math.pi)
        cr.set_source_rgba(*dot)
        cr.fill()

        # Compact 10-bar live waveform
        wave_x = 42.0
        bar_w = 2.6
        gap = 2.2
        max_h = 22.0
        cr.set_source_rgba(*dot)
        for i, lvl in enumerate(self.levels):
            amp = max(0.16, lvl) if self.state == "listening" else 0.16
            bh = max(3.0, max_h * amp)
            bx = wave_x + i * (bar_w + gap)
            by = cy - bh / 2.0
            cr.rectangle(bx, by, bar_w, bh)
            cr.fill()

        # Live text preview (tail-truncated so newest words stay visible, with word count)
        label = self.text.strip()
        is_live = bool(label)
        if not is_live:
            label = fallback
        else:
            prefix = f"{self.words}w · " if self.words > 0 else ""
            max_body = max(16, 40 - len(prefix))
            if len(label) > max_body:
                label = prefix + "…" + label[-(max_body - 1):].lstrip()
            else:
                label = prefix + label

        cr.select_font_face("Sans", cairo.FONT_SLANT_NORMAL,
                            cairo.FONT_WEIGHT_BOLD if is_live else cairo.FONT_WEIGHT_NORMAL)
        cr.set_font_size(13.5 if is_live else 12.5)
        if is_live:
            if self.dark:
                cr.set_source_rgba(0.97, 0.98, 0.99, 1.0)
            else:
                cr.set_source_rgba(0.06, 0.09, 0.16, 1.0)
        else:
            if self.dark:
                cr.set_source_rgba(0.58, 0.64, 0.72, 1.0)
            else:
                cr.set_source_rgba(0.28, 0.33, 0.41, 1.0)

        ext = cr.text_extents(label)
        tx = 98.0
        ty = cy + ext.height / 2.0 - 1.0
        cr.save()
        cr.rectangle(tx, 0, w - tx - 18.0, h)
        cr.clip()
        cr.move_to(tx, ty)
        cr.show_text(label)
        cr.restore()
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
