//! The changes of [`edit`](super) to `[voices]`, its aliases and their
//! display names, a route's default voice and language, and `[language]`.

use toml_edit::{DocumentMut, Item, Table, Value, value};

use super::{EditError, LanguageSwitch, keep_decor, route_table};

/// Adds the alias `name` with a voice for each target key.
pub(super) fn add_alias(
    document: &mut DocumentMut,
    name: &str,
    voices: &[(String, String)],
) -> Result<(), EditError> {
    if voices.is_empty() {
        return Err(EditError::new(format!(
            "alias `{name}` needs a voice for at least one service"
        )));
    }
    let aliases = sub_table(document, &["voices", "aliases"], false)?;
    if aliases.contains_key(name) {
        return Err(EditError::new(format!(
            "there is already an alias `{name}`"
        )));
    }
    let mut table = Table::new();
    for (target, voice) in voices {
        if table.contains_key(target) {
            return Err(EditError::new(format!(
                "alias `{name}` names `{target}` twice"
            )));
        }
        table.insert(target, value(voice.as_str()));
    }
    aliases.insert(name, Item::Table(table));
    Ok(())
}

/// Removes the alias `name` and its display name. Refused while a route
/// uses it as its default voice, which would then be sent to a service as
/// a voice of its own.
pub(super) fn remove_alias(document: &mut DocumentMut, name: &str) -> Result<(), EditError> {
    if let Some(route) = route_with_voice(document, name) {
        return Err(EditError::new(format!(
            "route `{route}` uses alias `{name}` as its default voice; choose another default \
             voice for it first"
        )));
    }
    alias_table(document, name)?;
    if let Some(aliases) = existing(document, &["voices", "aliases"]) {
        aliases.remove(name);
    }
    set_display_name(document, name, None)
}

/// Renames the alias `from` to `to`, with its display name and every
/// route's default voice that names it.
pub(super) fn rename_alias(
    document: &mut DocumentMut,
    from: &str,
    to: &str,
) -> Result<(), EditError> {
    alias_table(document, from)?;
    if from == to {
        return Ok(());
    }
    let aliases = sub_table(document, &["voices", "aliases"], false)?;
    if aliases.contains_key(to) {
        return Err(EditError::new(format!("there is already an alias `{to}`")));
    }
    let Some((_, item)) = aliases.remove_entry(from) else {
        return Err(no_alias(from));
    };
    aliases.insert(to, item);
    let shown = existing(document, &["voices", "display_names"])
        .and_then(|names| names.remove(from))
        .and_then(|item| item.as_str().map(str::to_owned));
    if let Some(shown) = shown {
        set_display_name(document, to, Some(&shown))?;
    }
    for (section, key) in [("chains", "default_voice"), ("agents", "voice")] {
        let Some(entries) = existing(document, &[section]) else {
            continue;
        };
        for (_, entry) in entries.iter_mut() {
            let Some(entry) = entry.as_table_like_mut() else {
                continue;
            };
            let named = entry
                .get(key)
                .and_then(Item::as_str)
                .is_some_and(|voice| voice == from);
            if named {
                keep_decor(entry, key, Value::from(to));
            }
        }
    }
    Ok(())
}

/// Sets or, with `None`, removes the voice of the alias `alias` for the
/// target key `target`. A key that holds a voice for each language keeps
/// them, and gets `voice` as its `default`.
pub(super) fn alias_voice(
    document: &mut DocumentMut,
    alias: &str,
    target: &str,
    voice: Option<&str>,
) -> Result<(), EditError> {
    let table = alias_table(document, alias)?;
    match voice {
        Some(voice) => match table.get_mut(target).and_then(Item::as_table_like_mut) {
            Some(by_language) => keep_decor(by_language, "default", Value::from(voice)),
            None => keep_decor(table, target, Value::from(voice)),
        },
        None => {
            table.remove(target).ok_or_else(|| {
                EditError::new(format!("alias `{alias}` has no voice for `{target}`"))
            })?;
        }
    }
    Ok(())
}

/// Sets or, with `None`, removes the name the page shows for the alias
/// `alias`, in `[voices.display_names]`.
pub(super) fn alias_display_name(
    document: &mut DocumentMut,
    alias: &str,
    display_name: Option<&str>,
) -> Result<(), EditError> {
    alias_table(document, alias)?;
    set_display_name(document, alias, display_name)
}

/// Sets or, with `None`, removes the `key` of a route: its
/// `default_voice` or `default_language`.
pub(super) fn route_value(
    document: &mut DocumentMut,
    route: &str,
    key: &str,
    new: Option<&str>,
) -> Result<(), EditError> {
    let table = route_table(document, route)?;
    match new.map(str::trim).filter(|text| !text.is_empty()) {
        Some(text) => keep_decor(table, key, Value::from(text)),
        None => {
            table.remove(key);
        }
    }
    Ok(())
}

/// Writes `detect` or `enforce` of `[language]`.
pub(super) fn language_switch(
    document: &mut DocumentMut,
    switch: LanguageSwitch,
    on: bool,
) -> Result<(), EditError> {
    let language = sub_table(document, &["language"], true)?;
    keep_decor(language, switch.key(), Value::from(on));
    Ok(())
}

/// Writes `inr_per_usd` in `[usage]`, which is made when it is not there,
/// as `hundredths` divided by 100; `None` removes the key, so the default
/// applies, and leaves `[usage]` as it is.
pub(super) fn usage_rate(
    document: &mut DocumentMut,
    hundredths: Option<u32>,
) -> Result<(), EditError> {
    match hundredths {
        Some(hundredths) => {
            let usage = sub_table(document, &["usage"], true)?;
            keep_decor(
                usage,
                "inr_per_usd",
                Value::from(f64::from(hundredths) / 100.0),
            );
        }
        None => {
            if let Some(usage) = existing(document, &["usage"]) {
                usage.remove("inr_per_usd");
            }
        }
    }
    Ok(())
}

fn set_display_name(
    document: &mut DocumentMut,
    alias: &str,
    display_name: Option<&str>,
) -> Result<(), EditError> {
    match display_name.map(str::trim).filter(|name| !name.is_empty()) {
        Some(name) => {
            let names = sub_table(document, &["voices", "display_names"], true)?;
            keep_decor(names, alias, Value::from(name));
        }
        None => {
            let empty = existing(document, &["voices", "display_names"]).is_some_and(|names| {
                names.remove(alias);
                names.is_empty()
            });
            if empty && let Some(voices) = existing(document, &["voices"]) {
                voices.remove("display_names");
            }
        }
    }
    Ok(())
}

/// The table of the alias `name`.
fn alias_table<'a>(document: &'a mut DocumentMut, name: &str) -> Result<&'a mut Table, EditError> {
    existing(document, &["voices", "aliases"])
        .and_then(|aliases| aliases.get_mut(name))
        .and_then(Item::as_table_mut)
        .ok_or_else(|| no_alias(name))
}

/// The route whose `default_voice` is `voice`, if one is.
fn route_with_voice(document: &DocumentMut, voice: &str) -> Option<String> {
    let chains = document.get("chains")?.as_table_like()?;
    chains.iter().find_map(|(name, chain)| {
        let named = chain.as_table_like()?.get("default_voice")?.as_str()? == voice;
        named.then(|| name.to_owned())
    })
}

/// The table at `path`, when it is there and is a table.
fn existing<'a>(document: &'a mut DocumentMut, path: &[&str]) -> Option<&'a mut Table> {
    let mut table = document.as_table_mut();
    for name in path {
        table = table.get_mut(name)?.as_table_mut()?;
    }
    Some(table)
}

/// The table at `path`, made when a part of it is missing. The parts made
/// here are implicit, the last one too when `shown` is false, so a file
/// without `[voices]` gains only the header it needs, such as
/// `[voices.aliases.NAME]`.
fn sub_table<'a>(
    document: &'a mut DocumentMut,
    path: &[&str],
    shown: bool,
) -> Result<&'a mut Table, EditError> {
    let mut table = document.as_table_mut();
    for (place, name) in path.iter().enumerate() {
        if !table.contains_key(name) {
            let mut inner = Table::new();
            inner.set_implicit(!(shown && place + 1 == path.len()));
            table.insert(name, Item::Table(inner));
        }
        table = table
            .get_mut(name)
            .and_then(Item::as_table_mut)
            .ok_or_else(|| {
                EditError::new(format!(
                    "`{}` is not a table, so it cannot be changed here",
                    path[..=place].join(".")
                ))
            })?;
    }
    Ok(table)
}

fn no_alias(name: &str) -> EditError {
    EditError::new(format!("there is no alias `{name}`"))
}
