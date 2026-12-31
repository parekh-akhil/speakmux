//! Sarvam's Bulbul voices, fixed in code.
//!
//! No request lists the voices, so `serve` calls no provider at start. The
//! names are those of the speaker type in Sarvam's Python library, `sarvamai`
//! 0.1.52, read on 2026-12-31; its voices page
//! (<https://docs.sarvam.ai/api/api-guides-tutorials/text-to-speech/voices>)
//! describes them. The two models share none, and Sarvam answers a voice of
//! the other model with 400.

use speakmux_core::speech::{ErrorKind, ProviderError, Refusal, Voice};

/// The newer speech model. The name of a voice is `<name>_<language>_<style>`.
pub(super) const BULBUL_4: &str = "bulbul:v4-flash";

/// The older speech model: every voice speaks every language.
pub(super) const BULBUL_3: &str = "bulbul:v3";

/// The eleven languages of both speech models, as speakmux names them.
pub(super) const LANGUAGES: [&str; 11] = [
    "bn-IN", "en-IN", "gu-IN", "hi-IN", "kn-IN", "ml-IN", "mr-IN", "or-IN", "pa-IN", "ta-IN",
    "te-IN",
];

/// The voices of [`BULBUL_3`], Sarvam's default first.
const BULBUL_3_VOICES: [&str; 37] = [
    "shubh", "aditya", "ritu", "priya", "neha", "rahul", "pooja", "rohan", "simran", "kavya",
    "amit", "dev", "ishita", "shreya", "ratan", "varun", "manan", "sumit", "roopa", "kabir",
    "aayan", "ashutosh", "advait", "anand", "tanya", "tarun", "sunny", "mani", "gokul", "vijay",
    "shruti", "suhani", "mohit", "kavitha", "rehan", "soham", "rupali",
];

/// The voices of [`BULBUL_4`], Sarvam's default first. In a name, `enhi` is a
/// voice for English and Hindi mixed.
const BULBUL_4_VOICES: [&str; 222] = [
    "shubh_enhi_ads",
    "arnab_bn_conversation",
    "roopa_bn_conversational",
    "bimal_bn_suspense",
    "aditi_en_stories",
    "aparna_en_companion",
    "aparna_en_edtech",
    "ashwin_en_sports",
    "ashwin_en_sports_energetic",
    "chandrika_en_stories",
    "dev_en_recovery",
    "dev_en_conversational",
    "deven_en_conversation",
    "ishita_en_customer",
    "ishita_en_medical",
    "ishita_en_numbers",
    "ishita_en_social",
    "ishita_en_stories",
    "kalpit_en_edtech",
    "nachiket_en_ads",
    "neha_en_customer",
    "neha_en_latenight",
    "nupur_en_kids",
    "ojas_en_social",
    "ritu_en_edtech",
    "ritu_en_latenight",
    "ritu_en_medical",
    "ritu_en_reels",
    "rohan_en_recovery",
    "roopa_en_conversational",
    "rustom_en_suspense",
    "sanchita_en_companion",
    "sanchita_en_insurance",
    "sanchita_en_recovery",
    "sanchita_en_market",
    "sanchita_en_social",
    "shabana_en_edtech",
    "shalini_en_companion",
    "shalini_en_customer",
    "shubh_en_narration",
    "shubh_en_numbers",
    "shubh_en_ads",
    "shubh_en_recovery",
    "shubh_en_audiobook",
    "shubh_en_narration_gentle",
    "shubh_en_sports",
    "simran_en_narration",
    "simran_en_automobile",
    "simran_en_conversation",
    "simran_en_customer",
    "simran_en_edtech",
    "simran_en_edtech_bot",
    "simran_en_sales",
    "simran_en_recovery",
    "simran_en_ads",
    "simran_en_therapist",
    "sunny_en_social",
    "varun_en_ads",
    "varun_en_suspense",
    "zarina_en_conversation",
    "amelia_en_conversational",
    "sophia_en_conversational",
    "girish_en_documentary",
    "girish_en_devotional",
    "payal_en_edtech",
    "sarang_en_narration",
    "ishita_enhi_companion",
    "ishita_enhi_customer",
    "ishita_enhi_customer_expressive",
    "sanchita_enhi_companion",
    "shalini_enhi_companion",
    "shalini_enhi_customer",
    "shubh_enhi_companion",
    "shubh_enhi_banking",
    "simran_enhi_companion",
    "simran_enhi_customer",
    "simran_enhi_banking_expressive",
    "sunny_enhi_customer",
    "bhavik_gu_conversation",
    "pooja_gu_conversational",
    "pooja_gu_customer",
    "aayan_hi_conversational",
    "amit_hi_conversational",
    "ashutosh_hi_conversational",
    "kabir_hi_conversational",
    "kavya_hi_conversational",
    "manan_hi_conversational",
    "rahul_hi_conversational",
    "sumit_hi_conversational",
    "aditya_hi_conversational",
    "aditya_hi_sales",
    "anand_hi_documentary",
    "anand_hi_news",
    "aparna_hi_customer",
    "aparna_hi_kyc",
    "ashok_hi_character",
    "ashok_hi_news",
    "chhavi_hi_kids",
    "ishita_hi_ads",
    "ishita_hi_edtech",
    "ishita_hi_banking",
    "ishita_hi_ads_informal",
    "ishita_hi_devotional",
    "ishita_hi_numbers",
    "ishita_hi_social",
    "kunal_hi_kids",
    "mahesh_hi_documentary",
    "mani_hi_devotional",
    "mani_hi_conversational",
    "mohit_hi_conversational",
    "nachiket_hi_devotional",
    "priya_hi_recovery",
    "ratan_hi_latenight",
    "ratan_hi_customer_expressive",
    "ratan_hi_documentary",
    "ratan_hi_devotional",
    "ratan_hi_recovery",
    "ratan_hi_social",
    "ratan_hi_sports",
    "ratan_hi_latenight_warm",
    "rehan_hi_social",
    "ritu_hi_customer_utility",
    "ritu_hi_kids",
    "ritu_hi_conversation",
    "ritu_hi_customer",
    "ritu_hi_edtech",
    "ritu_hi_ads_formal",
    "ritu_hi_banking",
    "ritu_hi_ads_informal",
    "ritu_hi_insurance",
    "ritu_hi_edtech_bot",
    "ritu_hi_medical",
    "ritu_hi_sales",
    "ritu_hi_reels",
    "ritu_hi_social",
    "ritu_hi_customer_warm",
    "ritu_hi_social_lively",
    "roopa_hi_companion",
    "roopa_hi_narration",
    "roopa_hi_recovery",
    "roopa_hi_market",
    "roopa_hi_conversational",
    "sanchita_hi_assistant",
    "sanchita_hi_edtech",
    "sanchita_hi_banking",
    "sanchita_hi_feedback",
    "sanchita_hi_ads_formal",
    "sanchita_hi_ads_informal",
    "sanchita_hi_interview",
    "sanchita_hi_romantic",
    "sanchita_hi_market",
    "sanchita_hi_social",
    "sanchita_hi_kyc",
    "sarika_hi_conversation",
    "shalini_hi_companion",
    "shalini_hi_social",
    "shreya_hi_conversational",
    "shreya_hi_news",
    "shruti_hi_edtech",
    "shubh_hi_customer",
    "shubh_hi_ecomm",
    "shubh_hi_stories_mixed",
    "shubh_hi_devotional",
    "shubh_hi_ads",
    "shubh_hi_recovery",
    "shubh_hi_stories_dramatic",
    "simran_hi_assistant",
    "simran_hi_narration",
    "simran_hi_automobile",
    "simran_hi_conversation",
    "simran_hi_news_breaking",
    "simran_hi_social_energetic",
    "simran_hi_social_excited",
    "simran_hi_latenight",
    "simran_hi_news",
    "simran_hi_recovery",
    "simran_hi_sales",
    "suchitra_hi_ecomm",
    "suhani_hi_social",
    "sunny_hi_ads",
    "sunny_hi_reels",
    "tarun_hi_conversational",
    "tarun_hi_sales",
    "chaitra_hi_customer",
    "shilpa_hi_narration",
    "tanya_hi_narration",
    "aarti_hi_customer",
    "advait_hi_character",
    "aryaman_hi_ads",
    "chirag_hi_social",
    "girish_hi_devotional",
    "mukul_hi_ads",
    "mukul_hi_suspense",
    "suman_hi_companion",
    "vaibhav_hi_social",
    "vandana_hi_ecomm",
    "vipul_hi_social",
    "chaitra_kn_conversation",
    "chaitra_kn_narration",
    "chetan_kn_conversation",
    "suchitra_kn_narration",
    "ishita_mr_conversational",
    "mrunal_mr_narration",
    "neha_mr_narration",
    "nilesh_mr_conversation",
    "ritu_mr_insurance",
    "ritu_mr_narration",
    "rupali_mr_stories",
    "soham_mr_narration",
    "mukul_mr_stories",
    "anand_pa_conversation",
    "anand_pa_customer",
    "harpreet_pa_narration",
    "jaspal_pa_banking",
    "gokul_ta_narration",
    "aravind_ta_ads",
    "aravind_ta_suspense",
    "vijay_ta_narration",
    "kavitha_te_conversation",
    "kavitha_te_narration",
    "pooja_te_conversation",
    "tarun_te_narration",
];

/// The languages in the name of a voice of [`BULBUL_4`]: `en-IN` and `hi-IN`
/// for `shubh_enhi_ads`, `gu-IN` for `pooja_gu_customer`.
fn named_languages(voice: &str) -> Vec<String> {
    let tag = voice.split('_').nth(1).unwrap_or_default();
    LANGUAGES
        .iter()
        .filter(|code| {
            code.split('-')
                .next()
                .is_some_and(|code| tag.contains(code))
        })
        .map(|code| (*code).to_owned())
        .collect()
}

/// The voices of `model`: those of [`BULBUL_4`], each with the languages in
/// its name, those of [`BULBUL_3`], each with all eleven, and none for any
/// other model. The model's name must match exactly.
pub(super) fn of(model: &str) -> Vec<Voice> {
    let voice = |name: &str, languages| Voice {
        id: name.to_owned(),
        name: name.to_owned(),
        languages,
    };
    match model {
        BULBUL_4 => BULBUL_4_VOICES
            .iter()
            .map(|name| voice(name, named_languages(name)))
            .collect(),
        BULBUL_3 => BULBUL_3_VOICES
            .iter()
            .map(|name| voice(name, LANGUAGES.map(str::to_owned).to_vec()))
            .collect(),
        _ => Vec::new(),
    }
}

/// Checks that `voice` is one of the voices of `model`. A model with no
/// voices here takes any voice: its voices are not known.
///
/// # Errors
///
/// Returns an [`ErrorKind::UnsupportedCapability`] refusal with
/// [`Refusal::UnknownVoice`] when `model` is one of the two speech models
/// and `voice` is not one of its voices, letter case included.
pub(super) fn check(model: &str, voice: &str) -> Result<(), ProviderError> {
    let listed = match model {
        BULBUL_4 => BULBUL_4_VOICES.contains(&voice),
        BULBUL_3 => BULBUL_3_VOICES.contains(&voice),
        _ => true,
    };
    if listed {
        Ok(())
    } else {
        Err(ProviderError::refused(
            ErrorKind::UnsupportedCapability,
            Refusal::UnknownVoice,
        ))
    }
}
