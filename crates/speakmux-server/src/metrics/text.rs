//! The numbers in the text format of Prometheus, version 0.0.4.

use std::fmt::Write as _;

use super::series::{Kind, Labels, Series, Value};
use super::{Snapshot, whole};

/// The type of the answer.
pub(super) const CONTENT_TYPE: &str = "text/plain; version=0.0.4; charset=utf-8";

/// `snapshot` as text: for each family its help, its type and a line for each
/// series, or for times, for each bound.
pub(super) fn text(snapshot: &Snapshot) -> String {
    let mut out = String::new();
    let mut last = "";
    for (labels, series) in &snapshot.series {
        let family = series.family;
        let name = family.prometheus_name();
        if family.name != last {
            last = family.name;
            let kind = match family.kind {
                Kind::Count => "counter",
                Kind::Now => "gauge",
                Kind::Times(_) => "histogram",
            };
            // Writing to a string does not fail.
            let _ = writeln!(out, "# HELP {name} {}", family.help);
            let _ = writeln!(out, "# TYPE {name} {kind}");
        }
        lines(&mut out, &name, labels, series);
    }
    out
}

fn lines(out: &mut String, name: &str, labels: &Labels, series: &Series) {
    match (&series.value, series.family.kind) {
        (Value::Times(times), Kind::Times(bounds)) => {
            let mut under = 0;
            for (place, bucket) in times.buckets.iter().enumerate() {
                under += bucket;
                let bound = bounds
                    .get(place)
                    .map_or_else(|| "+Inf".to_owned(), |bound| seconds(*bound).to_string());
                let labels = written(labels, Some(&bound));
                let _ = writeln!(out, "{name}_bucket{labels} {under}");
            }
            let labels = written(labels, None);
            let _ = writeln!(out, "{name}_sum{labels} {}", seconds(times.sum_ms));
            let _ = writeln!(out, "{name}_count{labels} {under}");
        }
        (Value::Number(number), _) => {
            let _ = writeln!(out, "{name}{} {number}", written(labels, None));
        }
        (Value::Times(_), _) => {}
    }
}

/// The labels in braces, with `le` for a bound; nothing when there are none.
fn written(labels: &Labels, bound: Option<&str>) -> String {
    let mut pairs: Vec<String> = labels
        .0
        .iter()
        .map(|(name, value)| format!("{name}=\"{}\"", escaped(value)))
        .collect();
    pairs.extend(bound.map(|bound| format!("le=\"{bound}\"")));
    if pairs.is_empty() {
        String::new()
    } else {
        format!("{{{}}}", pairs.join(","))
    }
}

/// A value as the format writes one between quotes.
fn escaped(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
}

pub(super) fn seconds(millis: u64) -> f64 {
    whole(millis) / 1_000.0
}
