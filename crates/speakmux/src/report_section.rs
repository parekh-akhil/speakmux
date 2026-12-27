//! The pieces a report is printed with: its lines, and one section with its
//! fields and their marks.

/// The mark of a value that the chain's own table sets.
const ON_CHAIN: &str = "set on this chain";

/// The note on a section whose `enabled` is `false`.
const DISABLED: &str = "disabled: its other fields are not used";

/// The lines of a report, each indented by its depth.
#[derive(Default)]
pub(super) struct Lines(Vec<String>);

impl Lines {
    pub(super) fn add(&mut self, depth: usize, text: &str) {
        self.0.push(format!("{}{text}", "  ".repeat(depth)));
    }

    pub(super) fn blank(&mut self) {
        self.0.push(String::new());
    }

    /// The text: every line ended by `\n`.
    pub(super) fn finish(self) -> String {
        self.0.into_iter().map(|line| line + "\n").collect()
    }
}

/// The section `title` of one chain, with no field set by the chain's own
/// table: `values` holds the section the chain runs with and the gateway's,
/// and `fields` lists the fields of either. The defaults are those of the
/// section's type. A section of the gateway's own settings, which no chain
/// sets, gives its one value twice.
pub(super) fn section<C: Default>(
    title: &'static str,
    values: [&C; 2],
    fields: fn(&C) -> Vec<(&'static str, String)>,
) -> Section {
    let [effective, gateway] = values;
    Section {
        title,
        effective: fields(effective),
        default: fields(&C::default()),
        gateway: fields(gateway),
        on_chain: Vec::new(),
        note: None,
    }
}

/// One section of a chain, or of the gateway's own settings. Each list holds
/// the fields of the section in the same order, by the name the file uses. A
/// field without a default is only in the lists that set it.
pub(super) struct Section {
    title: &'static str,
    /// The values the chain runs with.
    effective: Vec<(&'static str, String)>,
    /// The defaults.
    default: Vec<(&'static str, String)>,
    /// The values of the gateway's section.
    gateway: Vec<(&'static str, String)>,
    /// The fields the chain's own table sets.
    on_chain: Vec<&'static str>,
    /// Why the section is not used, when it is not.
    note: Option<&'static str>,
}

impl Section {
    /// This section with `on_chain` as the fields the chain's own table
    /// sets.
    pub(super) fn on(self, on_chain: Vec<&'static str>) -> Self {
        Self { on_chain, ..self }
    }

    /// This section with `note` as the reason it is not used, when it is
    /// not.
    pub(super) fn noted(self, note: Option<&'static str>) -> Self {
        Self { note, ..self }
    }

    /// Prints the title at `depth`, with a note when the section is
    /// disabled or not used, and every field one level deeper with its
    /// effective value and its marks. A switched-off section is noted only
    /// when it has other fields than its switch.
    pub(super) fn print(&self, depth: usize, lines: &mut Lines) {
        let disabled = self.effective.len() > 1
            && self
                .effective
                .iter()
                .any(|(field, value)| *field == "enabled" && value == "false");
        let note = if disabled { Some(DISABLED) } else { self.note };
        match note {
            Some(note) => lines.add(depth, &format!("{}  ({note})", self.title)),
            None => lines.add(depth, self.title),
        }
        for (field, value) in &self.effective {
            let marks = match (of(&self.default, field), of(&self.gateway, field)) {
                (Some(default), Some(gateway)) => {
                    marks(value, default, gateway, self.on_chain.contains(field))
                }
                // A field without a default is listed only when it is set.
                _ => Vec::new(),
            };
            if marks.is_empty() {
                lines.add(depth + 1, &format!("{field} = {value}"));
            } else {
                let marks = marks.join("; ");
                lines.add(depth + 1, &format!("{field} = {value}  ({marks})"));
            }
        }
    }
}

/// The value of `field` in `fields`, when they have it.
fn of<'f>(fields: &'f [(&'static str, String)], field: &str) -> Option<&'f str> {
    let found = fields.iter().find(|(name, _)| *name == field);
    found.map(|(_, value)| value.as_str())
}

/// The marks of a field whose effective value is `value`: the default when
/// the value differs from it; and for a field the chain's own table sets,
/// the gateway's value when it is neither the default nor the value, and
/// that the chain sets it. A value without a mark is the default; one
/// marked with the default alone comes from the gateway's section.
fn marks(value: &str, default: &str, gateway: &str, on_chain: bool) -> Vec<String> {
    let mut marks = Vec::new();
    if value != default {
        marks.push(format!("default {default}"));
    }
    if on_chain {
        if gateway != value && gateway != default {
            marks.push(format!("gateway {gateway}"));
        }
        marks.push(ON_CHAIN.to_owned());
    }
    marks
}
