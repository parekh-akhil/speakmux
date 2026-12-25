//! Reading a recording: WAV, MP3, FLAC or Ogg Vorbis to samples of one channel
//! at the rate the models take, and cutting a long one where it is quietest.
//! Also the other way: the sound a model made, without its silent ends.

use std::io::Cursor;
use std::ops::Range;

use speakmux_core::speech::Resampler;
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use thiserror::Error;

/// The samples a second the models take.
pub const SAMPLE_RATE: u32 = 16_000;

/// The longest recording that is read, in seconds: two hours. A small file can
/// hold days of silence.
pub const LONGEST_SECONDS: u32 = 7_200;

/// How much of a recording is weighed at a time to find a quiet moment: a
/// fifth of a second, longer than the gap inside most words.
const MOMENT: usize = SAMPLE_RATE as usize / 5;

/// How far apart the moments are that are weighed.
const STEP: usize = MOMENT / 8;

/// The loudness below which there is no speech, as the root of the mean
/// square of samples between -1 and 1: about -60 dB.
const SILENCE: f32 = 0.001;

/// The loudness from which a moment of the speech of a model counts as speech:
/// about -50 dB.
const HEARD: f32 = 0.003;

/// The silence that stays before the speech of a model, in thousandths of a
/// second.
const LEAD: u32 = 100;

/// The silence that stays after it, which is the pause before the next
/// sentence.
const REST: u32 = 300;

/// Why a recording could not be read. No message holds anything of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum ClipError {
    /// It is none of the formats.
    #[error(
        "a model on this computer reads WAV, MP3, FLAC and Ogg Vorbis, and this is none of them"
    )]
    Format,
    /// It is one of them and cannot be read.
    #[error("the recording is damaged")]
    Damaged,
    /// It is longer than it may be.
    #[error("the recording is too long for a model on this computer")]
    TooLong,
}

/// The samples of `file`, between -1 and 1, one channel at [`SAMPLE_RATE`].
/// The channels are mixed into one. It may be `longest` seconds long.
///
/// # Errors
///
/// [`ClipError`].
pub fn read(file: Vec<u8>, longest: u32) -> Result<Vec<f32>, ClipError> {
    let source = MediaSourceStream::new(Box::new(Cursor::new(file)), Default::default());
    let mut format = symphonia::default::get_probe()
        .probe(
            &Hint::new(),
            source,
            FormatOptions::default(),
            MetadataOptions::default(),
        )
        .map_err(|_| ClipError::Format)?;
    let track = format
        .default_track(TrackType::Audio)
        .ok_or(ClipError::Format)?;
    let id = track.id;
    let codec = track.codec_params.as_ref().and_then(|codec| codec.audio());
    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(
            codec.ok_or(ClipError::Format)?,
            &AudioDecoderOptions::default(),
        )
        .map_err(|_| ClipError::Format)?;

    let mut rate = Rate::default();
    let mut interleaved: Vec<f32> = Vec::new();
    loop {
        let packet = match format.next_packet() {
            Ok(Some(packet)) => packet,
            // Many recordings end in the middle of a packet; what came before
            // counts. So does the first of several streams in one file.
            Ok(None) | Err(Error::IoError(_) | Error::ResetRequired) => break,
            Err(_) => return Err(ClipError::Damaged),
        };
        if packet.track_id != id {
            continue;
        }
        let decoded = match decoder.decode(&packet) {
            Ok(decoded) => decoded,
            // One packet that cannot be read is passed over.
            Err(Error::DecodeError(_) | Error::IoError(_)) => continue,
            Err(_) => return Err(ClipError::Damaged),
        };
        let channels = decoded.spec().channels().count();
        interleaved.resize(decoded.samples_interleaved(), 0.0);
        decoded.copy_to_slice_interleaved(&mut interleaved);
        rate.take(&interleaved, channels, decoded.spec().rate())?;
        if rate.samples.len() > longest as usize * SAMPLE_RATE as usize {
            return Err(ClipError::TooLong);
        }
    }
    let samples = rate.end();
    if samples.is_empty() {
        return Err(ClipError::Damaged);
    }
    Ok(samples)
}

/// Mixes channels into one and brings them to [`SAMPLE_RATE`].
#[derive(Default)]
struct Rate {
    /// The rate that comes in, and what changes it when it has to be.
    from: Option<(u32, Option<Resampler>)>,
    samples: Vec<f32>,
}

impl Rate {
    fn take(&mut self, interleaved: &[f32], channels: usize, rate: u32) -> Result<(), ClipError> {
        if channels == 0 || rate == 0 {
            return Err(ClipError::Damaged);
        }
        if self.from.as_ref().is_none_or(|(from, _)| *from != rate) {
            self.flush();
            self.from = Some((rate, Resampler::new(rate, SAMPLE_RATE)));
        }
        let share = 1.0 / channels as f32;
        let mixed = interleaved
            .chunks(channels)
            .map(|frame| frame.iter().sum::<f32>() * share);
        match &mut self.from {
            Some((_, Some(resampler))) => {
                let pcm: Vec<u8> = mixed
                    .flat_map(|sample| whole(sample).to_le_bytes())
                    .collect();
                let changed = resampler.push(&pcm);
                self.samples.extend(floats(&changed));
            }
            _ => self.samples.extend(mixed),
        }
        Ok(())
    }

    /// Adds what the change of the rate still holds back.
    fn flush(&mut self) {
        if let Some((_, Some(resampler))) = &mut self.from {
            let rest = resampler.end();
            self.samples.extend(floats(&rest));
        }
    }

    fn end(mut self) -> Vec<f32> {
        self.flush();
        self.samples
    }
}

/// `samples`, which are between -1 and 1, as signed 16-bit numbers, the smaller
/// byte first.
#[must_use]
pub fn pcm(samples: &[f32]) -> Vec<u8> {
    let bytes = samples.iter().map(|&sample| whole(sample).to_le_bytes());
    bytes.flatten().collect()
}

/// The part of `samples`, `rate` to a second, that is not the silence before
/// and after the speech, but for a tenth of a second before and three tenths
/// after it. A model makes half a second and more at both ends, which would
/// delay the first word and part sentences by more than a second.
#[must_use]
pub fn without_silent_ends(samples: &[f32], rate: u32) -> &[f32] {
    let part = |millis: u32| (u64::from(rate) * u64::from(millis) / 1_000) as usize;
    let moment = part(10).max(1);
    let heard = |moment: &[f32]| loudness(moment) > HEARD;
    let mut moments = samples.chunks(moment);
    let Some(first) = moments.position(heard) else {
        return samples;
    };
    let last = samples.chunks(moment).rposition(heard).unwrap_or(first);
    let start = (first * moment).saturating_sub(part(LEAD));
    let end = ((last + 1) * moment + part(REST)).min(samples.len());
    &samples[start..end]
}

/// `sample` as a whole number of 16 bits.
// `as` holds a value outside the range to its ends.
#[allow(clippy::cast_possible_truncation)]
fn whole(sample: f32) -> i16 {
    (sample * 32_768.0).round() as i16
}

fn floats(pcm: &[u8]) -> impl Iterator<Item = f32> {
    let samples = pcm.as_chunks::<2>().0.iter();
    samples.map(|&sample| f32::from(i16::from_le_bytes(sample)) / 32_768.0)
}

/// The parts of `samples` to give to a model that reads `longest` samples at
/// a time: the whole, or pieces cut at the quietest moment of the second half
/// of what fits. A piece without any speech is left out, because a model
/// writes words for silence too.
#[must_use]
pub fn pieces(samples: &[f32], longest: usize) -> Vec<Range<usize>> {
    let longest = longest.max(2 * MOMENT);
    let mut found = Vec::new();
    let mut start = 0;
    while start < samples.len() {
        let rest = &samples[start..];
        let end = if rest.len() <= longest {
            samples.len()
        } else {
            start + quietest(rest, longest / 2..longest)
        };
        if is_heard(&samples[start..end]) {
            found.push(start..end);
        }
        start = end;
    }
    found
}

/// The middle of the quietest moment of `samples` that lies in `within`.
fn quietest(samples: &[f32], within: Range<usize>) -> usize {
    let moments = (within.start..=within.end - MOMENT).step_by(STEP);
    let quietest = moments.min_by(|&a, &b| {
        let of = |at: usize| loudness(&samples[at..at + MOMENT]);
        of(a).total_cmp(&of(b))
    });
    quietest.map_or(within.end, |at| at + MOMENT / 2)
}

/// Whether there is a moment in `samples` that is not silent.
fn is_heard(samples: &[f32]) -> bool {
    samples
        .chunks(MOMENT)
        .any(|moment| loudness(moment) > SILENCE)
}

/// The root of the mean square of `samples`.
// A moment has a few thousand samples, which convert exactly.
#[allow(clippy::cast_precision_loss)]
fn loudness(samples: &[f32]) -> f32 {
    let sum: f32 = samples.iter().map(|sample| sample * sample).sum();
    (sum / samples.len().max(1) as f32).sqrt()
}
