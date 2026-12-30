//! The changes of [`edit`](super) to `[proxies]` and to what names a proxy:
//! `[network]`, a service and its keys.

use toml_edit::{DocumentMut, InlineTable, Item, Table, TableLike, Value, value};

use super::super::{DIRECT, Passthrough, SecretRef};
use super::{
    EditError, KEY_PROXIES, below, credentials, keep_decor, last_position, listed, section,
    service_table, shift_after,
};

/// The field that names a proxy, wherever one is named.
const PROXY: &str = "proxy";
const PASSTHROUGH: &str = "passthrough";

/// Adds the proxy `name` at `url`, with what it asks for.
pub(super) fn add_proxy(
    document: &mut DocumentMut,
    name: &str,
    url: &str,
    username: Option<&str>,
    password: Option<&SecretRef>,
) -> Result<(), EditError> {
    let last = last_position(document, "proxies");
    if !document.contains_key("proxies") {
        let mut proxies = Table::new();
        proxies.set_implicit(true);
        document.insert("proxies", Item::Table(proxies));
    }
    if section(document, "proxies")?.contains_key(name) {
        return Err(EditError::new(format!("there is already a proxy `{name}`")));
    }
    let mut table = Table::new();
    table.insert("url", value(url));
    sign_in(&mut table, username, password);
    if let Some(last) = last {
        shift_after(document.as_table_mut(), last);
        table.set_position(Some(last + 1));
    }
    section(document, "proxies")?.insert(name, Item::Table(table));
    Ok(())
}

/// Puts `url` in the place of the address of the proxy `name`.
pub(super) fn proxy_address(
    document: &mut DocumentMut,
    name: &str,
    url: &str,
) -> Result<(), EditError> {
    keep_decor(proxy_table(document, name)?, "url", Value::from(url));
    Ok(())
}

/// Sets or, with `None`, removes the user name and the password of the
/// proxy `name`.
pub(super) fn proxy_sign_in(
    document: &mut DocumentMut,
    name: &str,
    username: Option<&str>,
    password: Option<&SecretRef>,
) -> Result<(), EditError> {
    sign_in(proxy_table(document, name)?, username, password);
    Ok(())
}

fn sign_in(table: &mut dyn TableLike, username: Option<&str>, password: Option<&SecretRef>) {
    let password = password.map(ToString::to_string);
    for (key, new) in [("username", username), ("password", password.as_deref())] {
        match new {
            Some(new) => keep_decor(table, key, Value::from(new)),
            None => {
                table.remove(key);
            }
        }
    }
}

/// Removes the proxy `name`. Refused while anything names it: its calls
/// would then leave another way than the owner chose.
pub(super) fn remove_proxy(document: &mut DocumentMut, name: &str) -> Result<(), EditError> {
    proxy_table(document, name)?;
    let users = users(document, name);
    if !users.is_empty() {
        return Err(EditError::new(format!(
            "proxy `{name}` is used by {}; choose another proxy or none there first",
            users.join(", ")
        )));
    }
    if let Some(proxies) = below(document.as_item_mut(), "proxies") {
        proxies.remove(name);
        if proxies.is_empty() {
            document.remove("proxies");
        }
    }
    Ok(())
}

/// Everything that names the proxy `name`, in words.
fn users(document: &mut DocumentMut, name: &str) -> Vec<String> {
    let names = |item: Option<&Item>| item.and_then(Item::as_str) == Some(name);
    let root = document.as_item_mut();
    let mut users = Vec::new();
    if below(root, "network").is_some_and(|network| names(network.get(PROXY))) {
        users.push("everything (`[network]`)".to_owned());
    }
    if let Some(providers) = below(root, "providers") {
        for (service, entry) in providers.iter() {
            let of_keys = entry
                .get(KEY_PROXIES)
                .and_then(Item::as_table_like)
                .is_some_and(|proxies| proxies.iter().any(|(_, proxy)| names(Some(proxy))));
            if of_keys || names(entry.get(PROXY)) {
                users.push(format!("service `{service}`"));
            }
        }
    }
    let billing = root
        .get("billing")
        .and_then(|billing| billing.get("openai"));
    if names(billing.and_then(|openai| openai.get(PROXY))) {
        users.push("`[billing.openai]`".to_owned());
    }
    let otlp = root.get("metrics").and_then(|metrics| metrics.get("otlp"));
    if names(otlp.and_then(|otlp| otlp.get(PROXY))) {
        users.push("`[metrics.otlp]`".to_owned());
    }
    users
}

/// Sets or, with `None`, removes the `proxy` of `[network]`, which is made
/// when it is not there.
pub(super) fn network_proxy(
    document: &mut DocumentMut,
    proxy: Option<&str>,
) -> Result<(), EditError> {
    known(document, proxy)?;
    match proxy {
        Some(proxy) => {
            if !document.contains_key("network") {
                document.insert("network", Item::Table(Table::new()));
            }
            let network = below(document.as_item_mut(), "network")
                .ok_or_else(|| EditError::new("`network` is not a table"))?;
            keep_decor(network, PROXY, Value::from(proxy));
        }
        None => {
            if let Some(network) = below(document.as_item_mut(), "network") {
                network.remove(PROXY);
                if network.is_empty() {
                    document.remove("network");
                }
            }
        }
    }
    Ok(())
}

/// Sets or, with `None`, removes the `proxy` of the service `service`.
pub(super) fn service_proxy(
    document: &mut DocumentMut,
    service: &str,
    proxy: Option<&str>,
) -> Result<(), EditError> {
    known(document, proxy)?;
    let table = service_table(document, service)?;
    match proxy {
        Some(proxy) => keep_decor(table, PROXY, Value::from(proxy)),
        None => {
            table.remove(PROXY);
        }
    }
    Ok(())
}

/// Sets the `passthrough` of the service `service`, which is off when it is
/// not written.
pub(super) fn service_passthrough(
    document: &mut DocumentMut,
    service: &str,
    passthrough: Passthrough,
) -> Result<(), EditError> {
    let table = service_table(document, service)?;
    match passthrough {
        Passthrough::Off => {
            table.remove(PASSTHROUGH);
        }
        Passthrough::Speech | Passthrough::All => {
            keep_decor(table, PASSTHROUGH, Value::from(passthrough.name()));
        }
    }
    Ok(())
}

/// Sets or, with `None`, removes the proxy of one key of the service
/// `service`, in its `key_proxies`.
pub(super) fn key_proxy(
    document: &mut DocumentMut,
    service: &str,
    key: &SecretRef,
    proxy: Option<&str>,
) -> Result<(), EditError> {
    known(document, proxy)?;
    if listed(credentials(document, service)?, key).is_none() {
        return Err(EditError::new(format!(
            "service `{service}` has no key `{key}`"
        )));
    }
    let table = service_table(document, service)?;
    if proxy.is_some() && !table.contains_key(KEY_PROXIES) {
        table.insert(KEY_PROXIES, value(InlineTable::new()));
    }
    let Some(item) = table.get_mut(KEY_PROXIES) else {
        return Ok(());
    };
    let proxies = item.as_table_like_mut().ok_or_else(|| {
        EditError::new(format!(
            "`{KEY_PROXIES}` of service `{service}` is not a table, so it cannot be changed here"
        ))
    })?;
    let key = key.to_string();
    match proxy {
        Some(proxy) => keep_decor(proxies, &key, Value::from(proxy)),
        None => {
            proxies.remove(&key);
        }
    }
    if proxies.is_empty() {
        table.remove(KEY_PROXIES);
    } else if let Some(inline) = item.as_inline_table_mut() {
        inline.fmt();
    }
    Ok(())
}

/// Refuses a proxy that the file does not have.
fn known(document: &mut DocumentMut, proxy: Option<&str>) -> Result<(), EditError> {
    match proxy {
        None | Some(DIRECT) => Ok(()),
        Some(name) => proxy_table(document, name).map(|_| ()),
    }
}

/// The table of the proxy `name`, however it is written.
fn proxy_table<'a>(
    document: &'a mut DocumentMut,
    name: &str,
) -> Result<&'a mut dyn TableLike, EditError> {
    below(document.as_item_mut(), "proxies")
        .and_then(|proxies| proxies.get_mut(name)?.as_table_like_mut())
        .ok_or_else(|| EditError::new(format!("there is no proxy `{name}`")))
}
