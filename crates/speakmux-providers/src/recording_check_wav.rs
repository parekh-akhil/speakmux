//! Finds the part of a WAV file that may hold text.
//!
//! A WAV file is a row of chunks. `fmt ` holds the numbers that describe the
//! audio and `data` holds the samples; neither is text, and any bytes may
//! occur in them by chance. Every other chunk is a note about the file, such
//! as the name of the encoder, and is where an id could be written.

/// What a WAV file starts with, before its length.
const RIFF: &[u8] = b"RIFF";

/// What follows the length, before the first chunk.
const WAVE: &[u8] = b"WAVE";

/// The chunk that describes the audio.
const FORMAT: &[u8] = b"fmt ";

/// The chunk that holds the samples.
const SAMPLES: &[u8] = b"data";

/// How long the id and the length of a chunk are together.
const CHUNK_HEADER: usize = 8;

/// The longest `fmt ` chunk there is: the extensible form of the format. A
/// longer one could hold text, and the chunk is not searched.
const LONGEST_FORMAT: u32 = 40;

/// What a streamed file gives as the length of its samples, when it is not
/// known: `0xFFFFFFFF`, as Groq writes it, and `0x7FFF0000`, as Deepgram
/// writes it (read from a live answer on 2026-12-20, whose `RIFF` length is
/// `0x7FFF0024`).
const UNKNOWN_LENGTHS: [u32; 2] = [u32::MAX, 0x7FFF_0000];

/// Every chunk of the WAV file `body` but `fmt ` and `data`, one after the
/// other, each with its id and its length. It is empty for a file that has
/// those two chunks only.
///
/// It is `None` when `body` is not a WAV file that can be read with
/// certainty: it does not start with `RIFF` and `WAVE`, a chunk is cut short
/// or says it is longer than the file, the `fmt ` chunk is longer than 40
/// bytes, or there is no `fmt ` chunk or no `data` chunk.
///
/// Two lengths are not held to the file: a `data` chunk whose length is
/// `0xFFFFFFFF` or `0x7FFF0000`. A provider that streams its answer, as Groq
/// and Deepgram do, writes the length as unknown in one of these two ways, so
/// the samples run to the end of the file. Any other length that passes the
/// end of the file is not an unknown length, and the file is not read.
pub(crate) fn notes(body: &[u8]) -> Option<Vec<u8>> {
    if body.get(..4)? != RIFF || body.get(8..12)? != WAVE {
        return None;
    }
    let mut notes = Vec::new();
    let (mut described, mut sampled) = (false, false);
    let mut start = 12;
    while start < body.len() {
        let header = body.get(start..start + CHUNK_HEADER)?;
        let (id, length) = header.split_at(4);
        let length = u32::from_le_bytes(length.try_into().ok()?);
        if id == SAMPLES && UNKNOWN_LENGTHS.contains(&length) {
            sampled = true;
            break;
        }
        if id == FORMAT && length > LONGEST_FORMAT {
            return None;
        }
        let length = usize::try_from(length).ok()?;
        // A chunk of odd length is followed by one byte of padding.
        let end = (start + CHUNK_HEADER)
            .checked_add(length)?
            .checked_add(length % 2)?;
        if end > body.len() {
            return None;
        }
        if id == SAMPLES {
            sampled = true;
        } else if id == FORMAT {
            described = true;
        } else {
            notes.extend_from_slice(&body[start..end]);
        }
        start = end;
    }
    (described && sampled).then_some(notes)
}

pub(crate) mod tests {
    //! What [`notes`] finds in a WAV file, and a WAV file to test with.

    use super::notes;

    /// The length a streamed WAV file gives for itself and for its samples:
    /// not known.
    pub(crate) const STREAMED: Option<u32> = Some(u32::MAX);

    /// A WAV file with `chunks`. With `said` the file and its `data` chunk
    /// give that as their length, and otherwise the real one.
    pub(crate) fn wav(chunks: &[(&[u8; 4], &[u8])], said: Option<u32>) -> Vec<u8> {
        let mut rest = b"WAVE".to_vec();
        for (id, content) in chunks {
            let real = u32::try_from(content.len()).unwrap();
            let length = said.filter(|_| *id == b"data").unwrap_or(real);
            rest.extend_from_slice(*id);
            rest.extend_from_slice(&length.to_le_bytes());
            rest.extend_from_slice(content);
            rest.extend(vec![0; content.len() % 2]);
        }
        let length = said.unwrap_or(u32::try_from(rest.len()).unwrap());
        [b"RIFF".as_slice(), &length.to_le_bytes(), &rest].concat()
    }

    const FORMAT: (&[u8; 4], &[u8]) = (b"fmt ", &[1, 0, 1, 0, 0xc0, 0x5d, 0, 0]);

    #[test]
    fn a_file_with_a_format_and_samples_only_has_no_notes() {
        for said in [None, STREAMED] {
            let file = wav(&[FORMAT, (b"data", b"req_ org_ @")], said);

            assert_eq!(notes(&file), Some(Vec::new()), "{said:?}");
        }
    }

    #[test]
    fn every_other_chunk_is_a_note_wherever_it_stands() {
        let chunks: [(&[u8; 4], &[u8]); 5] = [
            (b"JUNK", b"one"),
            FORMAT,
            (b"LIST", b"INFOtwo."),
            (b"data", &[7, 7, 7]),
            (b"id3 ", b"three"),
        ];

        let found = notes(&wav(&chunks, None)).unwrap();

        assert_eq!(
            found,
            b"JUNK\x03\x00\x00\x00one\x00LIST\x08\x00\x00\x00INFOtwo.id3 \x05\x00\x00\x00three\x00"
        );
    }

    #[test]
    fn streamed_samples_run_to_the_end_of_the_file() {
        let chunks: [(&[u8; 4], &[u8]); 3] = [
            FORMAT,
            (b"LIST", b"INFO"),
            (b"data", b"LIST\x02\x00\x00\x00ab"),
        ];

        let found = notes(&wav(&chunks, STREAMED)).unwrap();

        assert_eq!(found, b"LIST\x04\x00\x00\x00INFO");
    }

    /// The first 48 bytes of a WAV file Deepgram streamed on 2026-12-20, for
    /// `encoding=linear16&container=wav`: its own `RIFF` and `data` lengths,
    /// 16-bit mono at 24000 Hz, then the start of the samples.
    const DEEPGRAM_START: [u8; 48] = [
        0x52, 0x49, 0x46, 0x46, 0x24, 0x00, 0xff, 0x7f, 0x57, 0x41, 0x56, 0x45, 0x66, 0x6d, 0x74,
        0x20, 0x10, 0x00, 0x00, 0x00, 0x01, 0x00, 0x01, 0x00, 0xc0, 0x5d, 0x00, 0x00, 0x80, 0xbb,
        0x00, 0x00, 0x02, 0x00, 0x10, 0x00, 0x64, 0x61, 0x74, 0x61, 0x00, 0x00, 0xff, 0x7f, 0xa1,
        0xff, 0xa1, 0xff,
    ];

    #[test]
    fn deepgram_streamed_samples_run_to_the_end_of_the_file() {
        let mut file = DEEPGRAM_START.to_vec();
        file.extend_from_slice(&[0x9f, 0xff, 0xa0, 0xff]);

        assert_eq!(notes(&file), Some(Vec::new()));
        assert_eq!(notes(&DEEPGRAM_START), Some(Vec::new()));
    }

    #[test]
    fn a_format_chunk_longer_than_40_bytes_has_no_answer() {
        let samples: (&[u8; 4], &[u8]) = (b"data", &[1, 2]);
        let longest = [b' '; 40];
        let hidden = b"an id that would not be searched: req_9z9!";

        assert_eq!(hidden.len(), 42);
        for said in [None, STREAMED] {
            let allowed = wav(&[(b"fmt ", &longest), samples], said);
            let one_more = wav(&[(b"fmt ", &[b' '; 41]), samples], said);
            let text = wav(&[(b"fmt ", hidden), samples], said);

            assert_eq!(notes(&allowed), Some(Vec::new()), "{said:?}");
            assert_eq!(notes(&one_more), None, "{said:?}");
            assert_eq!(notes(&text), None, "{said:?}");
        }
    }

    #[test]
    fn samples_said_to_be_longer_than_the_file_have_no_answer() {
        let chunks: [(&[u8; 4], &[u8]); 2] = [FORMAT, (b"data", &[1, 2, 3, 4])];

        for said in [5, 6, 1_000, 0x7FFE_FFFF, 0x7FFF_0001, u32::MAX - 1] {
            assert_eq!(notes(&wav(&chunks, Some(said))), None, "{said}");
        }
        for said in [None, Some(4), STREAMED] {
            assert_eq!(notes(&wav(&chunks, said)), Some(Vec::new()), "{said:?}");
        }
    }

    #[test]
    fn a_file_that_cannot_be_read_with_certainty_has_no_answer() {
        let whole = wav(&[FORMAT, (b"LIST", b"INFO"), (b"data", &[1, 2])], None);
        let no_format = wav(&[(b"LIST", b"INFO"), (b"data", &[1, 2])], None);
        let no_samples = wav(&[FORMAT, (b"LIST", b"INFO")], None);
        let long_note = [&whole[..28], b"LIST\xff\xff\xff\xffINFO".as_slice()].concat();
        let not_wave = [b"RIFF\x04\x00\x00\x00AVI ".as_slice(), &whole[12..]].concat();
        let cut_header = &whole[..whole.len() - 13];

        for (what, file) in [
            ("empty", b"".as_slice()),
            ("text", b"an error page, not audio"),
            ("the start only", &whole[..12]),
            ("no format", &no_format),
            ("no samples", &no_samples),
            ("a note longer than the file", &long_note),
            ("another kind of RIFF file", &not_wave),
            ("a chunk header cut short", cut_header),
        ] {
            assert_eq!(notes(file), None, "{what}");
        }
        assert!(notes(&whole).is_some());
    }
}
