//! `[prices]`: prices the owner sets for models, in place of the prices
//! speakmux ships, and `[billing]`: whether the gateway reads what providers
//! billed.

use std::collections::{BTreeMap, BTreeSet};

use toml::Spanned;

use super::ConfigErrorKind;
use super::SecretRef;
use super::error::Findings;
use super::names::is_model;
use super::proxies::{ProxyChoice, choice};
use super::raw::{RawBilling, RawOpenAiBilling, RawPrice, RawTokenRates};
use crate::manifest::{Date, Price, PriceUnit, TokenRates};

/// The largest amount or rate of a price of `[prices]`, in its currency.
pub const MAX_PRICE: f64 = 1_000_000.0;

/// The longest `min_billed_seconds` of a price of `[prices]`: an hour.
pub const MAX_MIN_BILLED_SECONDS: u32 = 3_600;

/// The units a price of `[prices]` may name, as the file writes them.
pub const UNITS: [&str; 5] = [
    "usd_per_audio_hour",
    "usd_per_million_chars",
    "inr_per_audio_hour",
    "inr_per_million_chars",
    "usd_per_million_tokens",
];

/// `[prices]`: one price for each `"<entry>/<model>"` that has one. The
/// gateway estimates a request a model of an entry answered from this price
/// when there is one, on both sides, and from the price speakmux ships
/// otherwise. A price here has no `source`: its `source` is empty.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PricesConfig {
    prices: BTreeMap<(String, String), Price>,
}

impl PricesConfig {
    /// The price set for `model` of the provider entry named `entry`.
    #[must_use]
    pub fn get(&self, entry: &str, model: &str) -> Option<&Price> {
        self.prices.get(&(entry.to_owned(), model.to_owned()))
    }

    /// Every price, by entry and then model.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &str, &Price)> {
        self.prices
            .iter()
            .map(|((entry, model), price)| (entry.as_str(), model.as_str(), price))
    }

    /// Whether no price is set.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.prices.is_empty()
    }
}

/// `[billing]`: what the gateway reads of what providers billed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BillingConfig {
    /// Whether the cost Deepgram billed for each request is read from
    /// Deepgram, with the key that made the request. Default `true`. It
    /// needs the usage log (`[usage]`).
    pub deepgram: bool,
    /// `[billing.openai]`: what OpenAI billed each day, read with an admin
    /// key. `None`, the default, reads nothing.
    pub openai: Option<OpenAiBilling>,
}

/// `[billing.openai]`: OpenAI's costs by day, read from its costs API with
/// an admin key of the organization. A day's cost cannot be matched to the
/// requests of that day, so it is kept beside the day's estimate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenAiBilling {
    /// Where the admin key is: `env:NAME` or `secret:NAME`. It is never a
    /// key that makes requests.
    pub admin_key: SecretRef,
    /// The id of the API key whose costs count, `key_...`, as OpenAI's
    /// dashboard shows it. `None` counts every key of the organization.
    pub api_key_id: Option<String>,
    /// The proxy the costs API is read through, or `None` to go by
    /// `[network]`.
    pub proxy: Option<ProxyChoice>,
}

impl Default for BillingConfig {
    fn default() -> Self {
        Self {
            deepgram: true,
            openai: None,
        }
    }
}

impl BillingConfig {
    /// Every field of `[billing]` in the order of the declaration: its name
    /// as the file writes it, and its value as the file would write it. The
    /// fields of `[billing.openai]` are listed only when the table is set;
    /// the admin key is shown as its reference, never its value.
    #[must_use]
    pub fn fields(&self) -> Vec<(&'static str, String)> {
        let Self { deepgram, openai } = self;
        let mut fields = vec![("deepgram", deepgram.to_string())];
        if let Some(OpenAiBilling {
            admin_key,
            api_key_id,
            proxy,
        }) = openai
        {
            fields.push(("openai.admin_key", admin_key.to_string()));
            if let Some(id) = api_key_id {
                fields.push(("openai.api_key_id", id.clone()));
            }
            if let Some(proxy) = proxy {
                fields.push(("openai.proxy", format!("{:?}", proxy.name())));
            }
        }
        fields
    }
}

/// Whether `id` may be the id of an OpenAI API key: `key_` and then 1 to 64
/// ASCII letters and digits.
#[must_use]
pub fn is_openai_key_id(id: &str) -> bool {
    id.strip_prefix("key_").is_some_and(|rest| {
        !rest.is_empty()
            && rest.len() <= 64
            && rest.bytes().all(|byte| byte.is_ascii_alphanumeric())
    })
}

/// What `[billing]` sets, with `proxies` the names of the proxies the file
/// has. A `[billing.openai]` that is refused is left out,
/// and a finding says why.
pub(super) fn billing(
    raw: &RawBilling,
    proxies: &BTreeSet<&str>,
    out: &mut Findings,
) -> BillingConfig {
    BillingConfig {
        deepgram: raw.deepgram.unwrap_or(BillingConfig::default().deepgram),
        openai: raw
            .openai
            .as_ref()
            .and_then(|openai| openai_billing(openai, proxies, out)),
    }
}

/// `[billing.openai]`, or `None` with findings when it is refused.
fn openai_billing(
    raw: &Spanned<RawOpenAiBilling>,
    proxies: &BTreeSet<&str>,
    out: &mut Findings,
) -> Option<OpenAiBilling> {
    let at = raw.span().start;
    let raw = raw.get_ref();
    let admin_key = match &raw.admin_key {
        None => {
            out.push(
                at,
                ConfigErrorKind::MissingKey,
                "`[billing.openai]` needs an `admin_key`, written `env:NAME` or `secret:NAME`"
                    .to_owned(),
            );
            None
        }
        Some(written) => {
            let reference = SecretRef::parse(written.get_ref());
            if reference.is_none() {
                out.push(
                    written.span().start,
                    ConfigErrorKind::InvalidSecretRef,
                    "`admin_key` of `[billing.openai]` must be written `env:NAME`, where NAME is \
                     an environment variable, or `secret:NAME`, where NAME is a key of the \
                     secrets file; what is written here is not shown because it may be a secret"
                        .to_owned(),
                );
            }
            reference
        }
    };
    let api_key_id = match &raw.api_key_id {
        None => Some(None),
        Some(id) if is_openai_key_id(id.get_ref()) => Some(Some(id.get_ref().clone())),
        Some(id) => {
            out.push(
                id.span().start,
                ConfigErrorKind::OutOfRange,
                "`api_key_id` of `[billing.openai]` must be the id of an API key as OpenAI's \
                 dashboard shows it, `key_` and then letters and digits; what is written here \
                 is not shown because it may be a secret"
                    .to_owned(),
            );
            None
        }
    };
    let proxy = choice(raw.proxy.as_ref(), proxies, out);
    Some(OpenAiBilling {
        admin_key: admin_key?,
        api_key_id: api_key_id?,
        proxy,
    })
}

/// What `[prices]` sets, with `entries` the names of the provider entries
/// of the file. A price that is refused is left out, and a finding says
/// why.
pub(super) fn prices(
    raw: &BTreeMap<Spanned<String>, Spanned<RawPrice>>,
    entries: &BTreeSet<&str>,
    out: &mut Findings,
) -> PricesConfig {
    let prices = raw
        .iter()
        .filter_map(|(key, price)| {
            let (entry, model) = target(key, entries, out)?;
            let price = self::price(price, out)?;
            Some(((entry, model), price))
        })
        .collect();
    PricesConfig { prices }
}

/// The entry and the model of a key of `[prices]`, `"<entry>/<model>"`,
/// split at the first `/`.
fn target(
    key: &Spanned<String>,
    entries: &BTreeSet<&str>,
    out: &mut Findings,
) -> Option<(String, String)> {
    let at = key.span().start;
    let Some((entry, model)) = key
        .get_ref()
        .split_once('/')
        .filter(|(entry, model)| !entry.is_empty() && is_model(model))
    else {
        out.push(
            at,
            ConfigErrorKind::InvalidTarget,
            "a key of `[prices]` must be written `<provider>/<model>`, with a model that \
             follows the rule for models"
                .to_owned(),
        );
        return None;
    };
    if !entries.contains(entry) {
        let message = if super::is_shown_name(entry) {
            format!("`[prices]` names the provider `{entry}`, which the file does not configure")
        } else {
            "`[prices]` names a provider the file does not configure; its name is not shown \
             because it may be a secret"
                .to_owned()
        };
        out.push(at, ConfigErrorKind::UnknownProvider, message);
        return None;
    }
    Some((entry.to_owned(), model.to_owned()))
}

/// One price of `[prices]`, or `None` with findings when it is refused.
fn price(raw: &Spanned<RawPrice>, out: &mut Findings) -> Option<Price> {
    let at = raw.span().start;
    let raw = raw.get_ref();
    let before = out.len();
    let unit = match &raw.unit {
        None => {
            out.push(
                at,
                ConfigErrorKind::MissingKey,
                "a price of `[prices]` needs a `unit`".to_owned(),
            );
            None
        }
        Some(unit) => {
            let found = unit_named(unit.get_ref());
            if found.is_none() {
                out.push(
                    unit.span().start,
                    ConfigErrorKind::UnknownUnit,
                    format!(
                        "`unit` of a price of `[prices]` must be one of {}",
                        UNITS.map(|unit| format!("`{unit}`")).join(", ")
                    ),
                );
            }
            found
        }
    };
    let as_of = match &raw.as_of {
        None => {
            out.push(
                at,
                ConfigErrorKind::MissingKey,
                "a price of `[prices]` needs an `as_of`, the day you read it, written \
                 `\"YYYY-MM-DD\"`"
                    .to_owned(),
            );
            None
        }
        Some(as_of) => {
            let date = as_of.get_ref().parse::<Date>().ok();
            if date.is_none() {
                out.push(
                    as_of.span().start,
                    ConfigErrorKind::InvalidDate,
                    "`as_of` of a price of `[prices]` must be a date written `\"YYYY-MM-DD\"`"
                        .to_owned(),
                );
            }
            date
        }
    };
    let amount = raw
        .amount
        .as_ref()
        .and_then(|amount| rate(amount, "amount", out));
    let tokens = raw
        .tokens
        .as_ref()
        .and_then(|tokens| token_rates(tokens, out));
    let min_billed_seconds = raw.min_billed_seconds.as_ref().and_then(|seconds| {
        let value = seconds
            .get_ref()
            .0
            .and_then(|value| u32::try_from(value).ok())
            .filter(|value| (1..=MAX_MIN_BILLED_SECONDS).contains(value));
        if value.is_none() {
            out.push(
                seconds.span().start,
                ConfigErrorKind::OutOfRange,
                format!(
                    "`min_billed_seconds` of a price of `[prices]` must be a whole number from \
                     1 to {MAX_MIN_BILLED_SECONDS}"
                ),
            );
        }
        value
    });
    let prompt_addon = raw
        .prompt_addon
        .as_ref()
        .and_then(|addon| rate(addon, "prompt_addon", out));
    let unit = unit?;
    let as_of = as_of?;
    if out.len() > before {
        return None;
    }
    let refuse = |out: &mut Findings, message: &str| {
        out.push(at, ConfigErrorKind::InvalidPrice, message.to_owned());
    };
    let per_hour = matches!(
        unit,
        PriceUnit::UsdPerAudioHour | PriceUnit::InrPerAudioHour
    );
    if unit == PriceUnit::UsdPerMillionTokens {
        if raw.amount.is_some() {
            refuse(
                out,
                "a price of `[prices]` per million tokens gives its rates in `tokens`, not an \
                 `amount`",
            );
        }
        if tokens.is_none_or(|tokens| tokens.listed().is_empty()) {
            refuse(
                out,
                "a price of `[prices]` per million tokens needs at least one rate in `tokens`",
            );
        }
    } else {
        if raw.tokens.is_some() {
            refuse(
                out,
                "`tokens` of a price of `[prices]` is only for `usd_per_million_tokens`",
            );
        }
        if raw.amount.is_none() {
            refuse(out, "a price of `[prices]` needs an `amount`");
        }
    }
    if !per_hour && (raw.min_billed_seconds.is_some() || raw.prompt_addon.is_some()) {
        refuse(
            out,
            "`min_billed_seconds` and `prompt_addon` of a price of `[prices]` are only for a \
             price per audio hour",
        );
    }
    if out.len() > before {
        return None;
    }
    Some(Price {
        amount: amount.unwrap_or(0.0),
        unit,
        tokens,
        min_billed_seconds,
        prompt_addon,
        as_of,
        source: String::new(),
    })
}

/// The unit the file names `name`.
fn unit_named(name: &str) -> Option<PriceUnit> {
    Some(match name {
        "usd_per_audio_hour" => PriceUnit::UsdPerAudioHour,
        "usd_per_million_chars" => PriceUnit::UsdPerMillionChars,
        "inr_per_audio_hour" => PriceUnit::InrPerAudioHour,
        "inr_per_million_chars" => PriceUnit::InrPerMillionChars,
        "usd_per_million_tokens" => PriceUnit::UsdPerMillionTokens,
        _ => return None,
    })
}

/// An amount or a rate: a number from 0 to [`MAX_PRICE`].
fn rate(raw: &Spanned<f64>, field: &str, out: &mut Findings) -> Option<f64> {
    let value = *raw.get_ref();
    let fits = value.is_finite() && (0.0..=MAX_PRICE).contains(&value);
    if !fits {
        out.push(
            raw.span().start,
            ConfigErrorKind::OutOfRange,
            format!("`{field}` of a price of `[prices]` must be a number from 0 to {MAX_PRICE}"),
        );
    }
    fits.then_some(value)
}

/// The `tokens` of a price.
fn token_rates(raw: &Spanned<RawTokenRates>, out: &mut Findings) -> Option<TokenRates> {
    let raw = raw.get_ref();
    let mut fits = true;
    let mut read = |field: &Option<Spanned<f64>>, name: &str| {
        field.as_ref().and_then(|value| {
            let found = rate(value, &format!("tokens.{name}"), out);
            fits &= found.is_some();
            found
        })
    };
    let rates = TokenRates {
        audio_in: read(&raw.audio_in, "audio_in"),
        text_in: read(&raw.text_in, "text_in"),
        audio_out: read(&raw.audio_out, "audio_out"),
        text_out: read(&raw.text_out, "text_out"),
    };
    fits.then_some(rates)
}
