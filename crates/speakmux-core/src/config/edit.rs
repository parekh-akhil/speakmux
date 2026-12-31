//! Changes to the text of a configuration, made with `toml_edit` so that
//! the comments and the layout of a hand-written file stay.
//!
//! [`apply`] makes a list of [`Change`]s to a text. It checks only that
//! each change finds what it changes; whether the result is a configuration
//! that can be served is for [`load`](super::load) and the checks of
//! `serve` to say.

use std::fmt;

use toml_edit::{Array, ArrayOfTables, DocumentMut, Item, Table, Value, value};

use super::secret::ENV_PREFIX;
use super::{Passthrough, SecretRef};

#[path = "edit_proxies.rs"]
mod proxies;

#[path = "edit_voices.rs"]
mod voices;

/// The table of a service that gives one of its keys a proxy of its own.
const KEY_PROXIES: &str = "key_proxies";

/// The `deadline_ms` of a route that [`Change::AddRoute`] adds: the time a
/// clip of a few minutes or a long text needs, with a second provider after
/// the first.
pub const ROUTE_DEADLINE_MS: i64 = 60_000;

/// A change to a configuration.
#[derive(Clone, PartialEq, Eq)]
pub enum Change {
    /// Adds the service `name` of `kind`, with one key, or with none when it
    /// runs on this computer.
    AddService {
        /// The name of the new `[providers.NAME]` table.
        name: String,
        /// Its `kind`.
        kind: String,
        /// Its `base_url`, for a kind that takes one.
        base_url: Option<String>,
        /// Its `display_name`.
        display_name: Option<String>,
        /// Its one key.
        key: Option<SecretRef>,
    },
    /// Removes the service `name`, and the prices `[prices]` sets for its
    /// models: a price of a service the file does not have is refused.
    RemoveService {
        /// The service.
        name: String,
    },
    /// Adds a key at the end of a service's `credentials`.
    AddKey {
        /// The service.
        service: String,
        /// The key.
        key: SecretRef,
    },
    /// Removes a key from a service's `credentials`, and from its
    /// `key_proxies`.
    RemoveKey {
        /// The service.
        service: String,
        /// The key.
        key: SecretRef,
    },
    /// Writes `secret:NAME` wherever the file names the environment variable
    /// `env:NAME`: in the `credentials` of the services, the gateway keys,
    /// the admin key of `[billing.openai]` and the proxies.
    ImportKey {
        /// The name, of the variable and of the key in the secrets file.
        name: String,
    },
    /// Sets or, with `None`, removes the `display_name` of a service.
    ServiceDisplayName {
        /// The service.
        service: String,
        /// The name.
        display_name: Option<String>,
    },
    /// Adds the route `name`, with one step that tries `targets` in order and
    /// [`ROUTE_DEADLINE_MS`] for a request.
    AddRoute {
        /// The name of the new `[chains.NAME]` table.
        name: String,
        /// Its side.
        kind: super::ChainKind,
        /// Its targets, each `provider/model`.
        targets: Vec<String>,
    },
    /// Sets or, with `None`, removes the `display_name` of a route.
    RouteDisplayName {
        /// The route.
        route: String,
        /// The name.
        display_name: Option<String>,
    },
    /// Moves the step at `from` of a route to `to`, both from 0.
    MoveStep {
        /// The route.
        route: String,
        /// Where the step is.
        from: usize,
        /// Where it goes.
        to: usize,
    },
    /// Moves the target at `from` of a step to `to`, both from 0.
    MoveTarget {
        /// The route.
        route: String,
        /// The step, from 0.
        step: usize,
        /// Where the target is.
        from: usize,
        /// Where it goes.
        to: usize,
    },
    /// Adds `target`, a `provider/model`, at the end of a step's targets.
    AddTarget {
        /// The route.
        route: String,
        /// The step, from 0.
        step: usize,
        /// The target.
        target: String,
    },
    /// Puts `to`, a `provider/model`, in the place of the target at `place`
    /// of a step, so it is tried where the old one was.
    ReplaceTarget {
        /// The route.
        route: String,
        /// The step, from 0.
        step: usize,
        /// Where the target is, from 0.
        place: usize,
        /// The new target.
        to: String,
    },
    /// Sets or, with `None`, removes the list of models a service serves
    /// on one side: its `stt_models` or `tts_models`.
    ServiceModels {
        /// The service.
        service: String,
        /// The side.
        side: super::ChainKind,
        /// The models, in order.
        models: Option<Vec<String>>,
    },
    /// Turns one of a route's switches on or off.
    Switch {
        /// The route.
        route: String,
        /// The switch.
        switch: RouteSwitch,
        /// On or off.
        on: bool,
    },
    /// Turns `enabled` of `[server.auth]` on or off: whether apps need a
    /// key.
    RequireKeys {
        /// On or off.
        on: bool,
    },
    /// Adds the voice alias `name`, `[voices.aliases.NAME]`.
    AddAlias {
        /// The alias.
        name: String,
        /// For each target key (`provider` or `provider/model`), its voice.
        voices: Vec<(String, String)>,
    },
    /// Removes a voice alias and its display name. Refused while a route
    /// uses it as its default voice.
    RemoveAlias {
        /// The alias.
        name: String,
    },
    /// Renames a voice alias, with its display name and the routes and
    /// agents whose voice it is.
    RenameAlias {
        /// The alias.
        from: String,
        /// Its new name.
        to: String,
    },
    /// Sets or, with `None`, removes the voice of an alias for one target
    /// key. A key with a voice for each language gets it as its `default`.
    AliasVoice {
        /// The alias.
        alias: String,
        /// The target key: `provider` or `provider/model`.
        target: String,
        /// The voice.
        voice: Option<String>,
    },
    /// Sets or, with `None`, removes the name the page shows for an alias,
    /// in `[voices.display_names]`.
    AliasDisplayName {
        /// The alias.
        alias: String,
        /// The name.
        display_name: Option<String>,
    },
    /// Sets or, with `None`, removes the `default_voice` of a route.
    RouteVoice {
        /// The route.
        route: String,
        /// The voice: an alias or a service's own voice.
        voice: Option<String>,
    },
    /// Sets or, with `None`, removes the `default_language` of a route.
    RouteLanguage {
        /// The route.
        route: String,
        /// The language code.
        language: Option<String>,
    },
    /// Turns `detect` or `enforce` of `[language]` on or off.
    Language {
        /// The switch.
        switch: LanguageSwitch,
        /// On or off.
        on: bool,
    },
    /// Adds the proxy `name`, `[proxies.NAME]`.
    AddProxy {
        /// Its name.
        name: String,
        /// Its address.
        url: String,
        /// The user name it asks for, as the file writes it: the name
        /// itself, or `env:NAME` or `secret:NAME`.
        username: Option<String>,
        /// Where the password that goes with it is.
        password: Option<SecretRef>,
    },
    /// Changes the address of a proxy.
    ProxyAddress {
        /// The proxy.
        name: String,
        /// Its new address.
        url: String,
    },
    /// Sets or, with `None`, removes what a proxy asks for.
    ProxySignIn {
        /// The proxy.
        name: String,
        /// The user name, as [`AddProxy`](Self::AddProxy) takes it.
        username: Option<String>,
        /// Where the password that goes with it is.
        password: Option<SecretRef>,
    },
    /// Removes a proxy. Refused while anything names it.
    RemoveProxy {
        /// The proxy.
        name: String,
    },
    /// Sets or, with `None`, removes the `proxy` of `[network]`.
    NetworkProxy {
        /// The name of a proxy, or [`DIRECT`](super::DIRECT).
        proxy: Option<String>,
    },
    /// Sets or, with `None`, removes the `proxy` of a service.
    ServiceProxy {
        /// The service.
        service: String,
        /// The name of a proxy, or [`DIRECT`](super::DIRECT).
        proxy: Option<String>,
    },
    /// Sets or, with `None`, removes the proxy of one key of a service, in
    /// its `key_proxies`.
    KeyProxy {
        /// The service.
        service: String,
        /// The key.
        key: SecretRef,
        /// The name of a proxy, or [`DIRECT`](super::DIRECT).
        proxy: Option<String>,
    },
    /// Sets the `passthrough` of a service; [`Passthrough::Off`] removes it.
    ServicePassthrough {
        /// The service.
        service: String,
        /// What an app reaches of the provider's own API.
        passthrough: Passthrough,
    },
    /// Turns `enabled` of `[metrics]` on or off.
    Metrics {
        /// On or off.
        on: bool,
    },
    /// Sets or, with `None`, removes the `key` of `[metrics]`.
    MetricsKey {
        /// Where the key is.
        key: Option<SecretRef>,
    },
    /// Turns `enabled` of `[telemetry]` on or off.
    Telemetry {
        /// On or off.
        on: bool,
    },
    /// Sets or, with `None`, removes `inr_per_usd` of `[usage]`, in
    /// hundredths of a rupee: `9237` writes `92.37`.
    UsageRate {
        /// The rupees to a dollar, times 100.
        hundredths: Option<u32>,
    },
}

/// A switch of `[language]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LanguageSwitch {
    /// `detect`: the language of a text to speak is found from its script.
    Detect,
    /// `enforce`: a model that lists its languages is held to them.
    Enforce,
}

impl LanguageSwitch {
    /// Its key in `[language]`.
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Detect => "detect",
            Self::Enforce => "enforce",
        }
    }
}

/// A switch of a route: the `enabled` of one of its sections.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RouteSwitch {
    /// `[chains.NAME.retry]`.
    Retry,
    /// `[chains.NAME.fallback]`.
    Fallback,
    /// `[chains.NAME.health]`.
    Health,
}

impl RouteSwitch {
    /// The name of its section.
    #[must_use]
    pub fn section(self) -> &'static str {
        match self {
            Self::Retry => "retry",
            Self::Fallback => "fallback",
            Self::Health => "health",
        }
    }
}

impl Change {
    /// The kind of the change, for a log line: it holds no name or value.
    #[must_use]
    pub fn kind(&self) -> &'static str {
        match self {
            Self::AddService { .. } => "add_service",
            Self::RemoveService { .. } => "remove_service",
            Self::AddKey { .. } => "add_key",
            Self::RemoveKey { .. } => "remove_key",
            Self::ImportKey { .. } => "import_key",
            Self::ServiceDisplayName { .. } => "service_display_name",
            Self::AddRoute { .. } => "add_route",
            Self::RouteDisplayName { .. } => "route_display_name",
            Self::MoveStep { .. } => "move_step",
            Self::MoveTarget { .. } => "move_target",
            Self::AddTarget { .. } => "add_target",
            Self::ReplaceTarget { .. } => "replace_target",
            Self::ServiceModels { .. } => "service_models",
            Self::Switch { .. } => "switch",
            Self::RequireKeys { .. } => "require_keys",
            Self::AddAlias { .. } => "add_alias",
            Self::RemoveAlias { .. } => "remove_alias",
            Self::RenameAlias { .. } => "rename_alias",
            Self::AliasVoice { .. } => "alias_voice",
            Self::AliasDisplayName { .. } => "alias_display_name",
            Self::RouteVoice { .. } => "route_voice",
            Self::RouteLanguage { .. } => "route_language",
            Self::Language { .. } => "language",
            Self::AddProxy { .. } => "add_proxy",
            Self::ProxyAddress { .. } => "proxy_address",
            Self::ProxySignIn { .. } => "proxy_sign_in",
            Self::RemoveProxy { .. } => "remove_proxy",
            Self::NetworkProxy { .. } => "network_proxy",
            Self::ServiceProxy { .. } => "service_proxy",
            Self::KeyProxy { .. } => "key_proxy",
            Self::ServicePassthrough { .. } => "service_passthrough",
            Self::Metrics { .. } => "metrics",
            Self::MetricsKey { .. } => "metrics_key",
            Self::Telemetry { .. } => "telemetry",
            Self::UsageRate { .. } => "usage_rate",
        }
    }
}

impl fmt::Debug for Change {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.kind())
    }
}

/// Why a change could not be made. The message names what was looked for,
/// never a value of the file.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct EditError(String);

impl EditError {
    pub(super) fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

/// Makes `changes` to `text`, in order, and gives the new text.
///
/// # Errors
///
/// [`EditError`] when the text is not TOML, or a change does not find what
/// it changes: a service or a route that does not exist, a service that
/// already does, a key already listed or not listed, a step or a target out
/// of range, or a table written in a form this cannot change (such as a
/// service written inline).
pub fn apply(text: &str, changes: &[Change]) -> Result<String, EditError> {
    let mut document: DocumentMut = text
        .parse()
        .map_err(|_| EditError::new("the configuration is not TOML"))?;
    for change in changes {
        make(&mut document, change)?;
    }
    Ok(document.to_string())
}

fn make(document: &mut DocumentMut, change: &Change) -> Result<(), EditError> {
    match change {
        Change::AddService {
            name,
            kind,
            base_url,
            display_name,
            key,
        } => add_service(
            document,
            name,
            kind,
            base_url.as_deref(),
            display_name.as_deref(),
            key.as_ref(),
        ),
        Change::RemoveService { name } => {
            let providers = section(document, "providers")?;
            providers.remove(name).ok_or_else(|| no_service(name))?;
            remove_prices(document, name);
            Ok(())
        }
        Change::AddKey { service, key } => {
            let credentials = credentials(document, service)?;
            if listed(credentials, key).is_some() {
                return Err(EditError::new(format!(
                    "service `{service}` already has the key `{key}`"
                )));
            }
            credentials.push(key.to_string());
            Ok(())
        }
        Change::RemoveKey { service, key } => {
            let credentials = credentials(document, service)?;
            let place = listed(credentials, key)
                .ok_or_else(|| EditError::new(format!("service `{service}` has no key `{key}`")))?;
            credentials.remove(place);
            let table = service_table(document, service)?;
            if let Some(proxies) = below_table(table, KEY_PROXIES) {
                proxies.remove(&key.to_string());
                if proxies.is_empty() {
                    table.remove(KEY_PROXIES);
                }
            }
            Ok(())
        }
        Change::ImportKey { name } => import_key(document, name),
        Change::ServiceDisplayName {
            service,
            display_name,
        } => {
            let table = service_table(document, service)?;
            set_name(table, display_name.as_deref());
            Ok(())
        }
        Change::AddRoute {
            name,
            kind,
            targets,
        } => add_route(document, name, *kind, targets),
        Change::RouteDisplayName {
            route,
            display_name,
        } => {
            let table = route_table(document, route)?;
            set_name(table, display_name.as_deref());
            Ok(())
        }
        Change::MoveStep { route, from, to } => move_step(document, route, *from, *to),
        Change::MoveTarget {
            route,
            step,
            from,
            to,
        } => {
            let targets = targets(document, route, *step)?;
            let (from, to) = (*from, *to);
            if from >= targets.len() || to >= targets.len() {
                return Err(EditError::new(format!(
                    "step {} of route `{route}` has no target {}",
                    step + 1,
                    from.max(to) + 1
                )));
            }
            let target = targets.remove(from);
            targets.insert_formatted(to, target);
            targets.fmt();
            Ok(())
        }
        Change::AddTarget {
            route,
            step,
            target,
        } => {
            let targets = targets(document, route, *step)?;
            if targets
                .iter()
                .any(|written| written.as_str() == Some(target))
            {
                return Err(EditError::new(format!(
                    "step {} of route `{route}` already has the target `{target}`",
                    step + 1
                )));
            }
            targets.push(target.as_str());
            Ok(())
        }
        Change::ReplaceTarget {
            route,
            step,
            place,
            to,
        } => {
            let targets = targets(document, route, *step)?;
            let others = targets
                .iter()
                .enumerate()
                .any(|(at, written)| at != *place && written.as_str() == Some(to));
            if others {
                return Err(EditError::new(format!(
                    "step {} of route `{route}` already has the target `{to}`",
                    step + 1
                )));
            }
            let old = targets.get(*place).ok_or_else(|| {
                EditError::new(format!(
                    "step {} of route `{route}` has no target {}",
                    step + 1,
                    place + 1
                ))
            })?;
            let decor = old.decor().clone();
            let mut new = Value::from(to.as_str());
            *new.decor_mut() = decor;
            targets.replace_formatted(*place, new);
            Ok(())
        }
        Change::ServiceModels {
            service,
            side,
            models,
        } => {
            let table = service_table(document, service)?;
            let key = match side {
                super::ChainKind::Stt => "stt_models",
                super::ChainKind::Tts => "tts_models",
            };
            match models {
                Some(models) => {
                    let mut list = Array::new();
                    for model in models {
                        list.push(model.as_str());
                    }
                    keep_decor(table, key, Value::Array(list));
                }
                None => {
                    table.remove(key);
                }
            }
            Ok(())
        }
        Change::Switch { route, switch, on } => {
            let table = route_table(document, route)?;
            let section = switch.section();
            match table.get_mut(section) {
                Some(item) => {
                    let inner = item.as_table_like_mut().ok_or_else(|| {
                        EditError::new(format!(
                            "`{section}` of route `{route}` is not a table, so it cannot be \
                             switched here"
                        ))
                    })?;
                    keep_decor(inner, "enabled", Value::from(*on));
                }
                None => {
                    let mut inner = Table::new();
                    inner.set_dotted(true);
                    inner.insert("enabled", value(*on));
                    table.insert(section, Item::Table(inner));
                }
            }
            Ok(())
        }
        Change::RequireKeys { on } => require_keys(document, *on),
        Change::AddAlias { name, voices } => voices::add_alias(document, name, voices),
        Change::RemoveAlias { name } => voices::remove_alias(document, name),
        Change::RenameAlias { from, to } => voices::rename_alias(document, from, to),
        Change::AliasVoice {
            alias,
            target,
            voice,
        } => voices::alias_voice(document, alias, target, voice.as_deref()),
        Change::AliasDisplayName {
            alias,
            display_name,
        } => voices::alias_display_name(document, alias, display_name.as_deref()),
        Change::RouteVoice { route, voice } => {
            voices::route_value(document, route, "default_voice", voice.as_deref())
        }
        Change::RouteLanguage { route, language } => {
            voices::route_value(document, route, "default_language", language.as_deref())
        }
        Change::Language { switch, on } => voices::language_switch(document, *switch, *on),
        Change::AddProxy {
            name,
            url,
            username,
            password,
        } => proxies::add_proxy(document, name, url, username.as_deref(), password.as_ref()),
        Change::ProxyAddress { name, url } => proxies::proxy_address(document, name, url),
        Change::ProxySignIn {
            name,
            username,
            password,
        } => proxies::proxy_sign_in(document, name, username.as_deref(), password.as_ref()),
        Change::RemoveProxy { name } => proxies::remove_proxy(document, name),
        Change::NetworkProxy { proxy } => proxies::network_proxy(document, proxy.as_deref()),
        Change::ServiceProxy { service, proxy } => {
            proxies::service_proxy(document, service, proxy.as_deref())
        }
        Change::KeyProxy {
            service,
            key,
            proxy,
        } => proxies::key_proxy(document, service, key, proxy.as_deref()),
        Change::ServicePassthrough {
            service,
            passthrough,
        } => proxies::service_passthrough(document, service, *passthrough),
        Change::Metrics { on } => {
            let table = section_or_new(document, "metrics")?;
            keep_decor(table, "enabled", Value::from(*on));
            Ok(())
        }
        Change::Telemetry { on } => {
            let table = section_or_new(document, "telemetry")?;
            keep_decor(table, "enabled", Value::from(*on));
            Ok(())
        }
        Change::MetricsKey { key } => {
            let table = section_or_new(document, "metrics")?;
            match key {
                Some(key) => keep_decor(table, "key", Value::from(key.to_string())),
                None => {
                    table.remove("key");
                }
            }
            Ok(())
        }
        Change::UsageRate { hundredths } => voices::usage_rate(document, *hundredths),
    }
}

/// Writes `secret:NAME` in every place that has `env:NAME`.
fn import_key(document: &mut DocumentMut, name: &str) -> Result<(), EditError> {
    let old = format!("{ENV_PREFIX}{name}");
    let new = SecretRef::secret(name)
        .ok_or_else(|| EditError::new("this is not the name of a variable"))?
        .to_string();
    let mut found = false;
    let mut replace = |value: &mut Value| {
        if value.as_str() == Some(&old) {
            let decor = value.decor().clone();
            *value = Value::from(new.as_str());
            *value.decor_mut() = decor;
            found = true;
        }
    };
    let mut in_list = |item: Option<&mut Item>| {
        let list = item.and_then(Item::as_array_mut);
        list.into_iter()
            .flat_map(Array::iter_mut)
            .for_each(&mut replace);
    };
    if let Some(providers) = below(document.as_item_mut(), "providers") {
        for (_, service) in providers.iter_mut() {
            in_list(service.get_mut("credentials"));
        }
    }
    // The names of `key_proxies` are keys of the entry, already found above.
    if let Some(providers) = below(document.as_item_mut(), "providers") {
        for (_, service) in providers.iter_mut() {
            if let Some(proxies) = below(service, KEY_PROXIES) {
                rename(proxies, &old, &new);
            }
        }
    }
    if let Some(auth) = document
        .get_mut("server")
        .and_then(|server| server.get_mut("auth"))
    {
        in_list(auth.get_mut("keys"));
    }
    let admin_key = document
        .get_mut("billing")
        .and_then(|billing| billing.get_mut("openai")?.get_mut("admin_key"));
    if let Some(admin_key) = admin_key.and_then(Item::as_value_mut) {
        replace(admin_key);
    }
    if let Some(metrics) = below(document.as_item_mut(), "metrics") {
        if let Some(key) = metrics.get_mut("key").and_then(Item::as_value_mut) {
            replace(key);
        }
        let headers = metrics
            .get_mut("otlp")
            .and_then(|otlp| below(otlp, "headers"));
        if let Some(headers) = headers {
            for (_, header) in headers.iter_mut() {
                if let Some(value) = header.as_value_mut() {
                    replace(value);
                }
            }
        }
    }
    if let Some(agents) = below(document.as_item_mut(), "agents") {
        for (_, agent) in agents.iter_mut() {
            let key = below(agent, "llm").and_then(|llm| llm.get_mut("key"));
            if let Some(value) = key.and_then(Item::as_value_mut) {
                replace(value);
            }
        }
    }
    if let Some(proxies) = below(document.as_item_mut(), "proxies") {
        for (_, proxy) in proxies.iter_mut() {
            for field in ["username", "password"] {
                if let Some(value) = proxy.get_mut(field).and_then(Item::as_value_mut) {
                    replace(value);
                }
            }
        }
    }
    if found {
        Ok(())
    } else {
        Err(EditError::new(format!(
            "the configuration does not name the variable `{name}`"
        )))
    }
}

/// The table `name` below `item`, however it is written.
fn below<'a>(item: &'a mut Item, name: &str) -> Option<&'a mut dyn toml_edit::TableLike> {
    item.get_mut(name)?.as_table_like_mut()
}

/// Gives the entry `old` of `table` the name `new`, at the same place.
fn rename(table: &mut dyn toml_edit::TableLike, old: &str, new: &str) {
    if !table.contains_key(old) {
        return;
    }
    let entries: Vec<(String, Item)> = table
        .iter()
        .map(|(name, item)| (name.to_owned(), item.clone()))
        .collect();
    table.clear();
    for (name, item) in entries {
        table.insert(if name == old { new } else { &name }, item);
    }
}

/// The section `name`, which is made when it is not there.
fn section_or_new<'d>(
    document: &'d mut DocumentMut,
    name: &str,
) -> Result<&'d mut dyn toml_edit::TableLike, EditError> {
    if !document.contains_key(name) {
        document.insert(name, Item::Table(Table::new()));
    }
    below(document.as_item_mut(), name).ok_or_else(|| {
        EditError::new(format!(
            "`{name}` is not a table, so it cannot be changed here"
        ))
    })
}

/// Writes `enabled = on` in `[server.auth]`, which is made when it is not
/// there, after the rest of `[server]`.
fn require_keys(document: &mut DocumentMut, on: bool) -> Result<(), EditError> {
    if !document.contains_key("server") {
        let mut server = Table::new();
        server.set_implicit(true);
        document.insert("server", Item::Table(server));
    }
    let server = section(document, "server")?;
    match server.get_mut("auth") {
        Some(item) => {
            let auth = item.as_table_like_mut().ok_or_else(|| {
                EditError::new(
                    "`auth` of `[server]` is not a table, so it cannot be switched here".to_owned(),
                )
            })?;
            keep_decor(auth, "enabled", Value::from(on));
        }
        None => {
            let mut auth = Table::new();
            auth.insert("enabled", value(on));
            server.insert("auth", Item::Table(auth));
        }
    }
    Ok(())
}

fn add_service(
    document: &mut DocumentMut,
    name: &str,
    kind: &str,
    base_url: Option<&str>,
    display_name: Option<&str>,
    key: Option<&SecretRef>,
) -> Result<(), EditError> {
    let last = last_position(document, "providers");
    let root = document.as_table_mut();
    if !root.contains_key("providers") {
        let mut providers = Table::new();
        providers.set_implicit(true);
        root.insert("providers", Item::Table(providers));
    }
    if section(document, "providers")?.contains_key(name) {
        return Err(EditError::new(format!(
            "there is already a service `{name}`"
        )));
    }
    let mut table = Table::new();
    if let Some(display_name) = display_name {
        table.insert("display_name", value(display_name));
    }
    table.insert("kind", value(kind));
    if let Some(base_url) = base_url {
        table.insert("base_url", value(base_url));
    }
    if let Some(key) = key {
        let mut keys = Array::new();
        keys.push(key.to_string());
        table.insert("credentials", value(keys));
    }
    if let Some(last) = last {
        shift_after(document.as_table_mut(), last);
        table.set_position(Some(last + 1));
    }
    section(document, "providers")?.insert(name, Item::Table(table));
    Ok(())
}

fn add_route(
    document: &mut DocumentMut,
    name: &str,
    kind: super::ChainKind,
    targets: &[String],
) -> Result<(), EditError> {
    let last = last_position(document, "chains");
    let root = document.as_table_mut();
    if !root.contains_key("chains") {
        let mut chains = Table::new();
        chains.set_implicit(true);
        root.insert("chains", Item::Table(chains));
    }
    if section(document, "chains")?.contains_key(name) {
        return Err(EditError::new(format!("there is already a route `{name}`")));
    }
    let mut route = Table::new();
    route.insert("kind", value(kind.name()));
    route.insert("deadline_ms", value(ROUTE_DEADLINE_MS));
    let mut step = Table::new();
    step.insert("targets", value(targets.iter().collect::<Array>()));
    if let Some(last) = last {
        // Two places: the route, then its step.
        shift_after(document.as_table_mut(), last);
        shift_after(document.as_table_mut(), last + 1);
        route.set_position(Some(last + 1));
        step.set_position(Some(last + 2));
    }
    let mut steps = ArrayOfTables::new();
    steps.push(step);
    route.insert("steps", Item::ArrayOfTables(steps));
    section(document, "chains")?.insert(name, Item::Table(route));
    Ok(())
}

/// The position of the last table under the top-level table `name`.
fn last_position(document: &DocumentMut, name: &str) -> Option<isize> {
    let mut last = None;
    if let Some(table) = document.get(name).and_then(Item::as_table) {
        positions(table, &mut |position| {
            last = last.max(Some(position));
        });
    }
    last
}

/// Calls `found` with the position of every table under `table`.
fn positions(table: &Table, found: &mut dyn FnMut(isize)) {
    if let Some(position) = table.position() {
        found(position);
    }
    for (_, item) in table {
        match item {
            Item::Table(inner) => positions(inner, found),
            Item::ArrayOfTables(array) => {
                for inner in array {
                    positions(inner, found);
                }
            }
            _ => {}
        }
    }
}

/// Moves one place down every table after position `after`, to make room
/// for a new one.
fn shift_after(table: &mut Table, after: isize) {
    if let Some(position) = table.position()
        && position > after
    {
        table.set_position(Some(position + 1));
    }
    for (_, item) in table.iter_mut() {
        match item {
            Item::Table(inner) => shift_after(inner, after),
            Item::ArrayOfTables(array) => {
                for inner in array.iter_mut() {
                    shift_after(inner, after);
                }
            }
            _ => {}
        }
    }
}

fn move_step(
    document: &mut DocumentMut,
    route: &str,
    from: usize,
    to: usize,
) -> Result<(), EditError> {
    let table = route_table(document, route)?;
    let out_of_range = |count: usize| {
        EditError::new(format!(
            "route `{route}` has {count} steps, so it has no step {}",
            from.max(to) + 1
        ))
    };
    match table.get_mut("steps") {
        Some(Item::ArrayOfTables(steps)) => {
            let count = steps.len();
            if from >= count || to >= count {
                return Err(out_of_range(count));
            }
            let places: Vec<Option<isize>> = steps.iter().map(Table::position).collect();
            let mut tables: Vec<Table> = steps.iter().cloned().collect();
            let moved = tables.remove(from);
            tables.insert(to, moved);
            let mut reordered = ArrayOfTables::new();
            for (mut table, place) in tables.into_iter().zip(places) {
                table.set_position(place);
                reordered.push(table);
            }
            *steps = reordered;
            Ok(())
        }
        Some(Item::Value(Value::Array(steps))) => {
            let count = steps.len();
            if from >= count || to >= count {
                return Err(out_of_range(count));
            }
            let step = steps.remove(from);
            steps.insert_formatted(to, step);
            Ok(())
        }
        _ => Err(EditError::new(format!(
            "route `{route}` has no steps to move"
        ))),
    }
}

/// The `targets` of step `step` of a route.
fn targets<'a>(
    document: &'a mut DocumentMut,
    route: &str,
    step: usize,
) -> Result<&'a mut Array, EditError> {
    let table = route_table(document, route)?;
    let missing = || EditError::new(format!("route `{route}` has no step {}", step + 1));
    let step_table: &mut dyn toml_edit::TableLike = match table.get_mut("steps") {
        Some(Item::ArrayOfTables(steps)) => steps.get_mut(step).ok_or_else(missing)?,
        Some(Item::Value(Value::Array(steps))) => steps
            .get_mut(step)
            .and_then(Value::as_inline_table_mut)
            .ok_or_else(missing)?,
        _ => return Err(missing()),
    };
    step_table
        .get_mut("targets")
        .and_then(Item::as_array_mut)
        .ok_or_else(|| {
            EditError::new(format!(
                "step {} of route `{route}` has no list of targets",
                step + 1
            ))
        })
}

/// The top-level table `name`.
fn section<'a>(document: &'a mut DocumentMut, name: &str) -> Result<&'a mut Table, EditError> {
    document
        .get_mut(name)
        .and_then(Item::as_table_mut)
        .ok_or_else(|| EditError::new(format!("the configuration has no `[{name}]` tables")))
}

/// Removes every price `[prices]` sets for a model of `service`.
fn remove_prices(document: &mut DocumentMut, service: &str) {
    let Some(prices) = document.get_mut("prices").and_then(Item::as_table_like_mut) else {
        return;
    };
    let of_service: Vec<String> = prices
        .iter()
        .map(|(key, _)| key)
        .filter(|key| {
            key.split_once('/')
                .is_some_and(|(entry, _)| entry == service)
        })
        .map(str::to_owned)
        .collect();
    for key in of_service {
        prices.remove(&key);
    }
}

fn service_table<'a>(
    document: &'a mut DocumentMut,
    name: &str,
) -> Result<&'a mut Table, EditError> {
    section(document, "providers")
        .map_err(|_| no_service(name))?
        .get_mut(name)
        .and_then(Item::as_table_mut)
        .ok_or_else(|| no_service(name))
}

pub(super) fn route_table<'a>(
    document: &'a mut DocumentMut,
    name: &str,
) -> Result<&'a mut Table, EditError> {
    section(document, "chains")
        .map_err(|_| no_route(name))?
        .get_mut(name)
        .and_then(Item::as_table_mut)
        .ok_or_else(|| no_route(name))
}

/// The `credentials` of a service, which is made when it has none.
fn credentials<'a>(
    document: &'a mut DocumentMut,
    service: &str,
) -> Result<&'a mut Array, EditError> {
    let table = service_table(document, service)?;
    if !table.contains_key("credentials") {
        table.insert("credentials", value(Array::new()));
    }
    table
        .get_mut("credentials")
        .and_then(Item::as_array_mut)
        .ok_or_else(|| {
            EditError::new(format!(
                "`credentials` of service `{service}` is not a list, so it cannot be changed here"
            ))
        })
}

/// The table `name` of `table`, however it is written.
fn below_table<'a>(table: &'a mut Table, name: &str) -> Option<&'a mut dyn toml_edit::TableLike> {
    table.get_mut(name)?.as_table_like_mut()
}

/// Where `key` is in `credentials`.
fn listed(credentials: &Array, key: &SecretRef) -> Option<usize> {
    let written = key.to_string();
    credentials
        .iter()
        .position(|entry| entry.as_str() == Some(written.as_str()))
}

fn set_name(table: &mut Table, name: Option<&str>) {
    match name.map(str::trim).filter(|name| !name.is_empty()) {
        Some(name) => keep_decor(table, "display_name", Value::from(name)),
        None => {
            table.remove("display_name");
        }
    }
}

/// Sets `key` of `table` to `new`, with the comment and spacing around the
/// value it replaces.
pub(super) fn keep_decor(table: &mut dyn toml_edit::TableLike, key: &str, new: Value) {
    let new = match table.get(key).and_then(Item::as_value) {
        Some(old) => {
            let decor = old.decor();
            let prefix = decor
                .prefix()
                .and_then(|raw| raw.as_str())
                .unwrap_or(" ")
                .to_owned();
            let suffix = decor
                .suffix()
                .and_then(|raw| raw.as_str())
                .unwrap_or("")
                .to_owned();
            new.decorated(prefix, suffix)
        }
        None => new,
    };
    table.insert(key, Item::Value(new));
}

fn no_service(name: &str) -> EditError {
    EditError::new(format!("there is no service `{name}`"))
}

fn no_route(name: &str) -> EditError {
    EditError::new(format!("there is no route `{name}`"))
}
