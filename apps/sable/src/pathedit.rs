//! Direct Selection: picking and dragging the anchors and handles of a saved
//! path.
//!
//! This is pure geometry with no egui in it, so the hit-testing and the
//! "keep the curve smooth" rules can be tested without a window.

use sable_core::path::{Anchor, Path};

/// Which part of an anchor is being held.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Point,
    InHandle,
    OutHandle,
}

/// One anchor of a path, addressed by sub-path and position.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Target {
    pub sub: usize,
    pub index: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hit {
    pub target: Target,
    pub part: Part,
}

/// A drag in progress: the path as it was, so each pointer move is computed
/// from the start rather than accumulating rounding.
#[derive(Debug, Clone)]
pub struct Edit {
    pub index: usize,
    pub hit: Hit,
    pub start: (f32, f32),
    pub original: Path,
    pub working: Path,
}

fn dist2(a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (a.0 - b.0, a.1 - b.1);
    dx * dx + dy * dy
}

/// The anchor part under `p`, within `radius` document pixels.
///
/// The handles of the selected anchor win over anchors, as in Photoshop,
/// because a handle can sit on top of a neighbouring point.
pub fn hit(path: &Path, p: (f32, f32), radius: f32, selected: Option<Target>) -> Option<Hit> {
    let r2 = radius * radius;
    if let Some(t) = selected {
        if let Some(a) = anchor(path, t) {
            if !a.is_corner() {
                for (part, h) in [
                    (Part::OutHandle, a.out_handle),
                    (Part::InHandle, a.in_handle),
                ] {
                    if dist2(h, p) <= r2 && h != a.point {
                        return Some(Hit { target: t, part });
                    }
                }
            }
        }
    }
    let mut best: Option<(f32, Hit)> = None;
    for (sub, sp) in path.subpaths.iter().enumerate() {
        for (index, a) in sp.anchors.iter().enumerate() {
            let d = dist2(a.point, p);
            if d <= r2 && best.is_none_or(|(bd, _)| d < bd) {
                best = Some((
                    d,
                    Hit {
                        target: Target { sub, index },
                        part: Part::Point,
                    },
                ));
            }
        }
    }
    best.map(|(_, h)| h)
}

pub fn anchor(path: &Path, t: Target) -> Option<&Anchor> {
    path.subpaths.get(t.sub)?.anchors.get(t.index)
}

/// Rebuilds `working` from `original` with the held part moved by `delta`.
///
/// `independent` (Alt) moves one handle without its partner. `pull` (Alt on a
/// corner point) drags a pair of mirrored handles out of it, which is how a
/// corner becomes a curve.
pub fn drag(edit: &mut Edit, to: (f32, f32), independent: bool) {
    let delta = (to.0 - edit.start.0, to.1 - edit.start.1);
    edit.working = edit.original.clone();
    let t = edit.hit.target;
    let Some(orig) = anchor(&edit.original, t).copied() else {
        return;
    };
    let Some(a) = edit
        .working
        .subpaths
        .get_mut(t.sub)
        .and_then(|s| s.anchors.get_mut(t.index))
    else {
        return;
    };
    match edit.hit.part {
        Part::Point => {
            if independent && orig.is_corner() {
                // Alt on a corner pulls handles out instead of moving it.
                a.set_out_handle_mirrored(orig.point.0 + delta.0, orig.point.1 + delta.1);
            } else {
                *a = orig;
                a.translate(delta.0, delta.1);
            }
        }
        Part::OutHandle => {
            let h = (orig.out_handle.0 + delta.0, orig.out_handle.1 + delta.1);
            a.out_handle = h;
            if !independent {
                a.in_handle = opposite(orig.point, h, orig.in_handle);
            }
        }
        Part::InHandle => {
            let h = (orig.in_handle.0 + delta.0, orig.in_handle.1 + delta.1);
            a.in_handle = h;
            if !independent {
                a.out_handle = opposite(orig.point, h, orig.out_handle);
            }
        }
    }
}

/// The path with one anchor removed. A sub-path left with no anchors goes
/// too, so a path never carries an empty run that would flatten to nothing.
pub fn without_anchor(path: &Path, t: Target) -> Path {
    let mut out = path.clone();
    if let Some(sub) = out.subpaths.get_mut(t.sub) {
        if t.index < sub.anchors.len() {
            sub.anchors.remove(t.index);
        }
    }
    out.subpaths.retain(|s| !s.anchors.is_empty());
    out
}

/// The partner handle for `moved`: opposite direction through `point`, keeping
/// the partner's own length so the two lengths stay independent while the
/// curve stays smooth.
fn opposite(point: (f32, f32), moved: (f32, f32), partner: (f32, f32)) -> (f32, f32) {
    let (mx, my) = (moved.0 - point.0, moved.1 - point.1);
    let m = (mx * mx + my * my).sqrt();
    let len = dist2(partner, point).sqrt();
    if m < f32::EPSILON || len < f32::EPSILON {
        // Nothing to keep smooth against: the partner is on the point (a
        // corner) or the moved handle has collapsed onto it.
        return partner;
    }
    (point.0 - mx / m * len, point.1 - my / m * len)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sable_core::path::SubPath;

    fn curve() -> Path {
        let mut p = Path::new("p");
        p.subpaths.push(SubPath::new(
            vec![
                Anchor::corner(0.0, 0.0),
                Anchor::smooth(50.0, 0.0, 10.0, 0.0),
                Anchor::corner(100.0, 0.0),
            ],
            false,
        ));
        p
    }

    fn edit(path: &Path, hit: Hit, start: (f32, f32)) -> Edit {
        Edit {
            index: 0,
            hit,
            start,
            original: path.clone(),
            working: path.clone(),
        }
    }

    #[test]
    fn the_nearest_anchor_is_picked_within_the_radius() {
        let p = curve();
        let h = hit(&p, (51.0, 1.0), 6.0, None).unwrap();
        assert_eq!(h.target, Target { sub: 0, index: 1 });
        assert_eq!(h.part, Part::Point);
        assert!(hit(&p, (51.0, 20.0), 6.0, None).is_none());
    }

    #[test]
    fn handles_are_only_grabbable_on_the_selected_anchor() {
        let p = curve();
        // (60, 0) is the out handle of anchor 1.
        let unselected = hit(&p, (60.0, 0.0), 4.0, None);
        assert!(unselected.is_none());
        let sel = Target { sub: 0, index: 1 };
        let h = hit(&p, (60.0, 0.0), 4.0, Some(sel)).unwrap();
        assert_eq!(h.part, Part::OutHandle);
    }

    #[test]
    fn dragging_an_anchor_carries_its_handles() {
        let p = curve();
        let h = Hit {
            target: Target { sub: 0, index: 1 },
            part: Part::Point,
        };
        let mut e = edit(&p, h, (50.0, 0.0));
        drag(&mut e, (55.0, 12.0), false);
        let a = anchor(&e.working, h.target).unwrap();
        assert_eq!(a.point, (55.0, 12.0));
        assert_eq!(a.out_handle, (65.0, 12.0));
        assert_eq!(a.in_handle, (45.0, 12.0));
        // The other anchors are untouched.
        assert_eq!(e.working.subpaths[0].anchors[0], p.subpaths[0].anchors[0]);
    }

    #[test]
    fn a_handle_drag_keeps_the_curve_smooth_and_the_partner_length() {
        let p = curve();
        let h = Hit {
            target: Target { sub: 0, index: 1 },
            part: Part::OutHandle,
        };
        let mut e = edit(&p, h, (60.0, 0.0));
        // Swing the out handle (length 10) up to point straight up, length 30.
        drag(&mut e, (50.0, -30.0), false);
        let a = anchor(&e.working, h.target).unwrap();
        assert_eq!(a.out_handle, (50.0, -30.0));
        // The partner points straight down and keeps its original length 10.
        assert!((a.in_handle.0 - 50.0).abs() < 1e-3, "{:?}", a.in_handle);
        assert!((a.in_handle.1 - 10.0).abs() < 1e-3, "{:?}", a.in_handle);
    }

    #[test]
    fn alt_moves_one_handle_alone() {
        let p = curve();
        let h = Hit {
            target: Target { sub: 0, index: 1 },
            part: Part::OutHandle,
        };
        let mut e = edit(&p, h, (60.0, 0.0));
        drag(&mut e, (50.0, -30.0), true);
        let a = anchor(&e.working, h.target).unwrap();
        assert_eq!(a.in_handle, (40.0, 0.0));
    }

    #[test]
    fn alt_dragging_a_corner_pulls_out_mirrored_handles() {
        let p = curve();
        let h = Hit {
            target: Target { sub: 0, index: 0 },
            part: Part::Point,
        };
        let mut e = edit(&p, h, (0.0, 0.0));
        drag(&mut e, (0.0, 20.0), true);
        let a = anchor(&e.working, h.target).unwrap();
        assert_eq!(a.point, (0.0, 0.0), "the point itself stays put");
        assert_eq!(a.out_handle, (0.0, 20.0));
        assert_eq!(a.in_handle, (0.0, -20.0));
    }

    #[test]
    fn dragging_back_to_the_start_restores_the_original() {
        let p = curve();
        let h = Hit {
            target: Target { sub: 0, index: 1 },
            part: Part::Point,
        };
        let mut e = edit(&p, h, (50.0, 0.0));
        drag(&mut e, (80.0, 30.0), false);
        drag(&mut e, (50.0, 0.0), false);
        assert_eq!(e.working, p);
    }

    #[test]
    fn removing_an_anchor_drops_it_and_an_emptied_subpath() {
        let p = curve();
        let t = Target { sub: 0, index: 1 };
        let q = without_anchor(&p, t);
        assert_eq!(q.subpaths[0].anchors.len(), 2);
        let mut one = Path::new("one");
        one.subpaths
            .push(SubPath::new(vec![Anchor::corner(1.0, 1.0)], false));
        assert!(without_anchor(&one, Target { sub: 0, index: 0 })
            .subpaths
            .is_empty());
        // A stale target changes nothing.
        assert_eq!(without_anchor(&p, Target { sub: 7, index: 7 }), p);
    }

    #[test]
    fn a_stale_target_does_not_panic() {
        let p = curve();
        let h = Hit {
            target: Target { sub: 9, index: 9 },
            part: Part::Point,
        };
        let mut e = edit(&p, h, (0.0, 0.0));
        drag(&mut e, (5.0, 5.0), false);
        assert_eq!(e.working, p);
    }
}
