//! What OpenAI billed, by day, from its costs API: `GET
//! /organization/costs`, read with an admin key of the organization.
//!
//! OpenAI reports costs by day only, so a day's cost cannot be matched to
//! the requests of that day; the gateway keeps it beside the day's estimate.
//! Of each day, only the results that are speech to text count: their line
//! item or model names a transcription model ([`is_transcription`]), and,
//! when an API key id is given, they were made with that key. The rest of
//! the organization's bill, its chat models for one, is left out.
//!
//! The reference read on 2026-12-21
//! (<https://developers.openai.com/api/reference/resources/organization/subresources/audit_logs/methods/get_costs>)
//! gives the query (`start_time` in seconds, `bucket_width=1d`, `limit` up
//! to 180, `group_by`, and `page` from the answer's `next_page`) and the
//! answer: buckets of `start_time` and `results`, each with `amount.value`
//! and `amount.currency`, and `line_item`, `api_key_id` and `model` when
//! grouped or known. What its line items are called for `gpt-transcribe` is
//! not stated; the live read prints them.

use reqwest::header::AUTHORIZATION;
use serde::Deserialize;
use speakmux_core::speech::{Credential, ErrorKind, ProviderError};
use url::Url;

use crate::upstream;

/// The most days one reading asks for, as OpenAI allows.
pub const MAX_DAYS: u32 = 180;

/// The most pages one reading follows, so that an answer that always names
/// a next page cannot keep it going.
const MAX_PAGES: usize = 20;

/// The length of a day, in seconds.
const DAY: u64 = 86_400;

/// What OpenAI billed for speech to text on one day, in UTC.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DayCost {
    /// The start of the day, in seconds since 1970, at midnight UTC.
    pub start: u64,
    /// What was billed, in US dollars.
    pub usd: f64,
}

/// One page of the answer.
#[derive(Deserialize)]
struct Page {
    data: Vec<Bucket>,
    #[serde(default)]
    has_more: bool,
    #[serde(default)]
    next_page: Option<String>,
}

#[derive(Deserialize)]
struct Bucket {
    start_time: u64,
    #[serde(default)]
    results: Vec<CostResult>,
}

#[derive(Deserialize)]
struct CostResult {
    amount: Option<Amount>,
    #[serde(default)]
    line_item: Option<String>,
    #[serde(default)]
    api_key_id: Option<String>,
    #[serde(default)]
    model: Option<String>,
}

#[derive(Deserialize)]
struct Amount {
    value: f64,
    #[serde(default)]
    currency: Option<String>,
}

/// Whether a result of the costs answer is speech to text: its line item or
/// its model names `transcribe`, `transcription` or `whisper`, in any case.
#[must_use]
pub fn is_transcription(line_item: Option<&str>, model: Option<&str>) -> bool {
    [line_item, model].into_iter().flatten().any(|name| {
        let name = name.to_ascii_lowercase();
        name.contains("transcri") || name.contains("whisper")
    })
}

/// The costs of speech to text of each day from `start`, which is rounded
/// down to midnight UTC, for `days` days (1 to [`MAX_DAYS`]), read from the
/// costs API under `base_url` (`https://api.openai.com/v1`) with
/// `admin_key`. With `api_key_id`, only the costs of that key count.
///
/// Every day OpenAI gives back has an entry, a day with no speech to text
/// at 0. A result in a currency other than US dollars is left out.
///
/// # Errors
///
/// Returns an `Auth` error when OpenAI refuses the key (401 or 403), as it
/// refuses a key that is not an admin key; a `Quota` error for 429; a
/// `Timeout` or `Transport` error when no answer arrives; and an
/// `InvalidResponse` error for an answer that is not a page of costs. A
/// message never holds the key or the answer.
pub async fn daily_costs(
    http: &reqwest::Client,
    base_url: &Url,
    admin_key: &Credential,
    start: u64,
    days: u32,
    api_key_id: Option<&str>,
) -> Result<Vec<DayCost>, ProviderError> {
    let start = start - start % DAY;
    let days = days.clamp(1, MAX_DAYS);
    let mut found: Vec<DayCost> = Vec::new();
    let mut page: Option<String> = None;
    for _ in 0..MAX_PAGES {
        let url = costs_url(base_url, start, days, page.as_deref());
        let answer = get(http, url, admin_key).await?;
        let read: Page = serde_json::from_slice(&answer).map_err(|_| {
            ProviderError::new(
                ErrorKind::InvalidResponse,
                "OpenAI's costs answer is not a page of costs",
            )
        })?;
        for bucket in read.data {
            let usd: f64 = bucket
                .results
                .iter()
                .filter(|result| counts(result, api_key_id))
                .filter_map(|result| result.amount.as_ref().map(|amount| amount.value))
                .filter(|value| value.is_finite())
                .sum();
            let day = bucket.start_time - bucket.start_time % DAY;
            match found.iter_mut().find(|cost| cost.start == day) {
                Some(cost) => cost.usd += usd,
                None => found.push(DayCost { start: day, usd }),
            }
        }
        match read
            .next_page
            .filter(|next| read.has_more && !next.is_empty())
        {
            Some(next) => page = Some(next),
            None => break,
        }
    }
    found.sort_by_key(|cost| cost.start);
    Ok(found)
}

/// Whether `result` counts: speech to text, in US dollars, and of the key
/// `api_key_id` when one is given.
fn counts(result: &CostResult, api_key_id: Option<&str>) -> bool {
    let dollars = result.amount.as_ref().is_some_and(|amount| {
        amount
            .currency
            .as_deref()
            .is_none_or(|currency| currency.eq_ignore_ascii_case("usd"))
    });
    let key = api_key_id.is_none_or(|id| result.api_key_id.as_deref() == Some(id));
    dollars && key && is_transcription(result.line_item.as_deref(), result.model.as_deref())
}

/// The address of one page of the costs of `days` days from `start`.
fn costs_url(base_url: &Url, start: u64, days: u32, page: Option<&str>) -> Url {
    let mut url = base_url.clone();
    let base = base_url.path().trim_end_matches('/');
    url.set_path(&format!("{base}/organization/costs"));
    {
        let mut query = url.query_pairs_mut();
        query
            .append_pair("start_time", &start.to_string())
            .append_pair("bucket_width", "1d")
            .append_pair("limit", &days.to_string())
            .append_pair("group_by", "line_item")
            .append_pair("group_by", "api_key_id");
        if let Some(page) = page {
            query.append_pair("page", page);
        }
    }
    url
}

/// The body of a successful `GET url` with `admin_key`.
async fn get(
    http: &reqwest::Client,
    url: Url,
    admin_key: &Credential,
) -> Result<bytes::Bytes, ProviderError> {
    let key = admin_key.expose();
    let response = http
        .get(url)
        .header(AUTHORIZATION, upstream::header_value("Bearer ", key)?)
        .send()
        .await
        .map_err(|failure| upstream::from_send(&failure))?;
    let status = response.status().as_u16();
    if !response.status().is_success() {
        let kind = match status {
            401 | 403 => ErrorKind::Auth,
            429 => ErrorKind::Quota,
            _ => ErrorKind::Upstream,
        };
        return Err(
            ProviderError::new(kind, format!("OpenAI's costs API answered HTTP {status}"))
                .with_status(status),
        );
    }
    response
        .bytes()
        .await
        .map_err(|failure| upstream::from_send(&failure))
}

#[cfg(test)]
#[path = "costs_tests.rs"]
mod tests;
