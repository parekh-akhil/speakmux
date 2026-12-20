//! The fields of a speech request, taken from its JSON body as the parser
//! meets them.
//!
//! A body is never made into a `serde_json::Value`: that costs far more
//! than the body (a long list of small objects, about 90 times its size).
//! Each of the fields the gateway reads is kept as it comes, and every other
//! value is skipped by the parser without being held. The checks of a field,
//! and its errors, are in [`body`](super::body): here a value of the wrong
//! type is kept as such, so that the error is the one the checks give, in the
//! order they give them.

use std::fmt;

use serde::Deserialize;
use serde::de::{self, Deserializer, IgnoredAny, MapAccess, SeqAccess, Visitor};

use crate::model::MODEL;

pub(super) const INPUT: &str = "input";
pub(super) const VOICE: &str = "voice";
pub(super) const RESPONSE_FORMAT: &str = "response_format";
pub(super) const SPEED: &str = "speed";
pub(super) const LANGUAGE: &str = "language";
pub(super) const INSTRUCTIONS: &str = "instructions";
pub(super) const STREAM_FORMAT: &str = "stream_format";
/// The member that names a voice written as an object.
const VOICE_ID: &str = "id";

/// What a body holds, as far as a request goes.
pub(crate) enum Payload {
    /// A JSON object: the fields of the request.
    Object(Fields),
    /// Any other JSON value.
    NotAnObject,
}

/// The fields of a request. A field that is absent is `null`; one that is
/// written more than once is the last one written, as in any JSON object.
#[derive(Default)]
pub(crate) struct Fields {
    pub(crate) model: Field,
    pub(crate) input: Field,
    pub(crate) voice: Field,
    pub(crate) response_format: Field,
    pub(crate) speed: Field,
    pub(crate) language: Field,
    pub(crate) instructions: Field,
    pub(crate) stream_format: Field,
}

/// A value, as far as the checks of a field look at it.
#[derive(Default)]
pub(crate) enum Field {
    /// `null`, or not there.
    #[default]
    Null,
    Text(String),
    Number(f64),
    /// An object, as the OpenAI API writes a custom voice: `id` is its last
    /// member of that name, `null` when it has none. Its other members are
    /// skipped.
    Object {
        id: Box<Field>,
    },
    /// A boolean or a list, which no field takes.
    Other,
}

/// The name of a member of a body: one the gateway reads, or another.
enum Key {
    Model,
    Input,
    Voice,
    ResponseFormat,
    Speed,
    Language,
    Instructions,
    StreamFormat,
    Id,
    Other,
}

impl<'de> Deserialize<'de> for Payload {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(PayloadVisitor)
    }
}

struct PayloadVisitor;

impl<'de> Visitor<'de> for PayloadVisitor {
    type Value = Payload;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a JSON value")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Payload, A::Error> {
        let mut fields = Fields::default();
        while let Some(key) = map.next_key()? {
            match key {
                Key::Model => fields.model = map.next_value()?,
                Key::Input => fields.input = map.next_value()?,
                Key::Voice => fields.voice = map.next_value()?,
                Key::ResponseFormat => fields.response_format = map.next_value()?,
                Key::Speed => fields.speed = map.next_value()?,
                Key::Language => fields.language = map.next_value()?,
                Key::Instructions => fields.instructions = map.next_value()?,
                Key::StreamFormat => fields.stream_format = map.next_value()?,
                Key::Id | Key::Other => {
                    map.next_value::<IgnoredAny>()?;
                }
            }
        }
        Ok(Payload::Object(fields))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, seq: A) -> Result<Payload, A::Error> {
        skip_list(seq)?;
        Ok(Payload::NotAnObject)
    }

    fn visit_bool<E: de::Error>(self, _: bool) -> Result<Payload, E> {
        Ok(Payload::NotAnObject)
    }

    fn visit_i64<E: de::Error>(self, _: i64) -> Result<Payload, E> {
        Ok(Payload::NotAnObject)
    }

    fn visit_u64<E: de::Error>(self, _: u64) -> Result<Payload, E> {
        Ok(Payload::NotAnObject)
    }

    fn visit_f64<E: de::Error>(self, _: f64) -> Result<Payload, E> {
        Ok(Payload::NotAnObject)
    }

    fn visit_str<E: de::Error>(self, _: &str) -> Result<Payload, E> {
        Ok(Payload::NotAnObject)
    }

    fn visit_unit<E: de::Error>(self) -> Result<Payload, E> {
        Ok(Payload::NotAnObject)
    }
}

impl<'de> Deserialize<'de> for Field {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(FieldVisitor)
    }
}

struct FieldVisitor;

impl<'de> Visitor<'de> for FieldVisitor {
    type Value = Field;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a JSON value")
    }

    fn visit_unit<E: de::Error>(self) -> Result<Field, E> {
        Ok(Field::Null)
    }

    fn visit_str<E: de::Error>(self, text: &str) -> Result<Field, E> {
        Ok(Field::Text(text.to_owned()))
    }

    fn visit_i64<E: de::Error>(self, number: i64) -> Result<Field, E> {
        Ok(Field::Number(number as f64))
    }

    fn visit_u64<E: de::Error>(self, number: u64) -> Result<Field, E> {
        Ok(Field::Number(number as f64))
    }

    fn visit_f64<E: de::Error>(self, number: f64) -> Result<Field, E> {
        Ok(Field::Number(number))
    }

    fn visit_bool<E: de::Error>(self, _: bool) -> Result<Field, E> {
        Ok(Field::Other)
    }

    fn visit_seq<A: SeqAccess<'de>>(self, seq: A) -> Result<Field, A::Error> {
        skip_list(seq)?;
        Ok(Field::Other)
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Field, A::Error> {
        let mut id = Field::Null;
        while let Some(key) = map.next_key()? {
            match key {
                Key::Id => id = map.next_value()?,
                _ => {
                    map.next_value::<IgnoredAny>()?;
                }
            }
        }
        Ok(Field::Object { id: Box::new(id) })
    }
}

/// Reads the rest of a list without holding any of it.
fn skip_list<'de, A: SeqAccess<'de>>(mut seq: A) -> Result<(), A::Error> {
    while seq.next_element::<IgnoredAny>()?.is_some() {}
    Ok(())
}

impl<'de> Deserialize<'de> for Key {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_identifier(KeyVisitor)
    }
}

struct KeyVisitor;

impl Visitor<'_> for KeyVisitor {
    type Value = Key;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a member name")
    }

    fn visit_str<E: de::Error>(self, name: &str) -> Result<Key, E> {
        Ok(match name {
            MODEL => Key::Model,
            INPUT => Key::Input,
            VOICE => Key::Voice,
            RESPONSE_FORMAT => Key::ResponseFormat,
            SPEED => Key::Speed,
            LANGUAGE => Key::Language,
            INSTRUCTIONS => Key::Instructions,
            STREAM_FORMAT => Key::StreamFormat,
            VOICE_ID => Key::Id,
            _ => Key::Other,
        })
    }
}
