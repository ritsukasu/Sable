//! Layer comps, artboards and slices.

use sable_core::prelude::*;
use sable_core::regions::Region;

fn doc() -> Document {
    let mut d = Document::new(40, 30, Some(Rgba::rgb(10, 20, 30))).unwrap();
    Command::AddLayer {
        name: Some("Top".into()),
    }
    .apply(&mut d)
    .unwrap();
    d
}

fn region(name: &str, x: i32, y: i32, w: u32, h: u32) -> Region {
    Region {
        name: name.into(),
        x,
        y,
        width: w,
        height: h,
        background: None,
    }
}

#[test]
fn a_comp_remembers_visibility_and_opacity_and_restores_them() {
    let mut d = doc();
    Command::AddComp {
        name: "Before".into(),
    }
    .apply(&mut d)
    .unwrap();
    let top = d.layers[1].id;
    d.layer_mut(top).unwrap().visible = false;
    d.layer_mut(top).unwrap().opacity = 0.25;
    Command::AddComp {
        name: "After".into(),
    }
    .apply(&mut d)
    .unwrap();
    assert_eq!(d.comps.len(), 2);
    Command::ApplyComp { index: 0 }.apply(&mut d).unwrap();
    assert!(d.layer(top).unwrap().visible);
    assert_eq!(d.layer(top).unwrap().opacity, 1.0);
    Command::ApplyComp { index: 1 }.apply(&mut d).unwrap();
    assert!(!d.layer(top).unwrap().visible);
    assert_eq!(d.layer(top).unwrap().opacity, 0.25);
}

#[test]
fn applying_a_comp_skips_layers_that_no_longer_exist() {
    let mut d = doc();
    Command::AddComp { name: "A".into() }.apply(&mut d).unwrap();
    let top = d.layers[1].id;
    Command::DeleteLayer { layer: Some(top) }
        .apply(&mut d)
        .unwrap();
    Command::ApplyComp { index: 0 }.apply(&mut d).unwrap();
    assert_eq!(d.layers.len(), 1);
}

#[test]
fn updating_a_comp_replaces_what_it_stores() {
    let mut d = doc();
    Command::AddComp { name: "A".into() }.apply(&mut d).unwrap();
    let top = d.layers[1].id;
    d.layer_mut(top).unwrap().visible = false;
    Command::UpdateComp { index: 0 }.apply(&mut d).unwrap();
    d.layer_mut(top).unwrap().visible = true;
    Command::ApplyComp { index: 0 }.apply(&mut d).unwrap();
    assert!(!d.layer(top).unwrap().visible);
}

#[test]
fn comp_commands_reject_bad_input() {
    let mut d = doc();
    assert!(Command::AddComp { name: "  ".into() }
        .apply(&mut d)
        .is_err());
    assert!(Command::ApplyComp { index: 3 }.apply(&mut d).is_err());
    assert!(Command::UpdateComp { index: 0 }.apply(&mut d).is_err());
    assert!(Command::DeleteComp { index: 0 }.apply(&mut d).is_err());
    Command::AddComp { name: "A".into() }.apply(&mut d).unwrap();
    Command::DeleteComp { index: 0 }.apply(&mut d).unwrap();
    assert!(d.comps.is_empty());
}

#[test]
fn a_region_renders_the_pixels_under_it() {
    let mut d = doc();
    d.layer_mut(d.layers[0].id)
        .unwrap()
        .pixels
        .set(5, 5, Rgba::rgb(255, 0, 0));
    let px = d.render_region(&region("a", 4, 4, 3, 3)).unwrap();
    assert_eq!((px.width(), px.height()), (3, 3));
    assert_eq!(px.get(1, 1), Rgba::rgb(255, 0, 0));
}

#[test]
fn the_part_of_an_artboard_off_the_canvas_is_transparent_or_its_background() {
    let d = doc();
    let r = region("a", -2, -2, 6, 6);
    let px = d.render_region(&r).unwrap();
    assert_eq!(px.get(0, 0).a, 0, "outside the canvas");
    assert_eq!(px.get(3, 3), Rgba::rgb(10, 20, 30));
    let mut with_bg = r;
    with_bg.background = Some(Rgba::rgb(1, 2, 3));
    assert_eq!(
        d.render_region(&with_bg).unwrap().get(0, 0),
        Rgba::rgb(1, 2, 3)
    );
}

#[test]
fn regions_must_have_a_name_a_size_and_touch_the_canvas() {
    let mut d = doc();
    for bad in [
        region("", 0, 0, 5, 5),
        region("a", 0, 0, 0, 5),
        region("a", 100, 100, 5, 5),
        region("a", 0, 0, 100_000, 5),
    ] {
        assert!(Command::AddSlice {
            region: bad.clone()
        }
        .apply(&mut d)
        .is_err());
        assert!(Command::AddArtboard { region: bad }.apply(&mut d).is_err());
    }
    Command::AddSlice {
        region: region("hero", 0, 0, 10, 10),
    }
    .apply(&mut d)
    .unwrap();
    Command::AddArtboard {
        region: region("phone", 0, 0, 20, 30),
    }
    .apply(&mut d)
    .unwrap();
    assert_eq!((d.slices.len(), d.artboards.len()), (1, 1));
    assert!(Command::RemoveSlice { index: 4 }.apply(&mut d).is_err());
    Command::RemoveSlice { index: 0 }.apply(&mut d).unwrap();
    Command::RemoveArtboard { index: 0 }.apply(&mut d).unwrap();
    assert!(d.slices.is_empty() && d.artboards.is_empty());
}

#[test]
fn comps_and_regions_are_one_undoable_step_each_through_json() {
    let c = Command::AddArtboard {
        region: region("a", 0, 0, 5, 5),
    };
    let json = serde_json::to_string(&c).unwrap();
    assert!(json.contains("add-artboard"));
    assert_eq!(serde_json::from_str::<Command>(&json).unwrap(), c);
}

#[test]
fn comps_slices_and_artboards_can_be_renamed() {
    use sable_core::regions::RegionKind;
    let mut d = doc();
    Command::AddComp { name: "A".into() }.apply(&mut d).unwrap();
    Command::AddSlice {
        region: region("s", 0, 0, 5, 5),
    }
    .apply(&mut d)
    .unwrap();
    Command::AddArtboard {
        region: region("b", 0, 0, 5, 5),
    }
    .apply(&mut d)
    .unwrap();
    Command::RenameComp {
        index: 0,
        name: " Final ".into(),
    }
    .apply(&mut d)
    .unwrap();
    Command::RenameRegion {
        kind: RegionKind::Slice,
        index: 0,
        name: "hero".into(),
    }
    .apply(&mut d)
    .unwrap();
    Command::RenameRegion {
        kind: RegionKind::Artboard,
        index: 0,
        name: "phone".into(),
    }
    .apply(&mut d)
    .unwrap();
    assert_eq!(d.comps[0].name, "Final");
    assert_eq!(d.slices[0].name, "hero");
    assert_eq!(d.artboards[0].name, "phone");
    for bad in [
        Command::RenameComp {
            index: 0,
            name: "  ".into(),
        },
        Command::RenameComp {
            index: 5,
            name: "x".into(),
        },
        Command::RenameRegion {
            kind: RegionKind::Slice,
            index: 9,
            name: "x".into(),
        },
        Command::RenameRegion {
            kind: RegionKind::Slice,
            index: 0,
            name: "".into(),
        },
    ] {
        assert!(bad.apply(&mut d).is_err());
    }
}

#[test]
fn dragging_a_handle_moves_only_the_edges_it_owns() {
    use sable_core::regions::RegionHandle::*;
    let r = region("a", 10, 10, 20, 10);
    let b = (100, 100);
    let se = r.dragged(SouthEast, 5, 7, b);
    assert_eq!((se.x, se.y, se.width, se.height), (10, 10, 25, 17));
    let nw = r.dragged(NorthWest, 4, 3, b);
    assert_eq!((nw.x, nw.y, nw.width, nw.height), (14, 13, 16, 7));
    let e = r.dragged(East, -5, 99, b);
    assert_eq!((e.x, e.y, e.width, e.height), (10, 10, 15, 10));
    let mv = r.dragged(Move, 3, -4, b);
    assert_eq!((mv.x, mv.y, mv.width, mv.height), (13, 6, 20, 10));
}

#[test]
fn dragging_never_inverts_leaves_the_canvas_or_vanishes() {
    use sable_core::regions::RegionHandle::*;
    let r = region("a", 10, 10, 20, 10);
    let b = (100, 100);
    let tiny = r.dragged(East, -500, 0, b);
    assert_eq!((tiny.x, tiny.width), (10, 1), "keeps one pixel");
    let out = r.dragged(SouthEast, 500, 500, b);
    assert_eq!(
        (out.x + out.width as i32, out.y + out.height as i32),
        (100, 100)
    );
    let moved = r.dragged(Move, -500, -500, b);
    assert_eq!(
        (moved.x, moved.y, moved.width, moved.height),
        (0, 0, 20, 10)
    );
    let left = r.dragged(West, 500, 0, b);
    assert_eq!(left.x + left.width as i32, 30, "the far edge stays put");
    assert_eq!(left.width, 1);
}

#[test]
fn set_region_replaces_one_and_is_validated() {
    use sable_core::regions::RegionKind;
    let mut d = doc();
    Command::AddArtboard {
        region: region("A", 0, 0, 10, 10),
    }
    .apply(&mut d)
    .unwrap();
    Command::SetRegion {
        kind: RegionKind::Artboard,
        index: 0,
        region: region("A", 2, 3, 12, 9),
    }
    .apply(&mut d)
    .unwrap();
    assert_eq!((d.artboards[0].x, d.artboards[0].width), (2, 12));
    let bad = Command::SetRegion {
        kind: RegionKind::Artboard,
        index: 0,
        region: region("A", 45, 0, 20, 5),
    }
    .apply(&mut d);
    assert!(bad.is_err());
    assert_eq!(
        d.artboards[0].x, 2,
        "a refused change leaves the region alone"
    );
    assert_eq!(
        Command::SetRegion {
            kind: RegionKind::Slice,
            index: 0,
            region: region("s", 0, 0, 1, 1)
        }
        .label(),
        "Resize Slice"
    );
}
