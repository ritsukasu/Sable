//! Conditionals, layers chosen by name, and per-file variables for actions.

use sable_core::command::Condition;
use sable_core::prelude::*;

fn doc(w: u32, h: u32) -> Document {
    Document::new(w, h, Some(Rgba::WHITE)).unwrap()
}

fn add(d: &mut Document, name: &str) {
    Command::AddLayer {
        name: Some(name.into()),
    }
    .apply(d)
    .unwrap();
}

#[test]
fn select_layer_named_makes_that_layer_active_and_errors_when_missing() {
    let mut d = doc(8, 8);
    add(&mut d, "Logo");
    add(&mut d, "Top");
    let logo = d.layers.iter().find(|l| l.name == "Logo").unwrap().id;
    Command::SelectLayerNamed {
        name: "Logo".into(),
    }
    .apply(&mut d)
    .unwrap();
    assert_eq!(d.active, logo);
    let err = Command::SelectLayerNamed {
        name: "Nope".into(),
    }
    .apply(&mut d);
    assert!(err.is_err());
    assert_eq!(
        d.active, logo,
        "a failed lookup leaves the active layer alone"
    );
}

#[test]
fn when_runs_then_or_otherwise_by_the_condition() {
    let rename = |n: &str| Command::RenameLayer {
        layer: None,
        name: n.into(),
    };
    let cmd = Command::When {
        condition: Condition::Landscape,
        then: vec![rename("wide")],
        otherwise: vec![rename("tall")],
    };
    let mut wide = doc(20, 10);
    cmd.apply(&mut wide).unwrap();
    assert_eq!(wide.active_layer().unwrap().name, "wide");
    let mut tall = doc(10, 20);
    cmd.apply(&mut tall).unwrap();
    assert_eq!(tall.active_layer().unwrap().name, "tall");
}

#[test]
fn conditions_cover_size_layers_and_selection() {
    let mut d = doc(100, 50);
    add(&mut d, "Logo");
    assert!(Condition::WiderThan { px: 99 }.holds(&d));
    assert!(!Condition::WiderThan { px: 100 }.holds(&d));
    assert!(Condition::TallerThan { px: 49 }.holds(&d));
    assert!(Condition::LayerExists {
        name: "Logo".into()
    }
    .holds(&d));
    assert!(!Condition::LayerExists {
        name: "Nope".into()
    }
    .holds(&d));
    assert!(!Condition::HasSelection.holds(&d));
    Command::SelectRect {
        rect: Rect::new(0, 0, 5, 5),
        mode: SelectionOp::Replace,
    }
    .apply(&mut d)
    .unwrap();
    assert!(Condition::HasSelection.holds(&d));
    assert!(Condition::Not {
        condition: Box::new(Condition::Portrait)
    }
    .holds(&d));
}

#[test]
fn variables_fill_in_text_fields_of_a_command() {
    let cmd = Command::RenameLayer {
        layer: None,
        name: "{file} {width}x{height}".into(),
    };
    let out = cmd.with_variables(&[
        ("file", "cat".into()),
        ("width", "640".into()),
        ("height", "480".into()),
    ]);
    match out {
        Command::RenameLayer { name, .. } => assert_eq!(name, "cat 640x480"),
        _ => panic!("same command"),
    }
}

#[test]
fn the_json_form_documented_in_the_readme_parses_and_runs() {
    let text = r#"{"op":"when","condition":{"if":"landscape"},
        "then":[{"op":"rename-layer","name":"wide"}],"otherwise":[]}"#;
    let cmd: Command = serde_json::from_str(text).unwrap();
    let mut d = doc(20, 10);
    cmd.apply(&mut d).unwrap();
    assert_eq!(d.active_layer().unwrap().name, "wide");
}
