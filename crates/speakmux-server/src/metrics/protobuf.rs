//! The numbers as the message a collector takes over OTLP:
//! `ExportMetricsServiceRequest` of OpenTelemetry's protocol, in the binary
//! form of Protocol Buffers.
//!
//! Only this one message is written, and nothing is read, so the few lines
//! below stand in for OpenTelemetry's own packages, which would be a large
//! part of the program (decision record 0018). A test reads what they write
//! with those packages.

use super::otlp::Moved;
use super::series::{Kind, Labels, Series, Times, Value};
use super::text::seconds;
use speakmux_core::config::Temporality;

/// A message while it is written: each field after the last.
#[derive(Default)]
struct Message(Vec<u8>);

/// How a field is written: the low bits of its tag.
#[derive(Clone, Copy)]
enum Wire {
    Number = 0,
    Eight = 1,
    Bytes = 2,
}

impl Message {
    fn varint(&mut self, mut value: u64) {
        while value >= 0x80 {
            // The low seven bits, and a mark that more follow.
            self.0.push(u8::try_from(value & 0x7f).unwrap_or(0) | 0x80);
            value >>= 7;
        }
        self.0.push(u8::try_from(value).unwrap_or(0));
    }

    fn tag(&mut self, field: u32, wire: Wire) {
        self.varint(u64::from(field) << 3 | wire as u64);
    }

    fn number(mut self, field: u32, value: u64) -> Self {
        self.tag(field, Wire::Number);
        self.varint(value);
        self
    }

    fn fixed(mut self, field: u32, value: u64) -> Self {
        self.tag(field, Wire::Eight);
        self.0.extend(value.to_le_bytes());
        self
    }

    fn double(self, field: u32, value: f64) -> Self {
        self.fixed(field, value.to_bits())
    }

    fn bytes(mut self, field: u32, value: &[u8]) -> Self {
        self.tag(field, Wire::Bytes);
        self.varint(u64::try_from(value.len()).unwrap_or(u64::MAX));
        self.0.extend(value);
        self
    }

    fn text(self, field: u32, value: &str) -> Self {
        self.bytes(field, value.as_bytes())
    }

    fn message(self, field: u32, value: &Self) -> Self {
        self.bytes(field, &value.0)
    }

    fn messages(self, field: u32, values: impl IntoIterator<Item = Self>) -> Self {
        values
            .into_iter()
            .fold(self, |message, value| message.message(field, &value))
    }

    /// A list of values of eight bytes each, in one field.
    fn packed(self, field: u32, values: impl Iterator<Item = u64>) -> Self {
        let packed: Vec<u8> = values.flat_map(u64::to_le_bytes).collect();
        self.bytes(field, &packed)
    }
}

/// `moved` as the body of a sending, from the gateway that `resource` says.
pub(super) fn request(resource: &Labels, moved: &Moved, temporality: Temporality) -> Vec<u8> {
    let scope = Message::default()
        .text(1, "speakmux")
        .text(2, env!("CARGO_PKG_VERSION"));
    let families = moved
        .series
        .chunk_by(|(_, one), (_, next)| one.family.name == next.family.name);
    let scope_metrics = Message::default().message(1, &scope).messages(
        2,
        families.filter_map(|family| metric(family, moved, temporality)),
    );
    let resource_metrics = Message::default()
        .message(1, &Message::default().messages(1, attributes(resource)))
        .message(2, &scope_metrics);
    Message::default().message(1, &resource_metrics).0
}

/// One family with all its series.
fn metric(family: &[(Labels, Series)], moved: &Moved, temporality: Temporality) -> Option<Message> {
    let of = family.first()?.1.family;
    let temporality = match temporality {
        Temporality::Delta => 1,
        Temporality::Cumulative => 2,
    };
    let points = family
        .iter()
        .map(|(labels, series)| point(labels, series, moved));
    let points = Message::default().messages(1, points);
    let (field, data) = match of.kind {
        Kind::Now => (5, points),
        Kind::Count => (7, points.number(2, temporality).number(3, 1)),
        Kind::Times(_) => (9, points.number(2, temporality)),
    };
    let named = Message::default().text(1, of.name).text(2, of.help);
    Some(named.text(3, of.unit).message(field, &data))
}

fn point(labels: &Labels, series: &Series, moved: &Moved) -> Message {
    let times = Message::default().fixed(2, moved.since).fixed(3, moved.at);
    match (&series.value, series.family.kind) {
        (Value::Times(spread), Kind::Times(bounds)) => {
            spread_of(times, spread, bounds).messages(9, attributes(labels))
        }
        (Value::Number(number), _) => times.double(4, *number).messages(7, attributes(labels)),
        (Value::Times(_), _) => times,
    }
}

fn spread_of(point: Message, spread: &Times, bounds: &[u64]) -> Message {
    let bounds = bounds.iter().map(|bound| seconds(*bound).to_bits());
    point
        .fixed(4, spread.count())
        .double(5, seconds(spread.sum_ms))
        .packed(6, spread.buckets.iter().copied())
        .packed(7, bounds)
}

/// Each label as a `KeyValue` whose value is text.
fn attributes(labels: &Labels) -> impl Iterator<Item = Message> {
    labels.0.iter().map(|(name, value)| {
        let value = Message::default().text(1, value);
        Message::default().text(1, name).message(2, &value)
    })
}
