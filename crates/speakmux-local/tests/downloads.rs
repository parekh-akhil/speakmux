//! Downloads from a server on this computer that behaves, breaks off, sends
//! something else or sends an archive made to do harm.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::VecDeque;
use std::fs;
use std::io::Write as _;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bzip2::Compression;
use bzip2::write::BzEncoder;
use sha2::{Digest as _, Sha256};
use speakmux_core::speech::http_client;
use speakmux_local::downloads::{Catalogue, Downloads, Patience, Standing};
use speakmux_local::models::{Download, License, Model, ModelFile, Side, Source};
use speakmux_local::shelf::{Found, PARTIAL, Shelf};
use tar::{Builder, EntryType, Header};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::{TcpListener, TcpStream};

/// What the server does with one request.
#[derive(Clone, Copy)]
enum Turn {
    /// It sends what is asked for.
    Whole,
    /// It sends this many bytes of what it promised, and hangs up.
    Breaks(usize),
    /// It sends the whole file, whatever part was asked for.
    IgnoresRange,
    /// It answers with this status.
    Status(u16),
    /// It sends this many bytes and then nothing more.
    Hangs(usize),
    /// It sends another part than the one asked for.
    WrongPart,
    /// It says that another server has the file: the same one, by another
    /// name.
    Elsewhere,
}

struct Server {
    address: String,
    /// The `Range` of each request, in order.
    asked: Arc<Mutex<Vec<Option<String>>>>,
}

/// A server that sends `file`, one turn after the other and then as asked.
async fn server(file: Vec<u8>, turns: &[Turn]) -> Server {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let asked = Arc::new(Mutex::new(Vec::new()));
    let turns = Arc::new(Mutex::new(turns.iter().copied().collect::<VecDeque<_>>()));
    let (file, seen) = (Arc::new(file), Arc::clone(&asked));
    tokio::spawn(async move {
        loop {
            let (stream, _) = listener.accept().await.unwrap();
            let (file, seen, turns) = (Arc::clone(&file), Arc::clone(&seen), Arc::clone(&turns));
            tokio::spawn(async move {
                let _ = answer(stream, &file, &seen, &turns).await;
            });
        }
    });
    Server { address, asked }
}

async fn answer(
    mut stream: TcpStream,
    file: &[u8],
    seen: &Mutex<Vec<Option<String>>>,
    turns: &Mutex<VecDeque<Turn>>,
) -> std::io::Result<()> {
    let mut request = Vec::new();
    while !request.ends_with(b"\r\n\r\n") {
        request.push(stream.read_u8().await?);
    }
    let request = String::from_utf8(request).unwrap().to_ascii_lowercase();
    let range = request
        .lines()
        .find_map(|line| line.strip_prefix("range: "))
        .map(str::to_owned);
    seen.lock().unwrap().push(range.clone());
    let turn = turns.lock().unwrap().pop_front().unwrap_or(Turn::Whole);
    let from = range
        .as_deref()
        .and_then(|range| {
            range
                .strip_prefix("bytes=")?
                .strip_suffix('-')?
                .parse()
                .ok()
        })
        .unwrap_or(0);
    let (status, from, shown) = match turn {
        Turn::Status(status) => {
            let head =
                format!("HTTP/1.1 {status} no\r\ncontent-length: 0\r\nconnection: close\r\n\r\n");
            return stream.write_all(head.as_bytes()).await;
        }
        Turn::Elsewhere => {
            let port = stream.local_addr()?.port();
            let head = format!(
                "HTTP/1.1 302 Found\r\nlocation: http://localhost:{port}/there?token=zq\r\n\
                 content-length: 0\r\nconnection: close\r\n\r\n"
            );
            return stream.write_all(head.as_bytes()).await;
        }
        Turn::IgnoresRange => ("200 OK", 0, 0),
        Turn::WrongPart => ("206 Partial Content", from, from + 1),
        _ if range.is_some() => ("206 Partial Content", from, from),
        _ => ("200 OK", 0, 0),
    };
    let part = &file[from..];
    let head = format!(
        "HTTP/1.1 {status}\r\ncontent-length: {}\r\ncontent-range: bytes {shown}-{}/{}\r\n\
         connection: close\r\n\r\n",
        part.len(),
        file.len() - 1,
        file.len(),
    );
    stream.write_all(head.as_bytes()).await?;
    match turn {
        Turn::Breaks(sent) => stream.write_all(&part[..sent]).await?,
        Turn::Hangs(sent) => {
            stream.write_all(&part[..sent]).await?;
            stream.flush().await?;
            tokio::time::sleep(Duration::from_secs(600)).await;
        }
        _ => stream.write_all(part).await?,
    }
    stream.shutdown().await
}

/// The files the model of these tests keeps.
const FILES: &[ModelFile] = &[
    ModelFile {
        packed: "packed/model.int8.onnx",
        name: "model.onnx",
        bytes: 60_000,
    },
    ModelFile {
        packed: "packed/tokens.txt",
        name: "tokens.txt",
        bytes: 5,
    },
];

/// Bytes that bzip2 cannot make small.
fn noise(bytes: usize) -> Vec<u8> {
    let mut state = 1_u32;
    let next = || {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (state >> 24) as u8
    };
    std::iter::repeat_with(next).take(bytes).collect()
}

/// An archive with `entries`: the path, the kind and the content of each. A
/// path is written as it is, `..` included.
fn archive(entries: &[(&str, EntryType, &[u8])]) -> Vec<u8> {
    let mut tar = Builder::new(BzEncoder::new(Vec::new(), Compression::fast()));
    for (path, kind, content) in entries {
        let mut header = Header::new_ustar();
        header.as_mut_bytes()[..path.len()].copy_from_slice(path.as_bytes());
        header.set_entry_type(*kind);
        header.set_mode(0o644);
        header.set_size(content.len() as u64);
        if *kind == EntryType::Symlink {
            header.set_link_name("/etc/hostname").unwrap();
        }
        header.set_cksum();
        tar.append(&header, *content).unwrap();
    }
    tar.into_inner().unwrap().finish().unwrap()
}

/// The archive as it should be, with files nobody needs around the others.
fn good() -> Vec<u8> {
    let model = noise(60_000);
    archive(&[
        ("packed/model.onnx", EntryType::Regular, b"not this one"),
        ("packed/model.int8.onnx", EntryType::Regular, &model),
        ("packed/tokens.txt", EntryType::Regular, b"a b c"),
        ("packed/README.md", EntryType::Regular, b"read me"),
    ])
}

/// The download of `file` from `from`.
fn download(from: &'static str, file: &[u8]) -> Download {
    let sum = Sha256::digest(file);
    let sum: String = sum.iter().map(|byte| format!("{byte:02x}")).collect();
    Download {
        from,
        bytes: file.len() as u64,
        sha256: Box::leak(sum.into_boxed_str()),
    }
}

/// A model that comes as `packed`.
fn model(packed: &[u8]) -> &'static Model {
    Box::leak(Box::new(Model {
        name: "small",
        title: "A small model",
        side: Side::Stt,
        about: "For tests.",
        memory_bytes: None,
        license: License {
            name: "MIT",
            url: "https://example.com/",
            about: "Anything goes.",
        },
        source: Source::Archive(download("models/small.tar.bz2", packed)),
        files: FILES,
    }))
}

struct Set {
    downloads: Downloads,
    model: &'static Model,
    shelf: Shelf,
    server: Server,
    home: tempfile::TempDir,
}

/// A download of `wanted` from a server that sends `sent`.
async fn set(wanted: &[u8], sent: Vec<u8>, turns: &[Turn]) -> Set {
    let server = server(sent, turns).await;
    let model = model(wanted);
    let models = std::slice::from_ref(model);
    let home = tempfile::tempdir().unwrap();
    Set {
        downloads: Downloads::new(Catalogue {
            models,
            releases: server.address.clone().into(),
            patience: Patience {
                tries: 3,
                pause: Duration::from_millis(1),
                silence: Duration::from_millis(500),
            },
        }),
        model: &models[0],
        shelf: Shelf::new(home.path().join("models")),
        server,
        home,
    }
}

impl Set {
    fn start(&self) {
        self.downloads
            .start(&self.shelf, self.model, http_client().unwrap());
    }

    fn standing(&self) -> Standing {
        self.downloads.standing(&self.shelf, self.model)
    }

    /// Starts it, and says how it ended.
    async fn run(&self) -> Standing {
        self.start();
        self.until(|now| {
            !matches!(
                now,
                Standing::Waiting | Standing::Downloading { .. } | Standing::Unpacking
            )
        })
        .await
    }

    async fn until(&self, done: impl Fn(&Standing) -> bool) -> Standing {
        for _ in 0..2_000 {
            let now = self.standing();
            if done(&now) {
                return now;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        panic!("still {:?}", self.standing());
    }

    fn asked(&self) -> Vec<Option<String>> {
        self.server.asked.lock().unwrap().clone()
    }

    /// The names in the folder of downloads that are not done.
    fn left(&self) -> Vec<String> {
        names(&self.shelf.folder().join(PARTIAL))
    }

    /// The reason it failed.
    async fn fails(&self) -> String {
        match self.run().await {
            Standing::Failed { reason, .. } => reason,
            other => panic!("{other:?}"),
        }
    }
}

fn names(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(folder)
        .map(|found| {
            found
                .map(|entry| entry.unwrap().file_name().into_string().unwrap())
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

#[tokio::test]
async fn a_model_is_there_with_the_files_it_needs_and_no_others() {
    let set = set(&good(), good(), &[]).await;
    assert_eq!(set.standing(), Standing::Absent { begun: 0 });
    assert_eq!(set.run().await, Standing::Ready);
    let place = set.shelf.place(set.model);
    assert_eq!(names(&place), ["model.onnx", "tokens.txt"]);
    assert_eq!(fs::read(place.join("model.onnx")).unwrap(), noise(60_000));
    assert_eq!(fs::read(place.join("tokens.txt")).unwrap(), b"a b c");
    assert_eq!(set.left(), ["lock"]);
    // Another start has nothing to do.
    set.start();
    assert_eq!(set.standing(), Standing::Ready);
    assert_eq!(set.asked(), [None]);
}

#[tokio::test]
async fn a_download_that_breaks_off_goes_on_where_it_stopped() {
    let turns = [Turn::Breaks(10_000), Turn::Status(503), Turn::Breaks(5_000)];
    let set = set(&good(), good(), &turns).await;
    assert_eq!(set.run().await, Standing::Ready);
    let asked = set.asked();
    assert_eq!(asked[0], None);
    let from: Vec<u64> = asked[1..]
        .iter()
        .map(|range| {
            let range = range.as_deref().unwrap();
            let from = range.strip_prefix("bytes=").unwrap();
            from.strip_suffix('-').unwrap().parse().unwrap()
        })
        .collect();
    // What was sent just before the end may be lost with the connection.
    assert!(
        from[0] <= 10_000 && from[0] == from[1] && from[1] <= from[2],
        "{from:?}"
    );
}

#[tokio::test]
async fn a_redirect_to_another_server_is_followed_a_few_times() {
    let turns = [Turn::Elsewhere, Turn::Breaks(10_000), Turn::Elsewhere];
    let set = set(&good(), good(), &turns).await;
    assert_eq!(set.run().await, Standing::Ready);
    let asked = set.asked();
    assert_eq!(asked.len(), 4);
    // The part that is missing is asked for at both servers.
    assert!(asked[2].is_some() && asked[2] == asked[3], "{asked:?}");

    // One that never ends is given up.
    let turns = [Turn::Elsewhere; 200];
    let set = self::set(&good(), good(), &turns).await;
    let reason = set.fails().await;
    assert!(reason.starts_with("the download broke off"), "{reason}");
}

#[tokio::test]
async fn it_goes_on_in_another_program_too() {
    let packed = good();
    let set = set(&packed, packed.clone(), &[]).await;
    let begun = set.shelf.folder().join(PARTIAL);
    fs::create_dir_all(&begun).unwrap();
    let name = format!(
        "small-{}.tar.bz2",
        &set.model.source.downloads()[0].sha256[..16]
    );
    fs::write(begun.join(name), &packed[..20_000]).unwrap();
    assert_eq!(set.standing(), Standing::Absent { begun: 20_000 });
    assert_eq!(set.run().await, Standing::Ready);
    assert_eq!(set.asked(), [Some("bytes=20000-".to_owned())]);
}

#[tokio::test]
async fn a_server_that_sends_the_whole_file_again_is_understood() {
    let turns = [Turn::Breaks(10_000), Turn::IgnoresRange];
    let set = set(&good(), good(), &turns).await;
    assert_eq!(set.run().await, Standing::Ready);
}

#[tokio::test]
async fn a_server_that_goes_silent_is_asked_again() {
    let set = set(&good(), good(), &[Turn::Hangs(10_000)]).await;
    assert_eq!(set.run().await, Standing::Ready);
    assert_eq!(set.asked().len(), 2);
}

#[tokio::test]
async fn it_gives_up_after_some_tries_and_keeps_what_came() {
    let turns = [Turn::Breaks(10_000), Turn::Breaks(0), Turn::Breaks(0)];
    let set = set(&good(), good(), &turns).await;
    let ended = set.run().await;
    let Standing::Failed { reason, begun } = ended else {
        panic!("{ended:?}")
    };
    assert!(reason.starts_with("the download broke off: "), "{reason}");
    assert!(!reason.contains("127.0.0.1"), "{reason}");
    assert!(begun <= 10_000, "{begun}");
    assert_eq!(set.asked().len(), 3);
    // Asked again, it goes on.
    assert_eq!(set.run().await, Standing::Ready);
}

#[tokio::test]
async fn a_refusal_is_not_tried_again() {
    let set = set(&good(), good(), &[Turn::Status(404)]).await;
    assert_eq!(
        set.fails().await,
        "the server refused the download with status 404"
    );
    assert_eq!(set.asked().len(), 1);
}

#[tokio::test]
async fn another_part_than_the_one_asked_for_is_refused() {
    let turns = [Turn::Breaks(10_000), Turn::WrongPart];
    let set = set(&good(), good(), &turns).await;
    assert!(set.fails().await.contains("another part of the file"));
}

#[tokio::test]
async fn another_file_is_not_kept() {
    // Of the same size, longer and shorter than the one wanted.
    let mut other = good();
    other[30_000] ^= 1;
    let mut longer = other.clone();
    longer.extend_from_slice(&noise(200_000));
    for sent in [other, longer] {
        let set = set(&good(), sent, &[]).await;
        let reason = set.fails().await;
        assert!(
            reason.contains("is not the one speakmux expects"),
            "{reason}"
        );
        assert_eq!(set.left(), ["lock"]);
        assert_eq!(set.shelf.look(set.model), Found::Absent);
    }
    let set = set(&good(), good()[..20_000].to_vec(), &[]).await;
    assert!(set.fails().await.starts_with("the"));
    assert_eq!(set.shelf.look(set.model), Found::Absent);
}

#[tokio::test]
async fn an_archive_cannot_write_where_it_likes() {
    let model = noise(60_000);
    let packed = archive(&[
        ("../outside", EntryType::Regular, b"harm"),
        ("/tmp/speakmux-outside", EntryType::Regular, b"harm"),
        ("packed/../../outside", EntryType::Regular, b"harm"),
        ("packed/model.int8.onnx", EntryType::Regular, &model),
        ("packed/tokens.txt", EntryType::Regular, b"a b c"),
    ]);
    let set = set(&packed, packed.clone(), &[]).await;
    assert_eq!(set.run().await, Standing::Ready);
    assert_eq!(names(set.home.path()), ["models"]);
    assert_eq!(names(set.shelf.folder()), [PARTIAL, "small"]);
    assert!(!Path::new("/tmp/speakmux-outside").exists());
}

#[tokio::test]
async fn a_link_or_a_file_of_another_size_is_refused() {
    let model = noise(60_000);
    let entries: [(&str, EntryType, &[u8]); 2] = [
        ("packed/tokens.txt", EntryType::Symlink, b""),
        (
            "packed/tokens.txt",
            EntryType::Regular,
            b"longer than it should be",
        ),
    ];
    for tokens in entries {
        let packed = archive(&[
            ("packed/model.int8.onnx", EntryType::Regular, &model),
            tokens,
        ]);
        let set = set(&packed, packed.clone(), &[]).await;
        let reason = set.fails().await;
        assert!(
            reason.contains("`packed/tokens.txt` in it is not the file"),
            "{reason}"
        );
        assert_eq!(set.shelf.look(set.model), Found::Absent);
    }
}

#[tokio::test]
async fn an_archive_without_a_file_or_that_is_none_is_refused() {
    let model = noise(60_000);
    let packed = archive(&[("packed/model.int8.onnx", EntryType::Regular, &model)]);
    let without = set(&packed, packed.clone(), &[]).await;
    assert_eq!(
        without.fails().await,
        "the archive is of no use: it has no `packed/tokens.txt`"
    );
    let none = set(&noise(5_000), noise(5_000), &[]).await;
    assert!(none.fails().await.contains("it cannot be read"));
}

#[tokio::test]
async fn a_download_can_be_stopped_and_leaves_nothing() {
    let set = set(&good(), good(), &[Turn::Hangs(10_000)]).await;
    set.start();
    set.until(|now| matches!(now, Standing::Downloading { received } if *received > 0))
        .await;
    assert!(set.downloads.remove(&set.shelf, set.model).await.unwrap());
    assert_eq!(set.standing(), Standing::Absent { begun: 0 });
    assert_eq!(set.left(), ["lock"]);
    // And it can be had again.
    assert_eq!(set.run().await, Standing::Ready);
    assert!(set.downloads.remove(&set.shelf, set.model).await.unwrap());
    assert!(!set.downloads.remove(&set.shelf, set.model).await.unwrap());
    assert_eq!(set.shelf.look(set.model), Found::Absent);
}

#[tokio::test]
async fn a_program_that_ends_keeps_what_came() {
    let set = set(&good(), good(), &[Turn::Hangs(10_000)]).await;
    set.start();
    set.until(|now| matches!(now, Standing::Downloading { received } if *received > 0))
        .await;
    set.downloads.halt();
    let now = set
        .until(|now| matches!(now, Standing::Absent { .. }))
        .await;
    let Standing::Absent { begun } = now else {
        panic!("{now:?}")
    };
    assert!((1..=10_000).contains(&begun), "{begun}");
    assert_eq!(set.run().await, Standing::Ready);
    assert_eq!(set.asked()[1], Some(format!("bytes={begun}-")));
}

#[tokio::test]
async fn unpacking_can_be_stopped_too_and_nothing_is_fetched_again() {
    let (model, large) = (noise(60_000), noise(8_000_000));
    let packed = archive(&[
        ("packed/not-needed.onnx", EntryType::Regular, &large),
        ("packed/model.int8.onnx", EntryType::Regular, &model),
        ("packed/tokens.txt", EntryType::Regular, b"a b c"),
    ]);
    let set = set(&packed, packed.clone(), &[]).await;
    set.start();
    set.until(|now| *now == Standing::Unpacking).await;
    set.downloads.halt();
    let now = set.until(|now| *now != Standing::Unpacking).await;
    let begun = packed.len() as u64;
    assert_eq!(now, Standing::Absent { begun });
    assert_eq!(set.left().len(), 2, "{:?}", set.left());
    assert_eq!(set.run().await, Standing::Ready);
    assert_eq!(set.asked().len(), 1);
}

#[tokio::test]
async fn a_broken_model_is_seen_and_put_right() {
    let set = set(&good(), good(), &[]).await;
    assert_eq!(set.run().await, Standing::Ready);
    let tokens = set.shelf.place(set.model).join("tokens.txt");
    let mut file = fs::OpenOptions::new().append(true).open(&tokens).unwrap();
    file.write_all(b"more").unwrap();
    drop(file);
    assert_eq!(set.standing(), Standing::Broken);
    assert_eq!(set.run().await, Standing::Ready);
    assert_eq!(fs::read(&tokens).unwrap(), b"a b c");
}

#[tokio::test]
async fn two_programs_do_not_download_to_one_folder() {
    let set = set(&good(), good(), &[]).await;
    let partial = set.shelf.folder().join(PARTIAL);
    fs::create_dir_all(&partial).unwrap();
    let lock = fs::File::create(partial.join("lock")).unwrap();
    lock.lock().unwrap();
    assert_eq!(
        set.fails().await,
        "another speakmux downloads to the same folder now"
    );
    assert!(set.asked().is_empty());
    drop(lock);
    assert_eq!(set.run().await, Standing::Ready);
}

#[tokio::test]
async fn a_full_disk_is_told_before_anything_is_fetched() {
    let mut huge = *model(&good());
    huge.source = Source::Archive(Download {
        bytes: 1 << 60,
        ..download("models/small.tar.bz2", b"")
    });
    let huge = Box::leak(Box::new(huge));
    let mut set = set(&good(), good(), &[]).await;
    set.model = huge;
    let reason = set.fails().await;
    assert!(reason.starts_with("the disk has "), "{reason}");
    assert!(set.asked().is_empty());
}

#[tokio::test]
async fn one_waits_for_the_other() {
    let packed = good();
    let server = server(packed.clone(), &[Turn::Hangs(10_000)]).await;
    let first = *model(&packed);
    let models: &'static [Model] = Box::leak(Box::new([
        first,
        Model {
            name: "next",
            ..first
        },
    ]));
    let downloads = Downloads::new(Catalogue {
        models,
        releases: server.address.clone().into(),
        patience: Patience::default(),
    });
    let home = tempfile::tempdir().unwrap();
    let shelf = Shelf::new(home.path().to_owned());
    let client = http_client().unwrap();
    downloads.start(&shelf, &models[0], client.clone());
    let begun = |now: Standing| matches!(now, Standing::Downloading { received } if received > 0);
    while !begun(downloads.standing(&shelf, &models[0])) {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    downloads.start(&shelf, &models[1], client);
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(downloads.standing(&shelf, &models[1]), Standing::Waiting);
    // One that waits is stopped too.
    assert!(downloads.remove(&shelf, &models[1]).await.unwrap());
    downloads.start(&shelf, &models[1], http_client().unwrap());
    assert!(downloads.remove(&shelf, &models[0]).await.unwrap());
    while downloads.standing(&shelf, &models[1]) != Standing::Ready {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    assert_eq!(
        downloads.standing(&shelf, &models[0]),
        Standing::Absent { begun: 0 }
    );
}

/// A model whose files come one by one, each from an address of its own.
#[tokio::test]
async fn single_files_are_fetched_one_after_the_other_and_put_together() {
    let (large, small) = (noise(60_000), b"a b c".to_vec());
    let first = server(large.clone(), &[Turn::Elsewhere]).await;
    // The second file breaks off for good, once, and is another file later.
    let second = server(small.clone(), &[Turn::Status(404), Turn::Breaks(2)]).await;
    let leaked = |address: &str| &*Box::leak(format!("{address}/file").into_boxed_str());
    let downloads: &'static [Download] = Box::leak(Box::new([
        download(leaked(&first.address), &large),
        download(leaked(&second.address), &small),
    ]));
    let model: &'static Model = Box::leak(Box::new(Model {
        source: Source::Files(downloads),
        ..*model(b"")
    }));
    assert_eq!(model.download_bytes(), 60_005);
    let home = tempfile::tempdir().unwrap();
    let shelf = Shelf::new(home.path().to_owned());
    let downloads = Downloads::new(Catalogue {
        models: std::slice::from_ref(model),
        // Nothing comes from here.
        releases: "http://127.0.0.1:1".into(),
        patience: Patience {
            pause: Duration::from_millis(1),
            ..Patience::default()
        },
    });
    let run = async || {
        downloads.start(&shelf, model, http_client().unwrap());
        loop {
            match downloads.standing(&shelf, model) {
                Standing::Waiting | Standing::Downloading { .. } | Standing::Unpacking => {
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
                done => return done,
            }
        }
    };

    let reason = "the server refused the download with status 404".to_owned();
    let begun = 60_000;
    assert_eq!(run().await, Standing::Failed { reason, begun });
    assert_eq!(shelf.look(model), Found::Absent);

    // The next try keeps the first file and goes on.
    assert_eq!(run().await, Standing::Ready);
    assert_eq!(first.asked.lock().unwrap().len(), 2);
    let place = shelf.place(model);
    assert_eq!(fs::read(place.join("model.onnx")).unwrap(), large);
    assert_eq!(fs::read(place.join("tokens.txt")).unwrap(), small);
    assert_eq!(shelf.begun(model), 0);

    assert!(downloads.remove(&shelf, model).await.unwrap());
    assert_eq!(shelf.look(model), Found::Absent);
}
