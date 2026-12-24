//! The rules for a model's prices: its `price` and each of its
//! `price_changes`.

use super::{Rule, Violation, violation};
use crate::manifest::{Kind, Model, Price, PriceUnit};

/// Checks every price of `model`, found at `key`: each fits the model's kind,
/// has a finite amount of zero or more and an `https://` source, gives rates
/// exactly when it is priced per token, and uses `min_billed_seconds` and
/// `prompt_addon` only per audio hour; `price_changes` need a `price` and
/// start on different days.
pub(super) fn check_prices(key: &str, model: &Model, out: &mut Vec<Violation>) {
    if let Some(price) = &model.price {
        check_price(&format!("{key}.price"), key, model, price, out);
    } else if !model.price_changes.is_empty() {
        out.push(violation(
            Rule::InvalidPrice,
            format!("{key}.price_changes"),
            format!(
                "model {:?} lists price changes but no price before them",
                model.id
            ),
        ));
    }
    let live = [
        ("live_price", &model.live_price),
        ("live_price_any_language", &model.live_price_any_language),
    ];
    for (name, price) in live {
        let Some(price) = price else { continue };
        let at = format!("{key}.{name}");
        if model.kind != Kind::Stt || model.live_price.is_none() {
            out.push(violation(
                Rule::InvalidPrice,
                at.clone(),
                format!(
                    "model {:?} gives {name}, which only a speech-to-text model takes, the one \
                     for any language beside a live_price",
                    model.id
                ),
            ));
        }
        check_price(&at, key, model, price, out);
    }
    for (index, change) in model.price_changes.iter().enumerate() {
        let at = format!("{key}.price_changes[{index}]");
        check_price(&format!("{at}.price"), &at, model, &change.price, out);
        let repeated = model.price_changes[..index]
            .iter()
            .any(|earlier| earlier.from == change.from);
        if repeated {
            out.push(violation(
                Rule::InvalidPrice,
                format!("{at}.from"),
                format!(
                    "model {:?} has two price changes from {}",
                    model.id, change.from
                ),
            ));
        }
    }
}

fn check_price(at: &str, owner: &str, model: &Model, price: &Price, out: &mut Vec<Violation>) {
    if !unit_fits(model.kind, price.unit) {
        out.push(violation(
            Rule::PriceUnitMismatch,
            owner.to_owned(),
            format!(
                "model {:?} is priced in a unit that does not fit its kind",
                model.id
            ),
        ));
    }
    if !non_negative(price.amount) {
        out.push(invalid(
            format!("{at}.amount"),
            format!(
                "model {:?} has price {}, which is not a finite amount of zero or more",
                model.id, price.amount
            ),
        ));
    }
    let after_scheme = price.source.strip_prefix("https://").unwrap_or_default();
    if after_scheme.is_empty() || after_scheme.chars().any(char::is_whitespace) {
        out.push(invalid(
            format!("{at}.source"),
            format!(
                "model {:?} has a price whose source {:?} is not the https:// address of the \
                 page it was read from",
                model.id, price.source
            ),
        ));
    }
    check_tokens(at, model, price, out);
    check_hourly_extras(at, model, price, out);
}

fn check_tokens(at: &str, model: &Model, price: &Price, out: &mut Vec<Violation>) {
    let per_token = price.unit == PriceUnit::UsdPerMillionTokens;
    match (&price.tokens, per_token) {
        (None, true) => out.push(invalid(
            format!("{at}.tokens"),
            format!(
                "model {:?} is priced per million tokens but gives no rates in `tokens`",
                model.id
            ),
        )),
        (Some(_), false) => out.push(invalid(
            format!("{at}.tokens"),
            format!(
                "model {:?} gives rates in `tokens`, which only a price per million tokens takes",
                model.id
            ),
        )),
        (Some(rates), true) => {
            let listed = rates.listed();
            if listed.is_empty() {
                out.push(invalid(
                    format!("{at}.tokens"),
                    format!("model {:?} has a `tokens` table with no rate", model.id),
                ));
            }
            for (name, rate) in listed {
                if !non_negative(rate) {
                    out.push(invalid(
                        format!("{at}.tokens.{name}"),
                        format!(
                            "model {:?} has a rate {rate} for {name}, which is not a finite \
                             amount of zero or more",
                            model.id
                        ),
                    ));
                }
            }
            if price.amount != 0.0 {
                out.push(invalid(
                    format!("{at}.amount"),
                    format!(
                        "model {:?} is priced per million tokens, so its rates go in `tokens` \
                         and `amount` is left out",
                        model.id
                    ),
                ));
            }
        }
        (None, false) => {}
    }
}

fn check_hourly_extras(at: &str, model: &Model, price: &Price, out: &mut Vec<Violation>) {
    let hourly = matches!(
        price.unit,
        PriceUnit::UsdPerAudioHour | PriceUnit::InrPerAudioHour
    );
    if let Some(seconds) = price.min_billed_seconds
        && (!hourly || seconds == 0)
    {
        out.push(invalid(
            format!("{at}.min_billed_seconds"),
            format!(
                "model {:?} has a `min_billed_seconds`, which must be above 0 and goes only \
                 with a price per audio hour",
                model.id
            ),
        ));
    }
    if let Some(addon) = price.prompt_addon
        && (!hourly || !non_negative(addon))
    {
        out.push(invalid(
            format!("{at}.prompt_addon"),
            format!(
                "model {:?} has a `prompt_addon`, which must be a finite amount of zero or more \
                 and goes only with a price per audio hour",
                model.id
            ),
        ));
    }
}

fn unit_fits(kind: Kind, unit: PriceUnit) -> bool {
    match unit {
        PriceUnit::UsdPerMillionTokens => true,
        PriceUnit::UsdPerAudioHour | PriceUnit::InrPerAudioHour => kind == Kind::Stt,
        PriceUnit::UsdPerMillionChars | PriceUnit::InrPerMillionChars => kind == Kind::Tts,
    }
}

fn non_negative(amount: f64) -> bool {
    amount.is_finite() && amount >= 0.0
}

fn invalid(key: String, message: String) -> Violation {
    violation(Rule::InvalidPrice, key, message)
}
