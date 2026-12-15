//! The rules for a model's limits: its numbers and its lists of formats.

use super::{Rule, Violation, violation};
use crate::manifest::Model;
use crate::speech::AudioFormat;

/// Checks the limits of `model`, found at `key`: no number is 0, and every
/// name in `input_formats` and `output_formats` is one of the table of
/// [`AudioFormat::manifest_names`].
pub(super) fn check_limits(key: &str, model: &Model, out: &mut Vec<Violation>) {
    let limits = [
        ("max_clip_seconds", model.max_clip_seconds.map(u64::from)),
        ("max_bytes", model.max_bytes),
        ("max_chars", model.max_chars.map(u64::from)),
    ];
    for (name, value) in limits {
        if value == Some(0) {
            out.push(violation(
                Rule::InvalidLimit,
                format!("{key}.{name}"),
                format!(
                    "model {:?} has {name} = 0; omit a limit that is unknown",
                    model.id
                ),
            ));
        }
    }
    let lists = [
        ("input_formats", &model.input_formats),
        ("output_formats", &model.output_formats),
    ];
    for (list, names) in lists {
        for name in names {
            if AudioFormat::from_manifest_name(name).is_none() {
                out.push(violation(
                    Rule::UnknownFormat,
                    format!("{key}.{list}"),
                    format!(
                        "model {:?} lists {name:?} in {list}, which is not a format name; the \
                         names are {}",
                        model.id,
                        known_names()
                    ),
                ));
            }
        }
    }
}

/// Every name of the table, in the order of [`AudioFormat::ALL`].
fn known_names() -> String {
    AudioFormat::ALL
        .iter()
        .flat_map(|format| format.manifest_names().iter().copied())
        .collect::<Vec<_>>()
        .join(", ")
}
