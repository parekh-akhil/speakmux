//! A prompt read as a list of key terms, for providers that take terms to
//! listen for in place of free text.
//!
//! An OpenAI client sends a prompt such as `Priya Deshmukh, Ahmedabad`: the
//! words it expects to hear. A provider that takes key terms gets the parts
//! of the prompt between its commas and line ends, each trimmed, with the
//! empty parts left out.

#[cfg(test)]
#[path = "key_terms_tests.rs"]
mod tests;

/// The key terms of `prompt`: its parts between commas, line feeds and
/// carriage returns, each without the spaces around it, in their order, with
/// every empty part left out. A prompt of spaces and commas only has none.
pub(crate) fn of(prompt: &str) -> impl Iterator<Item = &str> {
    prompt
        .split([',', '\n', '\r'])
        .map(str::trim)
        .filter(|term| !term.is_empty())
}
