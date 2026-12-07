//! Prints a valid script, so the documented example stays in step with serde.
use sable_core::command::Command;
use sable_core::filter::Filter;
use sable_core::prelude::{Adjustment, Curve, Curves};

fn main() {
    let curves = Curves::from_rgb(Curve::from_points(vec![
        (0.0, 0.0),
        (128.0, 150.0),
        (255.0, 255.0),
    ]));

    let script = vec![
        Command::AddAdjustmentLayer {
            adjustment: Adjustment::Curves { curves },
        },
        Command::ApplyFilter {
            filter: Filter::Sharpen {
                amount: 0.6,
                radius: 1.8,
            },
        },
    ];
    println!("{}", serde_json::to_string_pretty(&script).unwrap());
}
