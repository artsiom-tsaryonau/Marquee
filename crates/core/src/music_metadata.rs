//! Bounded header/container inspection; this never decodes or transcodes audio.
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use symphonia::core::{
    formats::FormatOptions,
    io::{MediaSource, MediaSourceStream},
    meta::{Limit, MetadataOptions, StandardTagKey, Value},
    probe::{Hint, ProbeResult},
    units::TimeBase,
};

struct ProbeFile {
    file: File,
    remaining: usize,
    seeks: usize,
}
impl Read for ProbeFile {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if self.remaining == 0 {
            return Err(io::Error::other("Audio metadata read limit"));
        }
        let limit = buffer.len().min(self.remaining);
        let count = self.file.read(&mut buffer[..limit])?;
        self.remaining -= count;
        Ok(count)
    }
}
impl Seek for ProbeFile {
    fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
        if self.seeks == 0 {
            return Err(io::Error::other("Audio metadata seek limit"));
        }
        self.seeks -= 1;
        self.file.seek(position)
    }
}
impl MediaSource for ProbeFile {
    fn is_seekable(&self) -> bool {
        true
    }
    fn byte_len(&self) -> Option<u64> {
        self.file.metadata().ok().map(|m| m.len())
    }
}

pub(crate) fn duration(file: File, extension: &str) -> Option<f64> {
    length(&probe(file, extension, 0)?)
}

fn length(probe: &ProbeResult) -> Option<f64> {
    let parameters = &probe.format.default_track()?.codec_params;
    let frames = parameters.n_frames?;
    let base = parameters.time_base.or_else(|| {
        parameters
            .sample_rate
            .filter(|rate| *rate > 0)
            .map(|rate| TimeBase::new(1, rate))
    })?;
    let time = base.calc_time(frames);
    let seconds = time.seconds as f64 + time.frac;
    (seconds.is_finite() && seconds > 0.0 && seconds <= 7.0 * 24.0 * 3600.0).then_some(seconds)
}

pub(crate) fn artwork(file: File, extension: &str) -> Option<Vec<u8>> {
    let mut probe = probe(file, extension, 2 * 1024 * 1024)?;
    let choose = |revision: &symphonia::core::meta::MetadataRevision| {
        revision
            .visuals()
            .iter()
            .filter(|v| v.data.len() <= 2 * 1024 * 1024)
            .min_by_key(|v| v.usage != Some(symphonia::core::meta::StandardVisualKey::FrontCover))
            .map(|v| v.data.to_vec())
    };
    if let Some(metadata) = probe.metadata.get() {
        if let Some(bytes) = metadata.current().and_then(choose) {
            return Some(bytes);
        }
    }
    probe.format.metadata().current().and_then(choose)
}

pub(crate) fn title(file: File, extension: &str) -> Option<String> {
    let mut probe = probe(file, extension, 0)?;
    let choose = |revision: &symphonia::core::meta::MetadataRevision| {
        revision.tags().iter().find_map(|tag| {
            if tag.std_key != Some(StandardTagKey::TrackTitle) {
                return None;
            }
            let Value::String(value) = &tag.value else {
                return None;
            };
            let value: String = value
                .chars()
                .filter(|c| !c.is_control())
                .take(300)
                .collect();
            let value = value.trim();
            (!value.is_empty()).then(|| value.to_owned())
        })
    };
    if let Some(metadata) = probe.metadata.get() {
        if let Some(title) = metadata.current().and_then(choose) {
            return Some(title);
        }
    }
    probe.format.metadata().current().and_then(choose)
}

/// What a song says about itself.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Tags {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album_artist: Option<String>,
    pub album: Option<String>,
    pub track: u32,
    pub disc: u32,
    pub duration: Option<f64>,
}

/// Text as it was meant: without control characters, and with Cyrillic that an old
/// program saved in Windows' own code page under a Western label ("Êèíî").
fn readable(value: &str) -> Option<String> {
    let letters = || value.chars().filter(|c| c.is_alphabetic());
    let high = letters().filter(|c| ('À'..='ÿ').contains(c)).count();
    let cyrillic = high >= 3
        && high * 3 >= letters().count() * 2
        && value.chars().all(|c| u32::from(c) <= 0xff);
    let value: String = value
        .chars()
        .filter(|c| !c.is_control())
        .map(|c| match u32::from(c) {
            code @ 0xc0..=0xff if cyrillic => char::from_u32(0x410 + code - 0xc0).unwrap_or(c),
            0xa8 if cyrillic => 'Ё',
            0xb8 if cyrillic => 'ё',
            _ => c,
        })
        .take(300)
        .collect();
    let value = value.trim();
    (!value.is_empty()).then(|| value.to_owned())
}

/// `3`, `03/12`.
fn number(value: &str) -> u32 {
    let digits = value.trim().split('/').next().unwrap_or_default();
    digits.trim().parse().unwrap_or(0).min(999)
}

impl Tags {
    fn set(&mut self, key: &str, value: &str) {
        match key {
            "title" => self.title = readable(value),
            "artist" => self.artist = readable(value),
            "album_artist" => self.album_artist = readable(value),
            "album" => self.album = readable(value),
            "track" => self.track = number(value),
            "disc" => self.disc = number(value),
            _ => {}
        }
    }
}

/// Reads one song's header once for everything a list needs.
pub(crate) fn tags(path: &std::path::Path) -> Option<Tags> {
    let extension = path.extension()?.to_str()?.to_ascii_lowercase();
    let mut probe = probe(File::open(path).ok()?, &extension, 0)?;
    let mut tags = Tags::default();
    let mut read = |revision: &symphonia::core::meta::MetadataRevision| {
        for tag in revision.tags() {
            let key = match tag.std_key {
                Some(StandardTagKey::TrackTitle) => "title",
                Some(StandardTagKey::Artist) => "artist",
                Some(StandardTagKey::AlbumArtist) => "album_artist",
                Some(StandardTagKey::Album) => "album",
                Some(StandardTagKey::TrackNumber) => "track",
                Some(StandardTagKey::DiscNumber) => "disc",
                _ => continue,
            };
            tags.set(key, &tag.value.to_string());
        }
    };
    if let Some(metadata) = probe.metadata.get() {
        if let Some(revision) = metadata.current() {
            read(revision);
        }
    }
    if let Some(revision) = probe.format.metadata().current() {
        read(revision);
    }
    tags.duration = length(&probe);
    Some(tags)
}

/// The same from ffprobe, for the formats the reader above does not know.
pub(crate) fn probe_tags(ffprobe: &std::path::Path, path: &std::path::Path) -> Option<Tags> {
    let mut read = marquee_platform::Limited::new(ffprobe, 20);
    read.command()
        .args(["-v", "error", "-protocol_whitelist", "file"])
        .args(["-select_streams", "a:0"])
        .args([
            "-show_entries",
            "format=duration:format_tags:stream=codec_type:stream_tags",
        ])
        .args(["-of", "json", "-i"])
        .arg(crate::films::input(path));
    let value: serde_json::Value = serde_json::from_slice(&read.output().ok()?.stdout).ok()?;
    // Without sound it is not a song, whatever its name says.
    let stream = value["streams"].as_array()?.first()?;
    let mut tags = Tags::default();
    for source in [&stream["tags"], &value["format"]["tags"]] {
        for (key, value) in source.as_object().into_iter().flatten() {
            if let Some(value) = value.as_str() {
                tags.set(&key.to_ascii_lowercase(), value);
            }
        }
    }
    tags.duration = value["format"]["duration"]
        .as_str()
        .and_then(|d| d.parse().ok())
        .filter(|d: &f64| d.is_finite() && *d > 0.0);
    Some(tags)
}

fn probe(file: File, extension: &str, visual_bytes: usize) -> Option<ProbeResult> {
    let source = ProbeFile {
        file,
        remaining: 2 * 1024 * 1024,
        seeks: 256,
    };
    let stream = MediaSourceStream::new(Box::new(source), Default::default());
    let mut hint = Hint::new();
    hint.with_extension(extension);
    let metadata = MetadataOptions {
        limit_metadata_bytes: Limit::Maximum(64 * 1024),
        limit_visual_bytes: Limit::Maximum(visual_bytes),
    };
    let format = FormatOptions {
        enable_gapless: true,
        ..Default::default()
    };
    symphonia::default::get_probe()
        .format(&hint, stream, &format, &metadata)
        .ok()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::Write;
    pub(crate) fn tagged_mp3(title: &str) -> Vec<u8> {
        let mut payload = vec![3]; // ID3v2.4 UTF-8 text.
        payload.extend(title.as_bytes());
        let size = |n: usize| {
            [
                ((n >> 21) & 127) as u8,
                ((n >> 14) & 127) as u8,
                ((n >> 7) & 127) as u8,
                (n & 127) as u8,
            ]
        };
        let mut frame = b"TIT2".to_vec();
        frame.extend(size(payload.len()));
        frame.extend([0, 0]);
        frame.extend(payload);
        let mut bytes = b"ID3\x04\0\0".to_vec();
        bytes.extend(size(frame.len()));
        bytes.extend(frame);
        for _ in 0..8 {
            bytes.extend([0xff, 0xfb, 0x90, 0]);
            bytes.extend([0; 413]);
        }
        bytes
    }
    #[test]
    fn a_song_says_what_it_is() {
        let mut file = tempfile::Builder::new().suffix(".mp3").tempfile().unwrap();
        file.write_all(&tagged_mp3("Opening")).unwrap();
        let read = tags(file.path()).unwrap();
        assert_eq!(read.title.as_deref(), Some("Opening"));
        assert_eq!((number("03/12"), number(" 7 "), number("A1")), (3, 7, 0));
    }
    #[test]
    fn cyrillic_under_a_western_label_is_put_right() {
        assert_eq!(
            readable("Êèíî - Ãðóïïà êðîâè").unwrap(),
            "Кино - Группа крови"
        );
        for right in [
            "Blümchen",
            "Motörhead",
            "Sigur Rós",
            "Кино",
            "Ágætis byrjun",
            "ゲーム",
        ] {
            assert_eq!(readable(right).unwrap(), right);
        }
        assert_eq!(readable(" \n "), None);
    }
    #[test]
    fn embedded_titles_are_bounded_cleaned_and_empty_tags_fall_back() {
        for (tag, expected) in [
            (
                "  Opening\n Theme  ".to_string(),
                Some("Opening Theme".to_string()),
            ),
            ("x".repeat(400), Some("x".repeat(300))),
            (" \n ".to_string(), None),
        ] {
            let mut file = tempfile::tempfile().unwrap();
            file.write_all(&tagged_mp3(&tag)).unwrap();
            file.rewind().unwrap();
            assert_eq!(title(file, "mp3"), expected);
        }
    }
    #[test]
    fn id3_front_cover_is_read_without_decoding_the_audio() {
        let mut jpeg = vec![];
        image::codecs::jpeg::JpegEncoder::new(&mut jpeg)
            .encode_image(&image::RgbImage::new(8, 8))
            .unwrap();
        let mut payload = b"\0image/jpeg\0\x03\0".to_vec();
        payload.extend(&jpeg);
        let mut frame = b"APIC".to_vec();
        frame.extend((payload.len() as u32).to_be_bytes());
        frame.extend([0, 0]);
        frame.extend(payload);
        let size = frame.len() as u32;
        let mut file = tempfile::tempfile().unwrap();
        file.write_all(b"ID3\x03\0\0").unwrap();
        file.write_all(&[
            ((size >> 21) & 127) as u8,
            ((size >> 14) & 127) as u8,
            ((size >> 7) & 127) as u8,
            (size & 127) as u8,
        ])
        .unwrap();
        file.write_all(&frame).unwrap();
        for _ in 0..8 {
            file.write_all(&[0xff, 0xfb, 0x90, 0]).unwrap();
            file.write_all(&[0; 413]).unwrap();
        }
        file.rewind().unwrap();
        assert_eq!(artwork(file, "mp3"), Some(jpeg));
    }
    #[test]
    fn valid_pcm_duration_and_malformed_input_are_distinct() {
        let mut file = tempfile::tempfile().unwrap();
        let samples = 16000u32;
        let mut header = vec![];
        header.extend(b"RIFF");
        header.extend((36 + samples).to_le_bytes());
        header.extend(b"WAVEfmt ");
        header.extend(16u32.to_le_bytes());
        header.extend(1u16.to_le_bytes());
        header.extend(1u16.to_le_bytes());
        header.extend(8000u32.to_le_bytes());
        header.extend(16000u32.to_le_bytes());
        header.extend(2u16.to_le_bytes());
        header.extend(16u16.to_le_bytes());
        header.extend(b"data");
        header.extend(samples.to_le_bytes());
        file.write_all(&header).unwrap();
        file.write_all(&vec![0; samples as usize]).unwrap();
        file.rewind().unwrap();
        assert!((duration(file, "wav").unwrap() - 1.0).abs() < 0.001);
        let mut malformed = tempfile::tempfile().unwrap();
        malformed.write_all(b"RIFF0000WAVEbad").unwrap();
        malformed.rewind().unwrap();
        assert!(duration(malformed, "wav").is_none());
    }
    #[test]
    fn reads_and_seeks_cannot_exceed_the_probe_budget() {
        let mut file = tempfile::tempfile().unwrap();
        file.write_all(b"12345678").unwrap();
        file.rewind().unwrap();
        let mut source = ProbeFile {
            file,
            remaining: 4,
            seeks: 1,
        };
        assert_eq!(source.read(&mut [0; 8]).unwrap(), 4);
        assert!(source.read(&mut [0; 1]).is_err());
        source.seek(SeekFrom::Start(0)).unwrap();
        assert!(source.seek(SeekFrom::Start(0)).is_err());
    }
}
