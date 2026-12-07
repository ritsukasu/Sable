//! Interface motion.
//!
//! Motion here answers something the person did: a panel opening, a value
//! landing, a tool taking over. It never plays on its own. Decorative
//! movement in a tool like this is worse than none — a drifting panel or a
//! pulsing button competes with the image, which is the one thing on screen
//! that is supposed to hold your attention.
//!
//! Durations are short on purpose. Anything past about 150 ms stops reading
//! as a response and starts reading as a wait.

use egui::{Color32, Context, Id, Rect, Ui};

/// How long a state change takes to settle, in seconds.
pub const QUICK: f32 = 0.09;
/// For something larger, like a panel's contents arriving.
pub const SETTLE: f32 = 0.14;

/// Eases a 0..1 progress so it leaves fast and arrives gently.
///
/// Linear motion reads as mechanical; the slow finish is what makes a change
/// feel like it settled rather than stopped.
pub fn ease_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t) * (1.0 - t) * (1.0 - t)
}

// Roughly 150 ms is where a transition stops reading as a response to what
// you did and starts reading as a wait. Checked at compile time, because
// these are constants and a runtime test could never fail.
const _: () = assert!(QUICK < 0.15);
const _: () = assert!(SETTLE < 0.15);
const _: () = assert!(QUICK < SETTLE, "a small change should settle sooner");

/// A 0..1 value that moves toward `on` whenever it changes.
pub fn toward(ctx: &Context, id: Id, on: bool, seconds: f32) -> f32 {
    ease_out(ctx.animate_bool_with_time(id, on, seconds))
}

/// Blends between two colours by an eased progress.
pub fn blend(from: Color32, to: Color32, t: f32) -> Color32 {
    let m = |a: u8, b: u8| {
        (a as f32 + (b as f32 - a as f32) * t)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    Color32::from_rgba_unmultiplied(
        m(from.r(), to.r()),
        m(from.g(), to.g()),
        m(from.b(), to.b()),
        m(from.a(), to.a()),
    )
}

/// Runs `body` with its contents faded and lifted slightly into place.
///
/// Used when a panel's contents are replaced — switching dock tabs — so the
/// new contents read as having arrived rather than having been there all
/// along. The shift is a couple of pixels; any more and it becomes a
/// distraction every time you change tab.
pub fn arrive<R>(
    ui: &mut Ui,
    id: Id,
    key: impl std::hash::Hash,
    body: impl FnOnce(&mut Ui) -> R,
) -> R {
    let key = Id::new(key);
    let changed = ui.ctx().data_mut(|d| {
        let prev = d.get_temp::<Id>(id);
        if prev != Some(key) {
            d.insert_temp(id, key);
            true
        } else {
            false
        }
    });
    if changed {
        // Restart the animation from zero, so the new contents animate in
        // rather than continuing wherever the last one had got to.
        ui.ctx().animate_value_with_time(id.with("t"), 0.0, 0.0);
    }
    let t = ease_out(ui.ctx().animate_value_with_time(id.with("t"), 1.0, SETTLE));

    if t >= 1.0 {
        return body(ui);
    }
    ui.ctx().request_repaint();

    let lift = (1.0 - t) * 4.0;
    let mut child = ui.new_child(
        egui::UiBuilder::new().max_rect(
            ui.available_rect_before_wrap()
                .translate(egui::vec2(0.0, lift)),
        ),
    );
    child.set_opacity(t);
    body(&mut child)
}

/// Fades a freshly opened window's contents in. Call it every frame the
/// window is open, and `rearm` on frames when it is not, so the next one
/// fades in too.
pub fn open_fade(ui: &mut Ui, id: Id) {
    let t = toward(ui.ctx(), id, true, SETTLE);
    if t < 1.0 {
        ui.set_opacity(t);
        ui.ctx().request_repaint();
    }
}

/// Resets a fade started by `open_fade` so it plays again next time.
pub fn rearm(ctx: &Context, id: Id) {
    ctx.animate_value_with_time(id, 0.0, 0.0);
}

/// Paints a selection highlight that grows into place.
///
/// The row the person just clicked is the one thing that moved; filling it
/// instantly makes the click feel unacknowledged on a busy panel.
pub fn selection_fill(ui: &Ui, rect: Rect, id: Id, selected: bool, colour: Color32) {
    let t = toward(ui.ctx(), id, selected, QUICK);
    if t <= 0.0 {
        return;
    }
    ui.painter()
        .rect_filled(rect, 2.0, colour.gamma_multiply(t));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn easing_runs_from_nothing_to_everything() {
        assert_eq!(ease_out(0.0), 0.0);
        assert_eq!(ease_out(1.0), 1.0);
    }

    #[test]
    fn easing_is_clamped_outside_the_unit_interval() {
        assert_eq!(ease_out(-3.0), 0.0);
        assert_eq!(ease_out(9.0), 1.0);
    }

    #[test]
    fn easing_decelerates() {
        // More distance covered in the first half than the second: that is
        // what makes the change read as settling rather than stopping.
        let first = ease_out(0.5) - ease_out(0.0);
        let second = ease_out(1.0) - ease_out(0.5);
        assert!(first > second, "{first} should exceed {second}");
    }

    #[test]
    fn easing_never_goes_backwards() {
        let mut last = 0.0;
        for i in 0..=100 {
            let v = ease_out(i as f32 / 100.0);
            assert!(v >= last, "eased value dipped at {i}");
            last = v;
        }
    }

    #[test]
    fn blending_reaches_both_ends() {
        let a = Color32::from_rgb(0, 0, 0);
        let b = Color32::from_rgb(255, 128, 64);
        assert_eq!(blend(a, b, 0.0), a);
        assert_eq!(blend(a, b, 1.0), b);
    }

    #[test]
    fn blending_halfway_lands_between() {
        let mid = blend(
            Color32::from_rgb(0, 0, 0),
            Color32::from_rgb(100, 200, 50),
            0.5,
        );
        assert_eq!((mid.r(), mid.g(), mid.b()), (50, 100, 25));
    }

    #[test]
    fn a_toggle_animates_between_its_two_states() {
        let ctx = Context::default();
        let id = Id::new("t");
        // egui advances its animations with the frame clock, so run frames.
        let _ = ctx.run(Default::default(), |ctx| {
            toward(ctx, id, true, QUICK);
        });
        let mut last = 0.0;
        for _ in 0..8 {
            let _ = ctx.run(Default::default(), |ctx| {
                last = toward(ctx, id, true, QUICK);
            });
        }
        assert!(last > 0.0, "the value should have moved toward on");
        assert!(last <= 1.0);
    }
}

/// How long a toast stays on screen, start to finish, in seconds.
pub const TOAST_LIFE: f32 = 3.0;

/// Opacity and upward travel (0 = still low, 1 = settled) of a toast
/// `age` seconds after it appeared: it rises into place quickly, holds, then
/// fades. Past its life it is invisible.
pub fn toast_phase(age: f32) -> (f32, f32) {
    const IN: f32 = 0.16;
    const OUT: f32 = 0.5;
    if !(0.0..TOAST_LIFE).contains(&age) {
        return (0.0, 1.0);
    }
    let arriving = ease_out(age / IN);
    let leaving = ((TOAST_LIFE - age) / OUT).clamp(0.0, 1.0);
    (arriving.min(leaving), arriving)
}

#[cfg(test)]
mod toast_tests {
    use super::*;

    #[test]
    fn a_toast_rises_in_holds_and_fades_out() {
        assert_eq!(toast_phase(0.0).0, 0.0, "starts invisible");
        let (a, rise) = toast_phase(0.08);
        assert!(a > 0.3 && a < 1.0 && rise < 1.0, "mid-arrival is partial");
        assert_eq!(toast_phase(1.0), (1.0, 1.0), "holds fully visible");
        let (fading, _) = toast_phase(TOAST_LIFE - 0.25);
        assert!(fading > 0.0 && fading < 1.0, "fading near the end");
        assert_eq!(toast_phase(TOAST_LIFE).0, 0.0, "gone at the end");
    }

    #[test]
    fn nonsense_ages_are_invisible() {
        for age in [-1.0, f32::NAN, f32::INFINITY, 99.0] {
            assert_eq!(toast_phase(age).0, 0.0, "age {age}");
        }
    }

    #[test]
    fn opacity_never_leaves_zero_to_one() {
        let mut t = 0.0;
        while t < TOAST_LIFE + 0.2 {
            let (a, r) = toast_phase(t);
            assert!((0.0..=1.0).contains(&a) && (0.0..=1.0).contains(&r));
            t += 0.01;
        }
    }
}
