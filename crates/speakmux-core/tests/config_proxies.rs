//! `[proxies]`, `[network]` and the `proxy` and `key_proxies` of a provider:
//! what is read, what is refused, and which way a call leaves.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod config_common;

use std::collections::BTreeMap;

use config_common::{PROVIDER, errors, single};
use speakmux_core::config::edit::{Change, apply};
use speakmux_core::config::{
    Config, ConfigErrorKind, ProxyChoice, ProxyRoute, ProxyUser, SecretRef, is_this_computer, load,
};
use url::Url;

/// A secret written where none belongs. No message may repeat it.
const PASTED: &str = "zqPasted0123456789Secret";

/// Two proxies, and a provider with two keys.
const FILE: &str = r#"[proxies.office]
url = "http://proxy.example:3128"
username = "speakmux"
password = "secret:OFFICE_PASSWORD"

[proxies.paris]
url = "socks5://paris.example:1080"

[providers.deepgram]
credentials = ["env:KEY_1", "secret:KEY_2"]
"#;

fn loaded(text: &str) -> Config {
    load(text, "config.toml").unwrap()
}

fn key(text: &str) -> SecretRef {
    SecretRef::parse(text).unwrap()
}

/// [`FILE`] with `entry` added to the provider and `more` after it.
fn with(entry: &str, more: &str) -> Config {
    loaded(&format!("{FILE}{entry}\n{more}"))
}

#[test]
fn a_proxy_is_read_with_its_address_its_user_and_where_its_password_is() {
    let config = with("", "");

    let office = &config.proxies["office"];
    assert_eq!(office.url.as_str(), "http://proxy.example:3128/");
    assert_eq!(
        office.username,
        Some(ProxyUser::Plain("speakmux".to_owned()))
    );
    assert_eq!(office.password, Some(key("secret:OFFICE_PASSWORD")));
    assert!(office.is_unencrypted());
    let paris = &config.proxies["paris"];
    assert_eq!((&paris.username, &paris.password), (&None, &None));
    assert_eq!(config.network.proxy, None);
}

#[test]
fn a_user_name_may_be_a_reference_and_a_written_one_is_not_in_debug_output() {
    let config = loaded(&format!(
        "[proxies.a]\nurl = \"https://a.example\"\nusername = \"env:WHO\"\npassword = \"env:PW\"\n\
         [proxies.b]\nurl = \"https://b.example\"\nusername = \"{PASTED}\"\n"
    ));

    let a = &config.proxies["a"];
    assert_eq!(a.username, Some(ProxyUser::Secret(key("env:WHO"))));
    assert!(!a.is_unencrypted());
    let needed: Vec<_> = a.secrets().map(ToString::to_string).collect();
    assert_eq!(needed, ["env:WHO", "env:PW"]);
    assert!(!format!("{config:?}").contains(PASTED));
}

#[test]
fn a_call_goes_by_its_key_then_its_entry_then_the_network_then_the_environment() {
    let first = key("env:KEY_1");
    let second = key("secret:KEY_2");
    let route = |config: &Config, key| match config.route_of("deepgram", key) {
        ProxyRoute::Environment => "environment".to_owned(),
        ProxyRoute::Direct => "direct".to_owned(),
        ProxyRoute::Named(name) => name.to_owned(),
    };

    let nothing = with("", "");
    assert_eq!(route(&nothing, &first), "environment");
    assert!(nothing.uses_environment_proxy());

    let network = with("", "[network]\nproxy = \"office\"");
    assert_eq!(route(&network, &first), "office");
    assert!(!network.uses_environment_proxy());

    let entry = with("proxy = \"paris\"", "[network]\nproxy = \"office\"");
    assert_eq!(route(&entry, &first), "paris");

    let own = with(
        "proxy = \"paris\"\nkey_proxies = { \"secret:KEY_2\" = \"direct\" }",
        "[network]\nproxy = \"office\"",
    );
    assert_eq!(route(&own, &first), "paris");
    assert_eq!(route(&own, &second), "direct");
    assert_eq!(
        own.providers["deepgram"].key_proxies[&second],
        ProxyChoice::Direct
    );
}

#[test]
fn a_server_on_this_computer_is_reached_through_a_proxy_only_when_its_entry_says_so() {
    let local = |entry: &str| {
        loaded(&format!(
            "[proxies.office]\nurl = \"http://proxy.example:3128\"\n[network]\nproxy = \"office\"\n\
             [providers.local]\nkind = \"openai_compatible\"\n\
             base_url = \"http://127.0.0.1:8000/v1\"\ncredentials = [\"env:KEY\"]\n{entry}"
        ))
    };
    let key = key("env:KEY");

    assert_eq!(local("").route_of("local", &key), ProxyRoute::Direct);
    assert_eq!(
        local("proxy = \"office\"").route_of("local", &key),
        ProxyRoute::Named("office")
    );
}

#[test]
fn the_addresses_of_this_computer_are_known() {
    let local = |url: &str| is_this_computer(&Url::parse(url).unwrap());

    for url in [
        "http://localhost:1",
        "http://LOCALHOST.",
        "http://a.localhost",
        "http://127.8.0.1",
        "http://[::1]:80",
        "http://[::ffff:127.0.0.1]",
        "socks5://127.0.0.1:1080",
        "socks5://localhost",
    ] {
        assert!(local(url), "{url}");
    }
    for url in [
        "http://localhost.example",
        "http://10.0.0.1",
        "http://0.0.0.0",
        "socks5://10.0.0.1",
    ] {
        assert!(!local(url), "{url}");
    }
}

#[test]
fn what_openai_billed_is_read_by_its_own_proxy_or_by_the_network() {
    let billing = |more: &str| {
        with(
            "",
            &format!(
                "[network]\nproxy = \"office\"\n[billing.openai]\nadmin_key = \"env:ADMIN\"\n{more}"
            ),
        )
    };

    assert_eq!(
        billing("").route_of_openai_billing(),
        ProxyRoute::Named("office")
    );
    let own = billing("proxy = \"paris\"");
    assert_eq!(own.route_of_openai_billing(), ProxyRoute::Named("paris"));
    assert!(
        own.billing
            .fields()
            .contains(&("openai.proxy", "\"paris\"".to_owned()))
    );
}

#[test]
fn an_address_that_is_no_proxy_is_refused_and_not_repeated() {
    let host = PASTED.to_ascii_lowercase();
    for address in [
        format!("socks4://{host}.example"),
        format!("ftp://{host}.example"),
        host.clone(),
        "http://".to_owned(),
        format!("http://user:{host}@proxy.example"),
        format!("http://{host}@proxy.example"),
        format!("http://proxy.example/{host}"),
        format!("http://proxy.example/?a={host}"),
        format!("socks5://proxy.example/#{host}"),
    ] {
        let text = format!("[proxies.a]\nurl = \"{address}\"\n");
        let error = single(&text, ConfigErrorKind::InvalidUrl, 2);
        assert!(!error.to_string().contains(&host), "{address}: {error}");
    }
}

#[test]
fn a_proxy_without_an_address_or_with_a_password_and_no_user_is_refused() {
    single(
        "[proxies.a]\nusername = \"me\"\n",
        ConfigErrorKind::MissingKey,
        1,
    );
    single(
        "[proxies.a]\nurl = \"http://a.example\"\npassword = \"env:PW\"\n",
        ConfigErrorKind::MissingKey,
        3,
    );
}

#[test]
fn a_password_in_the_file_is_refused_and_not_repeated() {
    let text = format!(
        "[proxies.a]\nurl = \"http://a.example\"\nusername = \"me\"\npassword = \"{PASTED}\"\n"
    );
    let error = single(&text, ConfigErrorKind::InvalidSecretRef, 4);
    assert!(!error.to_string().contains(PASTED), "{error}");

    let text = format!("[proxies.a]\nurl = \"http://a.example\"\nusername = \"me:{PASTED}\"\n");
    let error = single(&text, ConfigErrorKind::InvalidUsername, 3);
    assert!(!error.to_string().contains(PASTED), "{error}");
}

#[test]
fn no_proxy_may_be_named_direct() {
    single(
        "[proxies.direct]\nurl = \"http://a.example\"\n",
        ConfigErrorKind::InvalidName,
        1,
    );
}

#[test]
fn a_name_no_proxy_has_is_refused_wherever_it_is_written() {
    let places = [
        format!("{PROVIDER}proxy = \"nowhere\"\n"),
        format!("{PROVIDER}key_proxies = {{ \"env:GROQ_KEY\" = \"nowhere\" }}\n"),
        "\n[network]\nproxy = \"nowhere\"\n".to_owned(),
        "[billing.openai]\nadmin_key = \"env:ADMIN\"\nproxy = \"nowhere\"\n".to_owned(),
    ];
    for text in places {
        let error = single(&text, ConfigErrorKind::UnknownProxy, 3);
        assert!(error.message.contains("`nowhere`"), "{error}");
    }
    let hidden = single(
        &format!("{PROVIDER}proxy = \"{PASTED}\"\n"),
        ConfigErrorKind::UnknownProxy,
        3,
    );
    assert!(!hidden.to_string().contains(PASTED), "{hidden}");
}

#[test]
fn a_proxy_for_a_key_the_entry_does_not_list_is_refused_and_not_repeated() {
    for written in ["env:OTHER_KEY", "secret:GROQ_KEY", PASTED] {
        let text = format!("{PROVIDER}key_proxies = {{ \"{written}\" = \"direct\" }}\n");
        let error = single(&text, ConfigErrorKind::UnknownCredential, 3);
        assert!(!error.to_string().contains(written), "{error}");
    }
}

#[test]
fn a_refused_proxy_does_not_make_its_users_wrong_too() {
    let text = format!("{PROVIDER}proxy = \"a\"\n[proxies.a]\nurl = \"ftp://a.example\"\n");
    assert_eq!(errors(&text).len(), 1);
}

#[test]
fn a_password_that_is_not_set_keeps_the_gateway_from_starting() {
    let text = format!("{FILE}\n[server.auth]\nenabled = false\n");
    let env = BTreeMap::from([("KEY_1".to_owned(), "a".to_owned())]);

    let problems = loaded(&text).serving_problems(&text, "config.toml", &env);

    let messages: Vec<_> = problems
        .iter()
        .map(|error| error.message.as_str())
        .collect();
    assert_eq!(messages.len(), 2, "{messages:?}");
    assert_eq!(
        messages[1],
        "proxy `office`: key `OFFICE_PASSWORD` is not in the secrets file"
    );
}

#[test]
fn a_variable_of_a_proxy_is_one_that_serving_reads() {
    let config = loaded(
        "[proxies.a]\nurl = \"http://a.example\"\nusername = \"env:WHO\"\npassword = \"env:PW\"\n",
    );
    let names: Vec<_> = config.environment_variables().into_iter().collect();
    assert_eq!(names, ["PW", "WHO"]);
}

#[test]
fn a_key_whose_way_out_changed_starts_with_no_health_of_before() {
    let place = |now: &Config, before: &Config| now.key_place(before, "deepgram", 0);
    let before = with("proxy = \"office\"", "");

    assert_eq!(place(&before, &before), Some(0));
    assert_eq!(place(&with("proxy = \"paris\"", ""), &before), None);
    assert_eq!(place(&with("", ""), &before), None);
    let moved = FILE.replace(":3128", ":3129");
    let moved = loaded(&format!("{moved}proxy = \"office\"\n"));
    assert_eq!(place(&moved, &before), None);
    let other = FILE.replace(":1080", ":1081");
    let other = loaded(&format!("{other}proxy = \"office\"\n"));
    assert_eq!(place(&other, &before), Some(0));
}

#[test]
fn removing_and_importing_a_key_keeps_its_proxy_right() {
    let text = format!(
        "{FILE}key_proxies = {{ \"env:KEY_1\" = \"paris\", \"secret:KEY_2\" = \"direct\" }}\n"
    );
    let imported = apply(
        &text,
        &[Change::ImportKey {
            name: "KEY_1".into(),
        }],
    )
    .unwrap();
    let proxies = &loaded(&imported).providers["deepgram"].key_proxies;
    assert_eq!(
        proxies[&key("secret:KEY_1")],
        ProxyChoice::Named("paris".into())
    );
    assert_eq!(proxies.len(), 2);

    let remove = |key_name: &str| Change::RemoveKey {
        service: "deepgram".into(),
        key: key(key_name),
    };
    let one_left = apply(&text, &[remove("env:KEY_1")]).unwrap();
    assert_eq!(loaded(&one_left).providers["deepgram"].key_proxies.len(), 1);
    let none_left = apply(&text, &[remove("env:KEY_1"), remove("secret:KEY_2")]).unwrap();
    assert!(!none_left.contains("key_proxies"), "{none_left}");
}

#[test]
fn importing_a_key_reaches_the_user_name_and_the_password_of_a_proxy() {
    let text = "[proxies.a]\nurl = \"http://a.example\"\nusername = \"env:WHO\"\n\
                password = \"env:PW\"  # from the office\n";
    let import = |name: &str| Change::ImportKey { name: name.into() };

    let changed = apply(text, &[import("WHO"), import("PW")]).unwrap();

    assert_eq!(
        changed,
        text.replace("env:WHO", "secret:WHO")
            .replace("env:PW", "secret:PW")
    );
}
