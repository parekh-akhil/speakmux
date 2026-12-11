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

/// Every chunk of the WAV file `body` but `fmt ` and `data`, one after the
/// other, each with its id and its length. It is empty for a file that has
/// those two chunks only.
///
/// It is `None` when `body` is not a WAV file that can be read with
/// certainty: it does not start with `RIFF` and `WAVE`, a chunk is cut short,
/// or there is no `fmt ` chunk or no `data` chunk. The `data` chunk alone may
/// be shorter than its length says: Groq streams its answer and writes the
/// length as unknown, so the samples run to the end of the file.
pub(super) fn notes(body: &[u8]) -> Option<Vec<u8>> {
    if body.get(..4)? != RIFF || body.get(8..12)? != WAVE {
        return None;
    }
    let mut notes = Vec::new();
    let (mut described, mut sampled) = (false, false);
    let mut start = 12;
    while start < body.len() {
        let header = body.get(start..start + CHUNK_HEADER)?;
        let (id, length) = header.split_at(4);
        let length = usize::try_from(u32::from_le_bytes(length.try_into().ok()?)).ok()?;
        // A chunk of odd length is followed by one byte of padding.
        let end = (start + CHUNK_HEADER)
            .checked_add(length)?
            .checked_add(length % 2)?;
        if id == SAMPLES {
            sampled = true;
        } else if end > body.len() {
            return None;
        } else if id == FORMAT {
            described = true;
        } else {
            notes.extend_from_slice(&body[start..end]);
        }
        start = end;
    }
    (described && sampled).then_some(notes)
}

pub(super) mod tests {
    //! What [`notes`] finds in a WAV file, and a WAV file to test with.

    use super::notes;

    /// The length a streamed WAV file gives for itself and for its samples:
    /// not known.
    pub(in super::super) const STREAMED: Option<u32> = Some(u32::MAX);

    /// A WAV file with `chunks`. With `said` the file and its `data` chunk
    /// give that as their length, and otherwise the real one.
    pub(in super::super) fn wav(chunks: &[(&[u8; 4], &[u8])], said: Option<u32>) -> Vec<u8> {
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
