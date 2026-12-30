//! One number, or one spread of times, with the labels it is kept by.

/// What a number is and how it is listed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Family {
    /// Its name as OpenTelemetry writes one.
    pub(crate) name: &'static str,
    /// Its unit by the codes OpenTelemetry uses; empty for a plain count.
    pub(crate) unit: &'static str,
    /// What it says, in a sentence.
    pub(crate) help: &'static str,
    pub(crate) kind: Kind,
}

/// How a number moves.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Kind {
    /// It only grows.
    Count,
    /// It is what holds now.
    Now,
    /// Times, counted by these upper bounds in milliseconds.
    Times(&'static [u64]),
}

impl Family {
    pub(crate) const fn count(name: &'static str, unit: &'static str, help: &'static str) -> Self {
        Self {
            name,
            unit,
            help,
            kind: Kind::Count,
        }
    }

    pub(crate) const fn now(name: &'static str, help: &'static str) -> Self {
        Self {
            name,
            unit: "",
            help,
            kind: Kind::Now,
        }
    }

    pub(crate) const fn times(
        name: &'static str,
        bounds: &'static [u64],
        help: &'static str,
    ) -> Self {
        Self {
            name,
            unit: "s",
            help,
            kind: Kind::Times(bounds),
        }
    }

    /// Its name as Prometheus writes one: the unit and, for a count, `_total`
    /// at the end. Prometheus gives a number that comes over OpenTelemetry
    /// this same name, so a dashboard fits both ways.
    pub(crate) fn prometheus_name(&self) -> String {
        let mut name = self.name.replace('.', "_");
        if self.unit == "s" {
            name.push_str("_seconds");
        }
        if self.kind == Kind::Count {
            name.push_str("_total");
        }
        name
    }
}

/// The labels of a series, each a name and a value that is not empty.
#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Labels(pub(crate) Vec<(&'static str, String)>);

impl Labels {
    /// Those of `pairs` that have a value: to Prometheus an empty label is no
    /// label.
    pub(crate) fn of<const N: usize>(pairs: [(&'static str, &str); N]) -> Self {
        Self(
            pairs
                .into_iter()
                .filter(|(_, value)| !value.is_empty())
                .map(|(name, value)| (name, value.to_owned()))
                .collect(),
        )
    }
}

/// A family with its value for one set of labels.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Series {
    pub(crate) family: Family,
    pub(crate) value: Value,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Value {
    Number(f64),
    Times(Times),
}

/// Times by their upper bounds.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Times {
    /// How many fell under each bound and not under the one before it, and
    /// last, how many were over every bound.
    pub(crate) buckets: Vec<u64>,
    /// All of them added up, in milliseconds.
    pub(crate) sum_ms: u64,
}

impl Times {
    /// How many there are.
    pub(crate) fn count(&self) -> u64 {
        self.buckets.iter().sum()
    }
}

impl Series {
    pub(crate) fn new(family: Family) -> Self {
        let value = match family.kind {
            Kind::Count | Kind::Now => Value::Number(0.0),
            Kind::Times(bounds) => Value::Times(Times {
                buckets: vec![0; bounds.len() + 1],
                sum_ms: 0,
            }),
        };
        Self { family, value }
    }

    /// Adds `more` to a count.
    pub(crate) fn add(&mut self, more: f64) {
        if let Value::Number(number) = &mut self.value
            && more.is_finite()
            && more >= 0.0
        {
            *number += more;
        }
    }

    /// Counts a time of `took` milliseconds.
    pub(crate) fn observe(&mut self, took: u64) {
        let (Kind::Times(bounds), Value::Times(times)) = (self.family.kind, &mut self.value) else {
            return;
        };
        let place = bounds.partition_point(|bound| *bound < took);
        if let Some(bucket) = times.buckets.get_mut(place) {
            *bucket += 1;
        }
        times.sum_ms = times.sum_ms.saturating_add(took);
    }
}
