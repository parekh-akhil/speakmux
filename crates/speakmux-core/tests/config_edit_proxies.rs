//! Changes to the proxies of a configuration, and to what names one, keep
//! its comments and layout.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use speakmux_core::config::edit::{Change, apply};
use speakmux_core::config::{Passthrough, SecretRef, load};

const FILE: &str = r#"# My gateway.
[proxies.office]
url = "http://proxy.example:3128" # second floor
username = "speakmux"
password = "secret:OFFICE"

[providers.groq]
credentials = ["env:GROQ", "env:GROQ_2"] # two accounts

[network]
proxy = "office" # for all
"#;

fn key(text: &str) -> SecretRef {
    SecretRef::parse(text).unwrap()
}

fn edited(text: &str, change: Change) -> String {
    let text = apply(text, &[change]).unwrap();
    load(&text, "config.toml").expect("the edited file loads");
    text
}

fn refused(text: &str, change: Change) -> String {
    apply(text, &[change]).unwrap_err().to_string()
}

fn some(text: &str) -> Option<String> {
    Some(text.to_owned())
}

fn service(proxy: Option<&str>) -> Change {
    Change::ServiceProxy {
        service: "groq".into(),
        proxy: proxy.map(str::to_owned),
    }
}

fn of_key(name: &str, proxy: Option<&str>) -> Change {
    Change::KeyProxy {
        service: "groq".into(),
        key: key(name),
        proxy: proxy.map(str::to_owned),
    }
}

fn paris(username: Option<&str>) -> Change {
    Change::AddProxy {
        name: "paris".into(),
        url: "socks5://paris.example:1080".into(),
        username: username.map(str::to_owned),
        password: username.map(|_| key("env:PARIS")),
    }
}

#[test]
fn a_proxy_is_added_after_the_others_or_to_a_file_without_any() {
    let text = edited(FILE, paris(Some("secret:WHO")));
    assert!(
        text.contains(
            "password = \"secret:OFFICE\"\n\n[proxies.paris]\n\
             url = \"socks5://paris.example:1080\"\nusername = \"secret:WHO\"\n\
             password = \"env:PARIS\"\n\n[providers.groq]"
        ),
        "{text}"
    );
    let first = edited(
        "[providers.groq]\ncredentials = [\"env:GROQ\"]\n",
        paris(None),
    );
    assert!(
        first.ends_with("\n[proxies.paris]\nurl = \"socks5://paris.example:1080\"\n"),
        "{first}"
    );
    assert_eq!(
        refused(&text, paris(None)),
        "there is already a proxy `paris`"
    );
}

#[test]
fn the_address_and_the_sign_in_of_a_proxy_change_and_comments_stay() {
    let text = edited(
        FILE,
        Change::ProxyAddress {
            name: "office".into(),
            url: "https://new.example".into(),
        },
    );
    assert!(text.contains("url = \"https://new.example\" # second floor\n"));

    let sign_in = |username, password: Option<&str>| Change::ProxySignIn {
        name: "office".into(),
        username,
        password: password.map(key),
    };
    let text = edited(FILE, sign_in(some("other"), Some("secret:OFFICE_2")));
    assert!(text.contains("username = \"other\"\npassword = \"secret:OFFICE_2\"\n"));
    let text = edited(FILE, sign_in(some("other"), None));
    assert!(text.contains("username = \"other\"\n\n"), "{text}");
    let text = edited(FILE, sign_in(None, None));
    assert!(!text.contains("username") && !text.contains("password"));
}

#[test]
fn the_proxy_of_the_network_a_service_and_a_key_is_set_and_removed() {
    let network = |proxy| Change::NetworkProxy { proxy };
    let direct = edited(FILE, network(some("direct")));
    assert!(direct.contains("proxy = \"direct\" # for all\n"));
    let none = edited(FILE, network(None));
    assert!(!none.contains("[network]"), "{none}");
    let again = edited(&none, network(some("office")));
    assert!(
        again.ends_with("\n[network]\nproxy = \"office\"\n"),
        "{again}"
    );

    let text = edited(FILE, service(Some("direct")));
    assert!(
        text.contains("# two accounts\nproxy = \"direct\"\n"),
        "{text}"
    );
    assert_eq!(edited(&text, service(None)), FILE);

    let one = edited(FILE, of_key("env:GROQ_2", Some("office")));
    assert!(
        one.contains("key_proxies = { \"env:GROQ_2\" = \"office\" }\n"),
        "{one}"
    );
    let two = edited(&one, of_key("env:GROQ", Some("direct")));
    assert!(
        two.contains("key_proxies = { \"env:GROQ_2\" = \"office\", \"env:GROQ\" = \"direct\" }\n"),
        "{two}"
    );
    let one = edited(&two, of_key("env:GROQ_2", None));
    assert!(
        one.contains("key_proxies = { \"env:GROQ\" = \"direct\" }\n"),
        "{one}"
    );
    assert_eq!(edited(&one, of_key("env:GROQ", None)), FILE);
    assert_eq!(edited(FILE, of_key("env:GROQ", None)), FILE);
}

#[test]
fn key_proxies_in_a_table_of_their_own_stay_in_it() {
    let file = format!("{FILE}\n[providers.groq.key_proxies]\n\"env:GROQ\" = \"direct\" # slow\n");

    let text = edited(&file, of_key("env:GROQ", Some("office")));

    assert!(
        text.ends_with("\"env:GROQ\" = \"office\" # slow\n"),
        "{text}"
    );
}

#[test]
fn a_proxy_in_use_is_not_removed_and_its_users_are_named() {
    let remove = || Change::RemoveProxy {
        name: "office".into(),
    };
    let text = edited(FILE, of_key("env:GROQ", Some("office")))
        + "[billing.openai]\nadmin_key = \"env:ADMIN\"\nproxy = \"office\"\n";
    assert_eq!(
        refused(&text, remove()),
        "proxy `office` is used by everything (`[network]`), service `groq`, \
         `[billing.openai]`; choose another proxy or none there first"
    );
    let unused = edited(FILE, Change::NetworkProxy { proxy: None });
    let text = edited(&unused, remove());
    assert!(!text.contains("proxies"), "{text}");
    assert_eq!(refused(&text, remove()), "there is no proxy `office`");
}

#[test]
fn a_proxy_or_a_key_that_is_not_there_is_refused() {
    let missing = "there is no proxy `nope`";
    let network = Change::NetworkProxy {
        proxy: some("nope"),
    };
    assert_eq!(refused(FILE, network), missing);
    assert_eq!(refused(FILE, service(Some("nope"))), missing);
    assert_eq!(refused(FILE, of_key("env:GROQ", Some("nope"))), missing);
    assert_eq!(
        refused(FILE, of_key("env:NOPE", Some("office"))),
        "service `groq` has no key `env:NOPE`"
    );
}

#[test]
fn what_apps_reach_of_a_service_is_set_and_removed() {
    let reach = |service: &str, passthrough| Change::ServicePassthrough {
        service: service.into(),
        passthrough,
    };
    let speech = edited(FILE, reach("groq", Passthrough::Speech));
    assert!(
        speech.contains("# two accounts\npassthrough = \"speech\"\n"),
        "{speech}"
    );
    let noted = speech.replace("\"speech\"", "\"speech\" # for the radio");
    let all = edited(&noted, reach("groq", Passthrough::All));
    assert!(all.contains("passthrough = \"all\" # for the radio\n"));
    assert_eq!(edited(&speech, reach("groq", Passthrough::Off)), FILE);
    assert_eq!(edited(FILE, reach("groq", Passthrough::Off)), FILE);
    assert!(refused(FILE, reach("deepgram", Passthrough::All)).contains("deepgram"));
}
