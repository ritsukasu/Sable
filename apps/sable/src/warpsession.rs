//! The tools that work on a handful of draggable points and apply on Enter:
//! Perspective Crop, Warp, Puppet Warp and Perspective Warp, plus the Magnetic
//! Lasso, which collects anchors instead.
//!
//! Each keeps its own session, as Free Transform does: the layer is restored
//! from a snapshot before every preview, so nothing compounds, and the real
//! command runs once on Enter, which makes it one undo step.

use crate::app::App;
use crate::tools::Tool;
use sable_core::command::Command;
use sable_core::pixmap::Pixmap;

type Pt = (f32, f32);

/// How far from a point, in screen pixels, a press still grabs it.
const GRAB: f32 = 10.0;

/// Cells each way in the Warp grid.
pub const WARP_CELLS: u32 = 3;

#[derive(Debug, Clone)]
pub struct PointSession {
    pub tool: Tool,
    /// The active layer before any preview. `None` for Perspective Crop,
    /// which shows an outline rather than a result.
    pub before: Option<Pixmap>,
    /// Where the points began.
    pub home: Vec<Pt>,
    /// Where they are now.
    pub points: Vec<Pt>,
    pub grab: Option<usize>,
}

#[derive(Debug, Clone)]
pub struct MagneticSession {
    pub anchors: Vec<Pt>,
    /// The line already laid between each pair of anchors, one entry per leg.
    pub legs: Vec<Vec<Pt>>,
    /// What the line would follow from the last anchor to the pointer.
    pub preview: Vec<Pt>,
    /// The picture the line clings to, taken once when the lasso starts.
    pub edges: Pixmap,
}

fn quad_size(q: &[Pt]) -> (u32, u32) {
    let d = |a: Pt, b: Pt| (a.0 - b.0).hypot(a.1 - b.1);
    let w = (d(q[0], q[1]) + d(q[3], q[2])) / 2.0;
    let h = (d(q[0], q[3]) + d(q[1], q[2])) / 2.0;
    (w.round().max(1.0) as u32, h.round().max(1.0) as u32)
}

impl App {
    /// Opens the session for a point tool, from `select_tool`.
    pub fn begin_point_session(&mut self, tool: Tool) {
        if self.point_session.is_some() || !tool.uses_points() {
            return;
        }
        let (w, h) = (self.doc.width as f32, self.doc.height as f32);
        let corners = [(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)];
        let (home, before) = match tool {
            Tool::PerspectiveCrop => {
                let (ix, iy) = (w * 0.1, h * 0.1);
                (
                    vec![(ix, iy), (w - ix, iy), (w - ix, h - iy), (ix, h - iy)],
                    None,
                )
            }
            _ => {
                if !self.check_layer_editable() {
                    return;
                }
                let before = self.doc.active_layer().ok().map(|l| l.pixels.clone());
                let home = match tool {
                    Tool::Warp => {
                        let n = WARP_CELLS as usize;
                        let mut v = Vec::new();
                        for j in 0..=n {
                            for i in 0..=n {
                                v.push((w * i as f32 / n as f32, h * j as f32 / n as f32));
                            }
                        }
                        v
                    }
                    Tool::PerspectiveWarp => corners.to_vec(),
                    _ => Vec::new(), // Puppet Warp starts with no pins
                };
                (home, before)
            }
        };
        self.point_session = Some(PointSession {
            tool,
            before,
            points: home.clone(),
            home,
            grab: None,
        });
        self.status(tool.hint().to_string());
    }

    /// The command the session would apply, or `None` when there is nothing
    /// to apply yet.
    pub fn point_command(&self) -> Option<Command> {
        let s = self.point_session.as_ref()?;
        match s.tool {
            Tool::PerspectiveCrop => {
                let (width, height) = quad_size(&s.points);
                Some(Command::PerspectiveCrop {
                    quad: [s.points[0], s.points[1], s.points[2], s.points[3]],
                    width,
                    height,
                })
            }
            Tool::Warp => Some(Command::MeshWarp {
                cols: WARP_CELLS,
                rows: WARP_CELLS,
                points: s.points.clone(),
            }),
            Tool::PuppetWarp => (!s.points.is_empty()).then(|| Command::PuppetWarp {
                pins: s
                    .home
                    .iter()
                    .copied()
                    .zip(s.points.iter().copied())
                    .collect(),
            }),
            Tool::PerspectiveWarp => Some(Command::PerspectiveWarp {
                from: [s.home[0], s.home[1], s.home[2], s.home[3]],
                to: [s.points[0], s.points[1], s.points[2], s.points[3]],
            }),
            _ => None,
        }
    }

    /// Re-renders the live result from the untouched snapshot.
    pub fn preview_point_session(&mut self) {
        let Some(s) = &self.point_session else { return };
        let Some(before) = s.before.clone() else {
            return;
        };
        let cmd = self.point_command();
        if let Ok(layer) = self.doc.active_layer_mut() {
            layer.pixels = before;
        }
        if let Some(cmd) = cmd {
            let _ = cmd.apply(&mut self.doc);
        }
        self.texture_dirty = true;
    }

    fn restore_point_snapshot(&mut self) {
        let before = self.point_session.as_mut().and_then(|s| s.before.take());
        if let (Some(px), Ok(layer)) = (before, self.doc.active_layer_mut()) {
            layer.pixels = px;
        }
        self.mark_dirty();
    }

    pub fn confirm_point_session(&mut self) {
        let Some(cmd) = self.point_command() else {
            if self.point_session.is_some() {
                self.status("Place at least one pin first".into());
            }
            return;
        };
        let moved = self
            .point_session
            .as_ref()
            .is_some_and(|s| s.points != s.home || s.tool == Tool::PerspectiveCrop);
        self.restore_point_snapshot();
        self.point_session = None;
        if moved {
            self.run(cmd);
        } else {
            self.status("Nothing was changed".into());
        }
    }

    pub fn cancel_point_session(&mut self) {
        if self.point_session.is_none() {
            return;
        }
        self.restore_point_snapshot();
        self.point_session = None;
        self.status("Cancelled".into());
    }

    fn nearest_point(&self, p: Pt) -> Option<usize> {
        let s = self.point_session.as_ref()?;
        let reach = GRAB / self.view.zoom.max(0.01);
        s.points
            .iter()
            .enumerate()
            .map(|(i, q)| (i, (q.0 - p.0).hypot(q.1 - p.1)))
            .filter(|&(_, d)| d <= reach)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    }

    /// A press: pick up the point under the pointer, if any.
    pub fn point_press(&mut self, p: Pt) {
        let hit = self.nearest_point(p);
        if let Some(s) = &mut self.point_session {
            s.grab = hit;
        }
    }

    pub fn point_drag(&mut self, p: Pt) {
        let Some(s) = &mut self.point_session else {
            return;
        };
        let Some(i) = s.grab else { return };
        if !(p.0.is_finite() && p.1.is_finite()) {
            return;
        }
        s.points[i] = p;
        self.preview_point_session();
    }

    pub fn point_release(&mut self) {
        if let Some(s) = &mut self.point_session {
            s.grab = None;
        }
    }

    /// A click without a drag: Puppet Warp drops a pin.
    pub fn point_click(&mut self, p: Pt) {
        if self.nearest_point(p).is_some() {
            return;
        }
        if let Some(s) = &mut self.point_session {
            if s.tool == Tool::PuppetWarp && s.points.len() < 64 {
                s.home.push(p);
                s.points.push(p);
            }
        }
    }

    // --- Magnetic Lasso ---

    pub fn begin_magnetic(&mut self) {
        if self.magnetic.is_some() {
            return;
        }
        match self.doc.composite() {
            Ok(edges) => {
                self.magnetic = Some(MagneticSession {
                    anchors: Vec::new(),
                    legs: Vec::new(),
                    preview: Vec::new(),
                    edges,
                });
                self.status(Tool::MagneticLasso.hint().to_string());
            }
            Err(e) => self.fail(e.to_string()),
        }
    }

    pub fn magnetic_click(&mut self, p: Pt) {
        if self.magnetic.is_none() {
            self.begin_magnetic();
        }
        let search = self.opts.magnetic_width;
        if let Some(m) = &mut self.magnetic {
            if m.anchors.len() < 500 {
                if let Some(&last) = m.anchors.last() {
                    m.legs
                        .push(sable_core::magnetic::trace(&m.edges, last, p, search));
                }
                m.anchors.push(p);
                m.preview.clear();
            }
        }
    }

    /// The pointer moved: recompute the line from the last anchor to it.
    pub fn magnetic_move(&mut self, p: Pt) {
        let search = self.opts.magnetic_width;
        let Some(m) = &mut self.magnetic else { return };
        let Some(&last) = m.anchors.last() else {
            return;
        };
        m.preview = sable_core::magnetic::trace(&m.edges, last, p, search);
    }

    pub fn magnetic_undo_anchor(&mut self) {
        if let Some(m) = &mut self.magnetic {
            m.anchors.pop();
            m.legs.pop();
            m.preview.clear();
        }
    }

    pub fn magnetic_finish(&mut self, closed: bool) {
        let Some(m) = self.magnetic.take() else {
            return;
        };
        if m.anchors.len() < 2 {
            self.status("A magnetic lasso needs at least two points".into());
            return;
        }
        let mode = self.opts.selection_op;
        self.run(Command::SelectMagnetic {
            anchors: m.anchors,
            closed,
            search: self.opts.magnetic_width,
            mode,
        });
    }

    pub fn cancel_magnetic(&mut self) {
        if self.magnetic.take().is_some() {
            self.status("Magnetic lasso cancelled".into());
        }
    }
}
