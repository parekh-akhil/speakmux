//! The `speakmux` command line.

mod admin;
mod ask;
mod autostart;
mod background;
mod check_config;
mod cloned_voices;
mod gateway;
mod help;
mod home;
mod keys;
mod local_models;
mod log;
mod logs;
mod metrics;
mod outcome;
mod provider;
mod proxy;
mod report;
mod running;
mod serve;
mod setup;
mod start;
mod status;
mod stop;
mod store;
mod telemetry;
mod tools;
mod web;

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::OnceLock;

use clap::{Args, Parser, Subcommand};

/// Self-hosted gateway for speech-to-text and text-to-speech providers.
#[derive(Parser)]
#[command(
    name = "speakmux",
    version,
    long_version = long_version(),
    after_help = "Examples:\n  \
        speakmux setup            Set it up, step by step\n  \
        speakmux start            Run the gateway in the background\n  \
        speakmux status           See whether it runs, and where\n  \
        speakmux web              Open its web page\n  \
        speakmux help status      Read about one command"
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
}

/// What `speakmux --version` prints: the version, and the speech library that
/// runs models on this computer, which not every build has.
fn long_version() -> &'static str {
    static TEXT: OnceLock<String> = OnceLock::new();
    TEXT.get_or_init(|| {
        let local = speakmux_local::library().map_or_else(
            || "not in this build".to_owned(),
            |library| {
                format!(
                    "sherpa-onnx {}, ONNX Runtime {}",
                    library.sherpa_onnx, library.onnx_runtime
                )
            },
        );
        format!("{}\nlocal speech: {local}", env!("CARGO_PKG_VERSION"))
    })
}

/// Which settings file a command reads.
#[derive(Args)]
struct Settings {
    /// The configuration file. A relative path starts at the current
    /// directory [default: config.toml in the folder SPEAKMUX_HOME names,
    /// or in .speakmux in your home folder]
    #[arg(long, value_name = "PATH")]
    config: Option<PathBuf>,
}

impl Settings {
    /// Runs `command` with the settings file.
    fn read(self, command: impl FnOnce(&Path) -> ExitCode) -> ExitCode {
        match home::settings(self.config) {
            Ok(path) => command(&path),
            Err(problem) => outcome::failed(&problem),
        }
    }
}

#[derive(Subcommand)]
enum Command {
    /// Set speakmux up, step by step
    ///
    /// Asks for a provider and its key, makes the routes `default-stt` and
    /// `default-tts`, makes a key for your app, lets you choose a password
    /// for the web page, and starts the gateway. It ends with what your app
    /// needs. Run it again whenever you like: it asks only for what is
    /// missing and takes nothing away.
    ///
    /// `--yes` takes the suggested answers and asks nothing, for a script;
    /// then name the provider and where its key comes from.
    #[command(after_help = "Examples:\n  \
        speakmux setup\n  \
        speakmux setup --yes --provider groq --key-env GROQ_API_KEY --app my-app")]
    #[command(display_order = 10)]
    Setup {
        /// The first provider to add, such as groq
        #[arg(long, value_name = "PROVIDER")]
        provider: Option<String>,
        /// Read its key from standard input
        #[arg(long, conflicts_with = "key_env", requires = "provider")]
        key_stdin: bool,
        /// Take its key from this environment variable
        #[arg(long, value_name = "NAME", requires = "provider")]
        key_env: Option<String>,
        /// Save the key even when the test could not tell whether it works
        #[arg(long, requires = "provider")]
        untested: bool,
        /// Make a key for the app of this name
        #[arg(long, value_name = "NAME")]
        app: Option<String>,
        /// Start the gateway when you sign in
        #[arg(long)]
        autostart: bool,
        /// Do not start the gateway now
        #[arg(long)]
        no_start: bool,
        /// Take the suggested answers and ask nothing
        #[arg(long, short)]
        yes: bool,
        #[command(flatten)]
        settings: Settings,
    },
    /// Check a configuration file and print what it will do
    ///
    /// When the file is valid, the provider entries, the chains and, for
    /// every chain, the effective value of every routing switch are printed
    /// to standard output, then the gateway's own settings, and the exit
    /// code is 0. A value that differs from its default is marked "(default
    /// N)", and one that the chain's own table sets is marked "set on this
    /// chain". A chain that names a model the provider's manifest does not
    /// list gets a line that starts with "Warning:"; the exit code stays 0.
    ///
    /// Otherwise every problem is printed to standard error, one per line,
    /// as `file:line:column: message`, and the exit code is 1. A file that
    /// does not exist, is a directory or cannot be read is such a problem.
    ///
    /// No secret is resolved or printed. For every credential and gateway
    /// key written `env:NAME` the report says whether the environment
    /// variable NAME is set here. A credential or a gateway key whose
    /// variable is not set is reported and is not an error, because the
    /// check may run on another machine than the gateway; the last line
    /// says that `serve` will refuse to start while such variables are not
    /// set. While authentication is on, a file that lists no gateway key is
    /// not an error: the report notes that apps are served only with access
    /// keys made on the web page.
    #[command(after_help = "Examples:\n  \
        speakmux check-config\n  \
        speakmux check-config --config config.toml")]
    #[command(display_order = 51)]
    CheckConfig {
        #[command(flatten)]
        settings: Settings,
    },
    /// Start the gateway in the background
    ///
    /// The settings file is checked first, and every problem is printed as
    /// `serve` prints it, with exit code 1. The command ends when the gateway
    /// answers; the gateway goes on when this terminal is closed. It logs to
    /// files, which `speakmux logs` shows. While no admin password is set,
    /// the command prints a link to choose one.
    ///
    /// Keys that the settings take from environment variables (`env:NAME`)
    /// are refused: a gateway in the background does not have the variables
    /// of this terminal. Keep them in `secrets.toml` instead.
    ///
    /// On Linux it is a systemd service of yours and on macOS a launchd
    /// agent, and both start it again after a crash. On Windows it is a
    /// hidden process, which runs until you stop it or sign out.
    #[command(after_help = "Examples:\n  \
        speakmux start\n  \
        speakmux start --config config.toml")]
    #[command(display_order = 20)]
    Start {
        #[command(flatten)]
        settings: Settings,
    },
    /// Stop the gateway and start it again in the background
    ///
    /// The settings file is checked first: a gateway that works is not
    /// stopped for a file with a mistake. One that does not run is started.
    /// One that runs in a terminal is left alone, and the command says what
    /// to do.
    #[command(after_help = "Example:\n  \
        speakmux restart")]
    #[command(display_order = 22)]
    Restart {
        #[command(flatten)]
        settings: Settings,
    },
    /// Show the log of the gateway in the background
    ///
    /// The log has one line per request, and every warning. There is a file
    /// for each day in the folder `logs` next to the settings file, and the
    /// last 7 are kept.
    #[command(after_help = "Examples:\n  \
        speakmux logs\n  \
        speakmux logs --lines 500\n  \
        speakmux logs --follow    Go on until Ctrl+C")]
    #[command(display_order = 24)]
    Logs {
        #[command(flatten)]
        settings: Settings,
        /// How many of the last lines to print
        #[arg(long, short = 'n', value_name = "N", default_value_t = 100)]
        lines: usize,
        /// Print new lines as they come, until Ctrl+C
        #[arg(long, short)]
        follow: bool,
    },
    /// Start the gateway when you sign in, or no longer
    #[command(after_help = "Examples:\n  \
        speakmux autostart on\n  \
        speakmux autostart off")]
    #[command(subcommand)]
    #[command(display_order = 25)]
    Autostart(AutostartCommand),
    /// Add, list, test and remove speech providers
    ///
    /// The same as the Services page of the web page. It works while the
    /// gateway runs, which then uses the change at once, and while it does
    /// not.
    #[command(after_help = "Examples:\n  \
        speakmux provider add\n  \
        speakmux provider list\n  \
        speakmux provider help add")]
    #[command(subcommand)]
    #[command(display_order = 30)]
    Provider(ProviderCommand),
    /// Send the calls to providers through a proxy
    ///
    /// For a network that lets nothing out directly, or to reach a provider
    /// from another address.
    #[command(after_help = "Examples:\n  \
        speakmux proxy add office --url http://proxy.example:3128\n  \
        speakmux proxy use office\n  \
        speakmux proxy list")]
    #[command(subcommand)]
    #[command(display_order = 32)]
    Proxy(ProxyCommand),
    /// Let your monitoring tool read requests, errors, delays and cost
    ///
    /// It is off until you turn it on, and nothing goes to anyone but the
    /// tool you choose. docs/monitoring.md says how to connect Prometheus,
    /// Grafana and OpenTelemetry.
    #[command(after_help = "Examples:\n  \
        speakmux metrics on\n  \
        speakmux metrics status\n  \
        speakmux metrics key")]
    #[command(subcommand)]
    #[command(display_order = 34)]
    Metrics(MetricsCommand),
    /// Tell the speakmux project once a week that you use it, if you like
    ///
    /// It is off until you turn it on. `show` prints everything a report
    /// says; docs/telemetry.md explains each field.
    #[command(after_help = "Examples:\n  \
        speakmux telemetry show\n  \
        speakmux telemetry on\n  \
        speakmux telemetry off")]
    #[command(subcommand)]
    #[command(display_order = 35)]
    Telemetry(TelemetryCommand),
    /// List, download and remove speech models for this computer
    ///
    /// They turn speech into text and text into speech without a provider and
    /// without a network. Nothing is downloaded until you ask for it. The
    /// names your apps may use as their model are in `speakmux models`.
    #[command(after_help = "Examples:\n  \
        speakmux model list\n  \
        speakmux model get whisper-turbo\n  \
        speakmux model remove whisper-turbo")]
    #[command(subcommand)]
    #[command(display_order = 33)]
    Model(ModelCommand),
    /// Make a voice from a recording of someone, list them and delete one
    ///
    /// Only with a provider that makes voices, such as Gnani. The recording
    /// is sent to it, and this gateway keeps none.
    #[command(after_help = "Examples:\n  \
        speakmux voice clone Asha --file asha.wav\n  \
        speakmux voice list\n  \
        speakmux voice delete Asha")]
    #[command(subcommand)]
    #[command(display_order = 34)]
    Voice(VoiceCommand),
    /// Make, list and remove the keys that your apps use
    ///
    /// An app sends its key to this gateway, and never sees the keys of the
    /// providers.
    #[command(after_help = "Examples:\n  \
        speakmux key create my-app\n  \
        speakmux key list")]
    #[command(subcommand)]
    #[command(display_order = 31)]
    Key(KeyCommand),
    /// List what your apps may name as their model
    ///
    /// The routes, and every model of every provider as `provider/model`.
    #[command(display_order = 40)]
    #[command(after_help = "Examples:\n  \
        speakmux models\n  \
        speakmux models --json")]
    Models {
        /// Print JSON, for a script
        #[arg(long)]
        json: bool,
        #[command(flatten)]
        settings: Settings,
    },
    /// List the voices of a model
    ///
    /// It costs nothing. Some providers are asked for their list.
    #[command(display_order = 41)]
    #[command(after_help = "Examples:\n  \
        speakmux voices\n  \
        speakmux voices deepgram/aura-2")]
    Voices {
        /// The model or route [default: the route default-tts]
        model: Option<String>,
        /// Print JSON, for a script
        #[arg(long)]
        json: bool,
        #[command(flatten)]
        settings: Settings,
    },
    /// Speak a text into a file. This is a paid call
    ///
    /// The gateway must run. The end of the file's name chooses the format:
    /// wav, mp3, flac, ogg, opus, webm, m4a or pcm, of which a provider may
    /// have only some. Then it says who answered, in what time and at what
    /// cost.
    #[command(display_order = 42)]
    #[command(after_help = "Examples:\n  \
        speakmux say \"Good morning\" --out morning.wav\n  \
        speakmux say \"Good morning\" --out morning.mp3 --model deepgram/aura-2 --voice thalia-en\n  \
        speakmux say - --out page.wav < page.txt")]
    Say {
        /// The text, or - to read it from standard input
        text: String,
        /// The file to write. One that is there is replaced
        #[arg(long, short, value_name = "FILE")]
        out: PathBuf,
        /// The model or route [default: the route default-tts]
        #[arg(long)]
        model: Option<String>,
        /// The voice [default: the one of the route]
        #[arg(long)]
        voice: Option<String>,
        /// The language of the text, such as en or hi
        #[arg(long)]
        language: Option<String>,
        #[command(flatten)]
        settings: Settings,
    },
    /// Write down what is said in a file. This is a paid call
    ///
    /// The gateway must run. The text goes to standard output, and who
    /// answered, in what time and at what cost, to standard error.
    #[command(display_order = 43)]
    #[command(after_help = "Examples:\n  \
        speakmux transcribe meeting.mp3\n  \
        speakmux transcribe meeting.mp3 > meeting.txt")]
    Transcribe {
        /// The audio file
        file: PathBuf,
        /// The model or route [default: the route default-stt]
        #[arg(long)]
        model: Option<String>,
        /// The language that is spoken, such as en or hi
        #[arg(long)]
        language: Option<String>,
        #[command(flatten)]
        settings: Settings,
    },
    /// Show how much was used and what it cost
    ///
    /// Requests, failures and cost for each model. The cost is what a
    /// provider billed where that is known, and an estimate elsewhere.
    #[command(display_order = 44)]
    #[command(after_help = "Examples:\n  \
        speakmux usage\n  \
        speakmux usage --days 7")]
    Usage {
        /// How many days back
        #[arg(long, value_name = "N", default_value_t = 30, value_parser = clap::value_parser!(u32).range(1..=3650))]
        days: u32,
        /// Print JSON, for a script
        #[arg(long)]
        json: bool,
        #[command(flatten)]
        settings: Settings,
    },
    /// Run the gateway in this terminal, until Ctrl+C
    ///
    /// Reads the configuration file and refuses to start on any problem
    /// that `check-config` reports or that would stop the gateway from
    /// serving (a gateway key or a credential whose environment variable is
    /// not set, for example). Then it binds the address `listen` of
    /// `[server]`, asks the providers for their voices, builds every chain
    /// and begins to answer. Problems are printed to standard error, one
    /// per line, as `file:line:column: message`, and the exit code is 1.
    ///
    /// One line per request is logged to standard error. On Ctrl+C no new
    /// connection is taken; requests in progress are answered within
    /// `shutdown_grace_ms` of `[server]`, then the gateway stops with exit
    /// code 0. A second Ctrl+C stops it at once, with exit code 130. The
    /// signal SIGTERM and `speakmux stop` stop it in the same order.
    ///
    /// While it runs, the files `config.toml.lock` and
    /// `config.toml.run.json` stand next to the configuration file: `status`,
    /// `stop` and `web` find the gateway by them. A second gateway with the
    /// same file is refused.
    #[command(after_help = "Examples:\n  \
        speakmux serve\n  \
        speakmux serve --config config.toml")]
    #[command(display_order = 50)]
    Serve {
        #[command(flatten)]
        settings: Settings,
        /// Run as `speakmux start` runs it: with a log in files, and going
        /// on when the terminal is closed
        #[arg(long, hide = true)]
        background: bool,
    },
    /// Say whether the gateway runs, where, and whether anything is wrong
    ///
    /// Prints its address, how long it has run, its providers and routes,
    /// and then anything that waits for you: a problem in the configuration
    /// file, a change made by hand and not loaded yet, a key without a
    /// value. It calls no provider.
    ///
    /// The exit code is 0 while it runs, 3 when it does not, and 1 when that
    /// could not be found out.
    #[command(after_help = "Examples:\n  \
        speakmux status\n  \
        speakmux status --json")]
    #[command(display_order = 23)]
    Status {
        #[command(flatten)]
        settings: Settings,
        /// Print JSON, for a script
        #[arg(long)]
        json: bool,
    },
    /// Stop the gateway
    ///
    /// It takes no new connection, finishes the requests in progress within
    /// `shutdown_grace_ms` of `[server]` and ends; the command waits until
    /// it has. It stops a gateway started in another terminal too. When none
    /// runs it says so, and the exit code is 0.
    #[command(after_help = "Examples:\n  \
        speakmux stop\n  \
        speakmux stop --force")]
    #[command(display_order = 21)]
    Stop {
        #[command(flatten)]
        settings: Settings,
        /// End it at once and cut off the requests in progress
        #[arg(long)]
        force: bool,
    },
    /// Open the web page of the running gateway
    ///
    /// The page has the playgrounds, the providers, the routes, the keys for
    /// your apps and what you have used. While no admin password is set, the
    /// command prints a link to choose one; a link printed before then stops
    /// working.
    #[command(after_help = "Examples:\n  \
        speakmux web\n  \
        speakmux web --print      Only print the address")]
    #[command(display_order = 26)]
    Web {
        #[command(flatten)]
        settings: Settings,
        /// Print the address and open nothing
        #[arg(long)]
        print: bool,
    },
    /// Run a speech model for the gateway, which starts this itself
    #[cfg(feature = "local-speech")]
    #[command(hide = true)]
    LocalWorker,
    /// Manage the admin of the web page
    #[command(after_help = "Example:\n  \
        speakmux admin help reset-password")]
    #[command(subcommand)]
    #[command(display_order = 52)]
    Admin(AdminCommand),
}

#[derive(Subcommand)]
enum ProviderCommand {
    /// Add a provider, or another key for one that is there
    ///
    /// Asks for what you leave out. The key is tested first, with a call that
    /// costs nothing, and is saved in `secrets.toml` next to the settings
    /// file. A key that the provider rejects is not saved.
    ///
    /// A key is never an argument, because other users of a computer can see
    /// those: type it when asked, pipe it, or name a variable that has it.
    #[command(after_help = "Examples:\n  \
        speakmux provider add\n  \
        speakmux provider add groq\n  \
        speakmux provider add groq --key-env GROQ_API_KEY\n  \
        speakmux provider add openai_compatible --name local \\\n      \
        --base-url http://127.0.0.1:8000/v1 --stt-model whisper-small")]
    Add {
        /// Which provider: deepgram, gemini, gnani, groq, openai,
        /// openai_compatible or sarvam
        #[arg(value_name = "PROVIDER")]
        kind: Option<String>,
        /// The name your apps use for it [default: the provider's]
        #[arg(long)]
        name: Option<String>,
        /// The address of an openai_compatible server
        #[arg(long, value_name = "URL")]
        base_url: Option<String>,
        /// A speech to text model to offer; may be given more than once
        #[arg(long = "stt-model", value_name = "MODEL")]
        stt_models: Vec<String>,
        /// A text to speech model to offer; may be given more than once
        #[arg(long = "tts-model", value_name = "MODEL")]
        tts_models: Vec<String>,
        /// Read the key from standard input
        #[arg(long, conflicts_with = "key_env")]
        key_stdin: bool,
        /// Take the key from this environment variable
        #[arg(long, value_name = "NAME")]
        key_env: Option<String>,
        /// Save the key even when the test could not tell whether it works
        #[arg(long)]
        untested: bool,
        /// The proxy its calls go through, or `direct` for none; for another
        /// key of a provider that is there, the proxy of that key
        #[arg(long)]
        proxy: Option<String>,
        #[command(flatten)]
        settings: Settings,
    },
    /// List the providers, their keys and their models
    ///
    /// A key is shown by its name and its last four characters. No provider
    /// is called.
    #[command(after_help = "Examples:\n  \
        speakmux provider list\n  \
        speakmux provider list --json")]
    List {
        /// Print JSON, for a script
        #[arg(long)]
        json: bool,
        #[command(flatten)]
        settings: Settings,
    },
    /// Test the keys, which costs nothing
    ///
    /// Shows the models that each key may use, where the provider says so.
    /// The exit code is 1 when a key does not work.
    #[command(after_help = "Examples:\n  \
        speakmux provider test\n  \
        speakmux provider test groq")]
    Test {
        /// The provider, by its name [default: all]
        name: Option<String>,
        #[command(flatten)]
        settings: Settings,
    },
    /// Remove a provider
    ///
    /// One that a route uses stays, and the command names the route. The key
    /// stays in `secrets.toml`.
    #[command(after_help = "Example:\n  \
        speakmux provider remove groq")]
    Remove {
        /// The provider, by its name
        name: String,
        /// Do not ask first
        #[arg(long, short)]
        yes: bool,
        #[command(flatten)]
        settings: Settings,
    },
    /// Let apps reach the provider's own API, at `/passthrough/NAME/`
    ///
    /// For what speakmux has no option for: an app sends a request in the
    /// provider's own form, with its gateway key, and gets the provider's own
    /// answer. `speech` reaches the speech endpoints and the list of models.
    /// `all` reaches every address with your key there, also those that change
    /// or delete what your account holds. An app's key needs leave too:
    /// `speakmux key passthrough`.
    #[command(after_help = "Examples:\n  \
        speakmux provider passthrough deepgram speech\n  \
        speakmux provider passthrough deepgram off")]
    Passthrough {
        /// The provider, by its name
        name: String,
        /// What an app reaches
        #[arg(value_parser = ["off", "speech", "all"])]
        reach: String,
        #[command(flatten)]
        settings: Settings,
    },
    /// Copy keys from environment variables into `secrets.toml`
    ///
    /// A gateway in the background does not have the variables of your
    /// terminal. This copies every variable that the settings name
    /// (`env:NAME`) from this terminal, and writes `secret:NAME` in its place.
    /// The settings before the change are kept, as Undo on the web page
    /// needs them.
    #[command(after_help = "Example:\n  \
        speakmux provider import-keys")]
    ImportKeys {
        /// Do not ask first
        #[arg(long, short)]
        yes: bool,
        #[command(flatten)]
        settings: Settings,
    },
}

#[derive(Subcommand)]
enum ModelCommand {
    /// List the models, what each is good for and which are here
    #[command(after_help = "Examples:\n  \
        speakmux model list\n  \
        speakmux model list --json")]
    List {
        /// Print JSON, for a script
        #[arg(long)]
        json: bool,
        #[command(flatten)]
        settings: Settings,
    },
    /// Download a model, after a yes to its licence
    ///
    /// It shows the size and the licence first. While the gateway runs, the
    /// gateway downloads it; otherwise this command does. A download that
    /// broke off goes on where it stopped when you run the command again.
    #[command(after_help = "Examples:\n  \
        speakmux model get\n  \
        speakmux model get omnilingual-1b\n  \
        speakmux model get supertonic-3 --yes")]
    Get {
        /// The model, by its name [default: asks]
        #[arg(value_name = "MODEL")]
        name: Option<String>,
        /// Agree to its licence, and do not ask
        #[arg(long, short)]
        yes: bool,
        #[command(flatten)]
        settings: Settings,
    },
    /// Remove a model from this computer
    ///
    /// A download that runs is stopped, and what an unfinished one left is
    /// removed too.
    #[command(after_help = "Example:\n  \
        speakmux model remove whisper-turbo")]
    Remove {
        /// The model, by its name
        #[arg(value_name = "MODEL")]
        name: String,
        /// Do not ask first
        #[arg(long, short)]
        yes: bool,
        #[command(flatten)]
        settings: Settings,
    },
}

#[derive(Subcommand)]
enum VoiceCommand {
    /// Make a voice from a recording of one person. This may be a paid call
    ///
    /// The gateway must run. It asks whether the person agreed. For Gnani the
    /// recording is a WAV or MP3 file of 5 to 30 seconds.
    #[command(after_help = "Example:\n  \
        speakmux voice clone Asha --file asha.wav")]
    Clone {
        /// The name to give it, which requests then name as their voice
        name: String,
        /// The recording
        #[arg(long, short, value_name = "FILE")]
        file: PathBuf,
        /// The provider that makes it [default: the only one that can]
        #[arg(long, value_name = "PROVIDER")]
        service: Option<String>,
        /// Say that the person in the recording agreed, and do not ask
        #[arg(long)]
        speaker_agreed: bool,
        #[command(flatten)]
        settings: Settings,
    },
    /// List the voices made from a recording
    #[command(after_help = "Examples:\n  \
        speakmux voice list\n  \
        speakmux voice list --json")]
    List {
        /// Print JSON, for a script
        #[arg(long)]
        json: bool,
        #[command(flatten)]
        settings: Settings,
    },
    /// Delete a voice made from a recording
    ///
    /// A request that names it is refused from then on.
    #[command(after_help = "Example:\n  \
        speakmux voice delete Asha")]
    Delete {
        /// The name of the voice
        name: String,
        /// The provider that made it, when two have a voice of this name
        #[arg(long, value_name = "PROVIDER")]
        service: Option<String>,
        /// Do not ask first
        #[arg(long, short)]
        yes: bool,
        #[command(flatten)]
        settings: Settings,
    },
}

#[derive(Subcommand)]
enum ProxyCommand {
    /// Add a proxy
    ///
    /// Nothing goes through it until `speakmux proxy use` says so. With a
    /// user name, its password is asked for and kept in `secrets.toml`. A
    /// password is never an argument, because other users of a computer can
    /// see those.
    #[command(after_help = "Examples:\n  \
        speakmux proxy add office --url http://proxy.example:3128\n  \
        speakmux proxy add paris --url socks5://paris.example:1080 --username me")]
    Add {
        /// A short name for it
        name: String,
        /// Its address: http://, https:// or socks5://, a host and a port
        #[arg(long)]
        url: String,
        /// The user name it asks for
        #[arg(long, value_name = "NAME")]
        username: Option<String>,
        /// Read its password from standard input
        #[arg(long, conflicts_with = "password_env")]
        password_stdin: bool,
        /// Take its password from this environment variable
        #[arg(long, value_name = "NAME")]
        password_env: Option<String>,
        #[command(flatten)]
        settings: Settings,
    },
    /// List the proxies, and what goes through them
    #[command(after_help = "Examples:\n  \
        speakmux proxy list\n  \
        speakmux proxy list --json")]
    List {
        /// Print JSON, for a script
        #[arg(long)]
        json: bool,
        #[command(flatten)]
        settings: Settings,
    },
    /// Choose what the calls to providers go through
    ///
    /// Every provider, unless you name one. `direct` means no proxy, also
    /// when the environment names one. `--reset` takes the choice back: a
    /// provider then goes by what every provider goes by, and those by the
    /// environment.
    #[command(after_help = "Examples:\n  \
        speakmux proxy use office\n  \
        speakmux proxy use direct --provider groq\n  \
        speakmux proxy use paris --provider groq --key GROQ_API_KEY_2\n  \
        speakmux proxy use --reset --provider groq")]
    Use {
        /// The proxy, by its name, or `direct`
        #[arg(required_unless_present = "reset", conflicts_with = "reset")]
        proxy: Option<String>,
        /// Take the choice back
        #[arg(long)]
        reset: bool,
        /// For this provider only
        #[arg(long, value_name = "NAME")]
        provider: Option<String>,
        /// For this key of the provider only, by the name `speakmux provider
        /// list` shows
        #[arg(long, value_name = "NAME", requires = "provider")]
        key: Option<String>,
        #[command(flatten)]
        settings: Settings,
    },
    /// Remove a proxy
    ///
    /// One that anything uses stays, and the command says what does. The
    /// password stays in `secrets.toml`.
    #[command(after_help = "Example:\n  \
        speakmux proxy remove office")]
    Remove {
        /// The proxy, by its name
        name: String,
        /// Do not ask first
        #[arg(long, short)]
        yes: bool,
        #[command(flatten)]
        settings: Settings,
    },
}

impl VoiceCommand {
    fn run(self) -> ExitCode {
        match self {
            Self::Clone {
                name,
                file,
                service,
                speaker_agreed,
                settings,
            } => settings.read(|path| {
                cloned_voices::clone(path, &name, &file, service.as_deref(), speaker_agreed)
            }),
            Self::List { json, settings } => settings.read(|path| cloned_voices::list(path, json)),
            Self::Delete {
                name,
                service,
                yes,
                settings,
            } => settings.read(|path| cloned_voices::delete(path, &name, service.as_deref(), yes)),
        }
    }
}

impl ProxyCommand {
    fn run(self) -> ExitCode {
        match self {
            Self::Add {
                name,
                url,
                username,
                password_stdin,
                password_env,
                settings,
            } => {
                let given = proxy::Given {
                    name,
                    url,
                    username,
                    password: key_from(password_env, password_stdin),
                };
                settings.read(|path| proxy::add(path, given))
            }
            Self::List { json, settings } => settings.read(|path| proxy::list(path, json)),
            Self::Use {
                proxy,
                reset: _,
                provider,
                key,
                settings,
            } => {
                let chosen = proxy::Use {
                    proxy,
                    provider,
                    key,
                };
                settings.read(|path| proxy::choose(path, &chosen))
            }
            Self::Remove {
                name,
                yes,
                settings,
            } => settings.read(|path| proxy::remove(path, &name, yes)),
        }
    }
}

#[derive(Subcommand)]
enum TelemetryCommand {
    /// Print what a report would say now, and the last one that was sent
    #[command(after_help = "Examples:\n  \
        speakmux telemetry show\n  \
        speakmux telemetry show --json")]
    Show {
        /// Print JSON, for a script
        #[arg(long)]
        json: bool,
        #[command(flatten)]
        settings: Settings,
    },
    /// Turn the usage counts on
    #[command(after_help = "Example:\n  \
        speakmux telemetry on")]
    On {
        #[command(flatten)]
        settings: Settings,
    },
    /// Turn the usage counts off
    #[command(after_help = "Example:\n  \
        speakmux telemetry off")]
    Off {
        #[command(flatten)]
        settings: Settings,
    },
}

impl TelemetryCommand {
    fn run(self) -> ExitCode {
        match self {
            Self::Show { json, settings } => settings.read(|path| telemetry::show(path, json)),
            Self::On { settings } => settings.read(|path| telemetry::turn(path, true)),
            Self::Off { settings } => settings.read(|path| telemetry::turn(path, false)),
        }
    }
}

#[derive(Subcommand)]
enum MetricsCommand {
    /// Say whether they are on, who may read them and where they are sent
    #[command(after_help = "Examples:\n  \
        speakmux metrics status\n  \
        speakmux metrics status --json")]
    Status {
        /// Print JSON, for a script
        #[arg(long)]
        json: bool,
        #[command(flatten)]
        settings: Settings,
    },
    /// Turn them on: `/metrics` then answers programs on this computer
    #[command(after_help = "Example:\n  \
        speakmux metrics on")]
    On {
        #[command(flatten)]
        settings: Settings,
    },
    /// Turn them off
    #[command(after_help = "Example:\n  \
        speakmux metrics off")]
    Off {
        #[command(flatten)]
        settings: Settings,
    },
    /// Make a key that reads them from another computer
    ///
    /// It is shown once and kept in `secrets.toml`. From then on every
    /// reader needs it, on this computer too. A new key takes the place of
    /// the last one.
    #[command(after_help = "Examples:\n  \
        speakmux metrics key\n  \
        speakmux metrics key --remove")]
    Key {
        /// Take the key back: only this computer is answered again
        #[arg(long)]
        remove: bool,
        #[command(flatten)]
        settings: Settings,
    },
}

impl MetricsCommand {
    fn run(self) -> ExitCode {
        match self {
            Self::Status { json, settings } => settings.read(|path| metrics::status(path, json)),
            Self::On { settings } => settings.read(|path| metrics::turn(path, true)),
            Self::Off { settings } => settings.read(|path| metrics::turn(path, false)),
            Self::Key { remove, settings } => settings.read(|path| metrics::key(path, remove)),
        }
    }
}

#[derive(Subcommand)]
enum KeyCommand {
    /// Make a key for an app and print it, once
    #[command(after_help = "Example:\n  \
        speakmux key create my-app")]
    Create {
        /// The name of the app
        name: String,
        #[command(flatten)]
        settings: Settings,
    },
    /// List the keys by name, with their last four characters
    #[command(after_help = "Examples:\n  \
        speakmux key list\n  \
        speakmux key list --json")]
    List {
        /// Print JSON, for a script
        #[arg(long)]
        json: bool,
        #[command(flatten)]
        settings: Settings,
    },
    /// Let an app call a provider's own API, or stop it
    ///
    /// It counts for each provider that has pass-through on: `speakmux
    /// provider passthrough`. Such calls have no limit and no known cost here.
    #[command(after_help = "Examples:\n  \
        speakmux key passthrough my-app on\n  \
        speakmux key passthrough my-app off")]
    Passthrough {
        /// The name of the app
        name: String,
        /// Whether it may
        #[arg(value_parser = ["on", "off"])]
        may: String,
        #[command(flatten)]
        settings: Settings,
    },
    /// Remove the key of an app, which is then refused
    #[command(after_help = "Example:\n  \
        speakmux key remove my-app")]
    Remove {
        /// The name of the app
        name: String,
        /// Do not ask first
        #[arg(long, short)]
        yes: bool,
        #[command(flatten)]
        settings: Settings,
    },
}

#[derive(Subcommand)]
enum AutostartCommand {
    /// Start the gateway in the background each time you sign in
    ///
    /// The settings file is checked first, as `start` checks it. A gateway
    /// that does not run now is not started. No administrator is needed: it
    /// is a systemd service of yours on Linux, a launchd agent on macOS, and
    /// an entry in your own list of startup apps on Windows.
    #[command(after_help = "Example:\n  \
        speakmux autostart on")]
    On {
        #[command(flatten)]
        settings: Settings,
    },
    /// Do not start the gateway when you sign in
    ///
    /// A gateway that runs goes on. On Linux with systemd, this also deletes
    /// the service file that `start` wrote, unless the gateway runs: to leave
    /// nothing behind, run `speakmux stop` first.
    #[command(after_help = "Example:\n  \
        speakmux autostart off")]
    Off {
        #[command(flatten)]
        settings: Settings,
    },
}

#[derive(Subcommand)]
enum AdminCommand {
    /// Set a new admin password, read from standard input
    ///
    /// The first line of standard input is the new password: 12 to 256
    /// characters, not one that people try first. Its hash is stored in
    /// the store of the configuration file (`[store] path`), and every
    /// session of the web page is signed out. Use it when the password is
    /// lost; a running gateway takes the new one at the next sign-in.
    #[command(after_help = "Examples:\n  \
        speakmux admin reset-password\n  \
        speakmux admin reset-password --config config.toml")]
    ResetPassword {
        #[command(flatten)]
        settings: Settings,
    },
}

/// Where a key comes from: the options `--key-env` and `--key-stdin`.
fn key_from(variable: Option<String>, piped: bool) -> provider::KeyFrom {
    match variable {
        Some(name) => provider::KeyFrom::Variable(name),
        None if piped => provider::KeyFrom::Piped,
        None => provider::KeyFrom::Asked,
    }
}

impl ProviderCommand {
    fn run(self) -> ExitCode {
        match self {
            Self::Add {
                kind,
                name,
                base_url,
                stt_models,
                tts_models,
                key_stdin,
                key_env,
                untested,
                proxy,
                settings,
            } => {
                let given = provider::Given {
                    kind,
                    name,
                    base_url,
                    stt_models,
                    tts_models,
                    key: key_from(key_env, key_stdin),
                    untested,
                    proxy,
                };
                settings.read(|path| provider::add(path, given))
            }
            Self::List { json, settings } => settings.read(|path| provider::list(path, json)),
            Self::Test { name, settings } => {
                settings.read(|path| provider::test(path, name.as_deref()))
            }
            Self::Remove {
                name,
                yes,
                settings,
            } => settings.read(|path| provider::remove(path, &name, yes)),
            Self::Passthrough {
                name,
                reach,
                settings,
            } => settings.read(|path| provider::passthrough(path, &name, &reach)),
            Self::ImportKeys { yes, settings } => {
                settings.read(|path| provider::import_keys(path, yes))
            }
        }
    }
}

fn main() -> ExitCode {
    let cli: Cli = match help::read(std::env::args_os().collect()) {
        Ok(cli) => cli,
        Err(code) => return code,
    };
    let Some(command) = cli.command else {
        return Settings { config: None }.read(status::first_look);
    };
    match command {
        Command::Setup {
            provider,
            key_stdin,
            key_env,
            untested,
            app,
            autostart,
            no_start,
            yes,
            settings,
        } => {
            let given = setup::Given {
                provider,
                key: key_from(key_env, key_stdin),
                untested,
                app,
                autostart,
                no_start,
                yes,
            };
            settings.read(|path| setup::run(path, given))
        }
        Command::CheckConfig { settings } => settings.read(check_config::run),
        Command::Start { settings } => settings.read(start::run),
        Command::Restart { settings } => settings.read(start::again),
        Command::Logs {
            settings,
            lines,
            follow,
        } => settings.read(|path| logs::run(path, lines, follow)),
        Command::Autostart(AutostartCommand::On { settings }) => settings.read(autostart::on),
        Command::Autostart(AutostartCommand::Off { settings }) => settings.read(autostart::off),
        Command::Models { json, settings } => settings.read(|path| tools::models(path, json)),
        Command::Voices {
            model,
            json,
            settings,
        } => settings.read(|path| tools::voices(path, model.as_deref(), json)),
        Command::Say {
            text,
            out,
            model,
            voice,
            language,
            settings,
        } => settings.read(|path| {
            let spoken = tools::Spoken {
                text: &text,
                out: &out,
                model: model.as_deref(),
                voice: voice.as_deref(),
                language: language.as_deref(),
            };
            tools::say(path, &spoken)
        }),
        Command::Transcribe {
            file,
            model,
            language,
            settings,
        } => settings
            .read(|path| tools::transcribe(path, &file, model.as_deref(), language.as_deref())),
        Command::Usage {
            days,
            json,
            settings,
        } => settings.read(|path| tools::usage(path, days, json)),
        Command::Provider(command) => command.run(),
        Command::Model(ModelCommand::List { json, settings }) => {
            settings.read(|path| local_models::list(path, json))
        }
        Command::Model(ModelCommand::Get {
            name,
            yes,
            settings,
        }) => settings.read(|path| local_models::get(path, name, yes)),
        Command::Model(ModelCommand::Remove {
            name,
            yes,
            settings,
        }) => settings.read(|path| local_models::remove(path, &name, yes)),
        Command::Voice(command) => command.run(),
        Command::Proxy(command) => command.run(),
        Command::Metrics(command) => command.run(),
        Command::Telemetry(command) => command.run(),
        Command::Key(KeyCommand::Create { name, settings }) => {
            settings.read(|path| keys::create(path, &name))
        }
        Command::Key(KeyCommand::List { json, settings }) => {
            settings.read(|path| keys::list(path, json))
        }
        Command::Key(KeyCommand::Passthrough {
            name,
            may,
            settings,
        }) => settings.read(|path| keys::passthrough(path, &name, may == "on")),
        Command::Key(KeyCommand::Remove {
            name,
            yes,
            settings,
        }) => settings.read(|path| keys::remove(path, &name, yes)),
        Command::Serve {
            settings,
            background,
        } => settings.read(|path| serve::run(path, background)),
        Command::Status { settings, json } => settings.read(|path| status::run(path, json)),
        Command::Stop { settings, force } => settings.read(|path| stop::run(path, force)),
        Command::Web { settings, print } => settings.read(|path| web::run(path, print)),
        #[cfg(feature = "local-speech")]
        Command::LocalWorker => local_models::work(),
        Command::Admin(AdminCommand::ResetPassword { settings }) => {
            settings.read(admin::reset_password)
        }
    }
}

#[cfg(test)]
#[path = "main_tests.rs"]
mod tests;
