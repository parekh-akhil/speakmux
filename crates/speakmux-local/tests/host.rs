//! The queue, the unloading and the failures of the processes that run the
//! models, with a stand-in for the process.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use speakmux_local::host::{Host, HostError, Process, Spoken, Start, Wanted};
use speakmux_local::wire::{Answer, Ask, Line, Why};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _, DuplexStream};

const KEEP: Duration = Duration::from_secs(600);

/// Starts tasks that speak as the process does. What they do depends on the
/// recording: `slow` takes a second, `end` ends the process, `odd` gets an
/// answer that is none, `no` a refusal, and all else is what was said.
#[derive(Clone, Default)]
struct StandIn {
    started: Arc<AtomicUsize>,
    running: Arc<AtomicUsize>,
    /// The most requests that were at work at once.
    busy: Arc<(AtomicUsize, AtomicUsize)>,
    asked: Arc<Mutex<Vec<Ask>>>,
}

impl StandIn {
    fn started(&self) -> usize {
        self.started.load(Ordering::SeqCst)
    }

    fn running(&self) -> usize {
        self.running.load(Ordering::SeqCst)
    }

    async fn serve(self, mut pipe: DuplexStream) {
        self.running.fetch_add(1, Ordering::SeqCst);
        while let Some((ask, body)) = question(&mut pipe).await {
            self.asked.lock().unwrap().push(ask.clone());
            let mut sound = Vec::new();
            let answer = match &ask {
                Ask::Open { folder, .. } if folder.ends_with("broken") => Answer::Failed {
                    why: Why::Model,
                    message: "the files are damaged".to_owned(),
                },
                Ask::Open { .. } => Answer::Open,
                Ask::Hear { language } => {
                    let (now, most) = &*self.busy;
                    most.fetch_max(now.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
                    if body == b"slow" {
                        tokio::time::sleep(Duration::from_secs(1)).await;
                    }
                    now.fetch_sub(1, Ordering::SeqCst);
                    match body.as_slice() {
                        b"end" => break,
                        b"odd" => Answer::Open,
                        b"no" => Answer::Failed {
                            why: Why::Format,
                            message: "not this one".to_owned(),
                        },
                        said => Answer::Heard {
                            text: String::from_utf8(said.to_vec()).unwrap(),
                            language: language.clone(),
                            seconds: 1.5,
                        },
                    }
                }
                Ask::Speak(line) => {
                    if line.text == "slow" {
                        tokio::time::sleep(Duration::from_secs(1)).await;
                    }
                    if line.text == "end" {
                        break;
                    }
                    sound = line.text.clone().into_bytes();
                    Answer::Spoken {
                        sample_rate: 44_100,
                    }
                }
            };
            let head = serde_json::to_vec(&answer).unwrap();
            let length = u32::try_from(head.len()).unwrap().to_le_bytes();
            let body = u32::try_from(sound.len()).unwrap().to_le_bytes();
            if pipe.write_all(&[length, body].concat()).await.is_err() {
                break;
            }
            let _ = pipe.write_all(&[head, sound].concat()).await;
        }
        self.running.fetch_sub(1, Ordering::SeqCst);
    }
}

async fn question(pipe: &mut DuplexStream) -> Option<(Ask, Vec<u8>)> {
    let head = pipe.read_u32_le().await.ok()?;
    let body = pipe.read_u32_le().await.ok()?;
    let mut bytes = vec![0; (head + body) as usize];
    pipe.read_exact(&mut bytes).await.ok()?;
    let body = bytes.split_off(head as usize);
    Some((serde_json::from_slice(&bytes).unwrap(), body))
}

impl Start for StandIn {
    fn start(&self) -> io::Result<Process> {
        self.started.fetch_add(1, Ordering::SeqCst);
        let (ours, theirs) = tokio::io::duplex(1 << 16);
        tokio::spawn(self.clone().serve(theirs));
        let (from, to) = tokio::io::split(ours);
        Ok(Process {
            to: Box::new(to),
            from: Box::new(from),
            child: None,
        })
    }
}

fn wanted(model: &str) -> Wanted {
    Wanted {
        model: model.to_owned(),
        folder: PathBuf::from("models").join(model),
        threads: 2,
    }
}

async fn say(host: &Host, model: &str, said: &str) -> Result<String, HostError> {
    let heard = host
        .hear(&wanted(model), KEEP, Some("hi"), said.to_owned().into())
        .await?;
    assert_eq!(
        (heard.language.as_deref(), heard.seconds),
        (Some("hi"), 1.5)
    );
    Ok(heard.text)
}

async fn speak(host: &Host, text: &str) -> Result<Spoken, HostError> {
    let line = Line {
        text: text.to_owned(),
        voice: 0,
        language: "hi".to_owned(),
        speed: 1.0,
    };
    host.speak(&wanted("v"), KEEP, line).await
}

/// Lets what is ready run.
async fn settle() {
    tokio::time::sleep(Duration::from_millis(1)).await;
}

#[tokio::test(start_paused = true)]
async fn a_model_is_opened_once_and_let_go_when_nobody_asks() {
    let program = StandIn::default();
    let host = Host::new(program.clone());

    assert_eq!(program.started(), 0);
    assert_eq!(say(&host, "a", "one").await.unwrap(), "one");
    tokio::time::sleep(KEEP / 2).await;
    assert_eq!(say(&host, "a", "two").await.unwrap(), "two");
    assert_eq!(say(&host, "b", "other").await.unwrap(), "other");
    assert_eq!(program.started(), 2);

    // Ten minutes after the last request, not after the first.
    tokio::time::sleep(KEEP - Duration::from_secs(1)).await;
    assert_eq!(program.running(), 2);
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(program.running(), 0);
    assert_eq!(say(&host, "a", "three").await.unwrap(), "three");
    assert_eq!(program.started(), 3);

    let open = Ask::Open {
        model: "a".to_owned(),
        folder: PathBuf::from("models").join("a"),
        threads: 2,
    };
    assert_eq!(program.asked.lock().unwrap()[0], open);
}

#[tokio::test(start_paused = true)]
async fn requests_for_one_model_wait_their_turn() {
    let program = StandIn::default();
    let host = Host::new(program.clone());
    let began = tokio::time::Instant::now();
    let (a, b, c) = tokio::join!(
        say(&host, "a", "slow"),
        say(&host, "a", "slow"),
        say(&host, "a", "slow")
    );
    assert!(a.is_ok() && b.is_ok() && c.is_ok());
    assert_eq!(began.elapsed().as_secs(), 3);
    assert_eq!(program.busy.1.load(Ordering::SeqCst), 1);
    assert_eq!(program.started(), 1);
}

#[tokio::test(start_paused = true)]
async fn a_process_that_ends_fails_one_request() {
    let program = StandIn::default();
    let host = Host::new(program.clone());
    say(&host, "a", "one").await.unwrap();
    for broken in ["end", "odd"] {
        let error = say(&host, "a", broken).await.unwrap_err();
        assert!(matches!(error, HostError::Ended), "{error:?}");
    }
    assert_eq!(say(&host, "a", "two").await.unwrap(), "two");
}

#[tokio::test(start_paused = true)]
async fn a_refusal_keeps_the_model_open() {
    let program = StandIn::default();
    let host = Host::new(program.clone());
    let error = say(&host, "a", "no").await.unwrap_err();
    assert_eq!(error.to_string(), "not this one");
    assert!(matches!(
        error,
        HostError::Failed {
            why: Why::Format,
            ..
        }
    ));
    say(&host, "a", "one").await.unwrap();
    assert_eq!(program.started(), 1);
}

#[tokio::test(start_paused = true)]
async fn a_model_that_cannot_be_opened_says_why() {
    let host = Host::new(StandIn::default());
    let error = say(&host, "broken", "one").await.unwrap_err();
    assert_eq!(error.to_string(), "the files are damaged");
}

#[tokio::test(start_paused = true)]
async fn a_request_nobody_waits_for_ends_its_process_and_not_the_next() {
    let program = StandIn::default();
    let host = Host::new(program.clone());
    let short = Duration::from_millis(100);
    let late = tokio::time::timeout(short, say(&host, "a", "slow")).await;
    assert!(late.is_err());
    // The next one starts at once and does not get the answer of the last.
    let began = tokio::time::Instant::now();
    assert_eq!(say(&host, "a", "one").await.unwrap(), "one");
    assert!(began.elapsed() < short);
    assert_eq!(program.started(), 2);
}

#[tokio::test(start_paused = true)]
async fn a_text_comes_back_as_sound() {
    let host = Host::new(StandIn::default());
    let spoken = speak(&host, "one").await.unwrap();
    assert_eq!(&spoken.pcm[..], b"one");
    assert_eq!(spoken.sample_rate, 44_100);
    let ended = speak(&host, "end").await.unwrap_err();
    assert!(matches!(ended, HostError::Ended), "{ended:?}");
    assert!(speak(&host, "two").await.is_ok());
}

/// A listener who stops in the middle does not cost the next one the time to
/// load the model.
#[tokio::test(start_paused = true)]
async fn a_text_nobody_waits_for_is_spoken_and_keeps_the_model() {
    let program = StandIn::default();
    let host = Host::new(program.clone());
    let short = Duration::from_millis(100);
    let one = tokio::time::timeout(short, speak(&host, "slow"));
    // The second gives up while it waits for its turn, so it is never asked.
    let two = tokio::time::timeout(short, speak(&host, "two"));
    let (one, two) = tokio::join!(one, two);
    assert!(one.is_err() && two.is_err());
    assert_eq!(&speak(&host, "three").await.unwrap().pcm[..], b"three");
    assert_eq!(program.started(), 1);
    let asked = program.asked.lock().unwrap().clone();
    let texts = asked.iter().filter_map(|ask| match ask {
        Ask::Speak(line) => Some(line.text.as_str()),
        _ => None,
    });
    assert_eq!(texts.collect::<Vec<_>>(), ["slow", "three"]);
}

#[test]
fn what_is_said_is_in_no_debug_output() {
    let line = Line {
        text: "secret".to_owned(),
        voice: 3,
        language: "hi".to_owned(),
        speed: 1.0,
    };
    let shown = format!("{:?}", Ask::Speak(line));
    assert!(
        !shown.contains("secret") && shown.contains("6 bytes"),
        "{shown}"
    );
}

#[tokio::test(start_paused = true)]
async fn another_setting_opens_the_model_again() {
    let program = StandIn::default();
    let host = Host::new(program.clone());
    say(&host, "a", "one").await.unwrap();
    let more = Wanted {
        threads: 4,
        ..wanted("a")
    };
    host.hear(&more, KEEP, None, "two".into()).await.unwrap();
    settle().await;
    assert_eq!((program.started(), program.running()), (2, 1));
    host.let_go("a").await;
    settle().await;
    assert_eq!(program.running(), 0);
}

#[tokio::test]
async fn a_program_that_is_not_there_is_told() {
    let host = Host::new(speakmux_local::host::Program {
        path: PathBuf::from("/no/such/program"),
        args: Vec::new(),
    });
    let error = say(&host, "a", "one").await.unwrap_err();
    assert!(matches!(error, HostError::NotStarted(_)), "{error:?}");
}
