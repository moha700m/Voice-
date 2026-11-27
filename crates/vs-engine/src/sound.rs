//! Decoded audio clips (soundboard sounds, test recordings) and file decoding/encoding.

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use vs_dsp::resample::resample_interleaved;
use vs_dsp::SAMPLE_RATE;

/// Longest clip accepted by the soundboard (keeps memory bounded).
pub const MAX_CLIP_SECONDS: f32 = 600.0;

/// Stereo interleaved `f32` audio at the engine rate (48 kHz).
#[derive(Debug, Clone, PartialEq)]
pub struct SoundData {
    pub samples: Vec<f32>,
}

impl SoundData {
    pub fn frames(&self) -> usize {
        self.samples.len() / 2
    }

    pub fn duration_secs(&self) -> f32 {
        self.frames() as f32 / SAMPLE_RATE as f32
    }

    pub fn from_mono_48k(mono: &[f32]) -> Self {
        Self {
            samples: mono.iter().flat_map(|&v| [v, v]).collect(),
        }
    }

    /// Convert any interleaved buffer to stereo 48 kHz.
    pub fn from_interleaved(samples: &[f32], channels: usize, rate: u32) -> Self {
        let channels = channels.max(1);
        let frames = samples.len() / channels;
        let mut stereo = Vec::with_capacity(frames * 2);
        for f in 0..frames {
            let fr = &samples[f * channels..(f + 1) * channels];
            let (l, r) = match channels {
                1 => (fr[0], fr[0]),
                _ => (fr[0], fr[1]),
            };
            stereo.push(l);
            stereo.push(r);
        }
        let samples = if rate == SAMPLE_RATE {
            stereo
        } else {
            resample_interleaved(&stereo, 2, rate, SAMPLE_RATE)
        };
        Self { samples }
    }

    /// Peak absolute sample value.
    pub fn peak(&self) -> f32 {
        vs_dsp::meter::peak(&self.samples)
    }
}

#[derive(Debug, thiserror::Error)]
pub enum DecodeError {
    #[error("cannot open file: {0}")]
    Io(#[from] std::io::Error),
    #[error("unsupported or corrupt audio file: {0}")]
    Format(String),
    #[error("the file contains no audio track")]
    NoAudio,
    #[error("the clip is longer than {MAX_CLIP_SECONDS} seconds")]
    TooLong,
}

/// Decode an audio file (MP3, WAV, FLAC, OGG/Vorbis, AAC/M4A) into stereo 48 kHz.
pub fn decode_file(path: &Path) -> Result<SoundData, DecodeError> {
    let file = File::open(path)?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let mut format = symphonia::default::get_probe()
        .probe(
            &hint,
            mss,
            FormatOptions::default(),
            MetadataOptions::default(),
        )
        .map_err(|e| DecodeError::Format(e.to_string()))?;
    let track = format
        .default_track(TrackType::Audio)
        .ok_or(DecodeError::NoAudio)?;
    let track_id = track.id;
    let params = track
        .codec_params
        .as_ref()
        .and_then(|p| p.audio())
        .ok_or(DecodeError::NoAudio)?
        .clone();
    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(&params, &AudioDecoderOptions::default())
        .map_err(|e| DecodeError::Format(e.to_string()))?;

    let mut interleaved: Vec<f32> = Vec::new();
    let mut chunk: Vec<f32> = Vec::new();
    let mut rate = params.sample_rate.unwrap_or(SAMPLE_RATE);
    let mut channels = params.channels.as_ref().map(|c| c.count()).unwrap_or(0);
    loop {
        let packet = match format.next_packet() {
            Ok(Some(p)) => p,
            Ok(None) => break,
            Err(SymError::ResetRequired) => break,
            Err(SymError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(e) => return Err(DecodeError::Format(e.to_string())),
        };
        if packet.track_id != track_id {
            continue;
        }
        match decoder.decode(&packet) {
            Ok(buf) => {
                rate = buf.spec().rate();
                channels = buf.spec().channels().count();
                chunk.resize(buf.samples_interleaved(), 0.0);
                buf.copy_to_slice_interleaved(&mut chunk);
                interleaved.extend_from_slice(&chunk);
                let secs = interleaved.len() as f32 / (channels.max(1) as f32 * rate as f32);
                if secs > MAX_CLIP_SECONDS {
                    return Err(DecodeError::TooLong);
                }
            }
            Err(SymError::DecodeError(_)) => continue,
            Err(e) => return Err(DecodeError::Format(e.to_string())),
        }
    }
    if interleaved.is_empty() || channels == 0 {
        return Err(DecodeError::NoAudio);
    }
    Ok(SoundData::from_interleaved(&interleaved, channels, rate))
}

/// Write a clip as a 16-bit stereo 48 kHz WAV file.
pub fn write_wav(path: &Path, data: &SoundData) -> std::io::Result<()> {
    let mut w = BufWriter::new(File::create(path)?);
    w.write_all(&wav_bytes(&data.samples, 2, SAMPLE_RATE))?;
    w.flush()
}

/// Encode interleaved samples as a 16-bit PCM WAV byte buffer.
pub fn wav_bytes(samples: &[f32], channels: u16, rate: u32) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + data_len as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * channels as u32 * 2).to_le_bytes());
    out.extend_from_slice(&(channels * 2).to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for &s in samples {
        let v = (s.clamp(-1.0, 1.0) * 32_767.0).round() as i16;
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("vs-engine-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join(name)
    }

    #[test]
    fn decodes_generated_wav_and_resamples() {
        // 0.5 s mono 44.1 kHz 440 Hz tone.
        let mono: Vec<f32> = (0..22_050)
            .map(|i| 0.5 * (2.0 * std::f32::consts::PI * 440.0 * i as f32 / 44_100.0).sin())
            .collect();
        let path = tmp("tone.wav");
        std::fs::write(&path, wav_bytes(&mono, 1, 44_100)).unwrap();
        let clip = decode_file(&path).unwrap();
        assert!((clip.duration_secs() - 0.5).abs() < 0.01);
        assert!((clip.peak() - 0.5).abs() < 0.02, "peak {}", clip.peak());
        // Mono source duplicated to both channels.
        assert!((clip.samples[2000] - clip.samples[2001]).abs() < 1e-6);
    }

    #[test]
    fn decodes_stereo_wav_keeping_channels() {
        let frames = 4_800;
        let mut inter = Vec::new();
        for i in 0..frames {
            inter.push(if i % 2 == 0 { 0.25 } else { -0.25 });
            inter.push(0.0);
        }
        let path = tmp("stereo.wav");
        std::fs::write(&path, wav_bytes(&inter, 2, 48_000)).unwrap();
        let clip = decode_file(&path).unwrap();
        assert_eq!(clip.frames(), frames);
        assert!(clip
            .samples
            .iter()
            .skip(1)
            .step_by(2)
            .all(|v| v.abs() < 1e-4));
    }

    #[test]
    fn rejects_garbage_and_missing_files() {
        let path = tmp("garbage.mp3");
        std::fs::write(&path, b"definitely not audio data at all").unwrap();
        assert!(decode_file(&path).is_err());
        assert!(matches!(
            decode_file(Path::new("/definitely/missing/file.wav")),
            Err(DecodeError::Io(_))
        ));
    }

    #[test]
    fn wav_roundtrip_via_write_wav() {
        let clip = SoundData::from_mono_48k(&vec![0.1; 480]);
        let path = tmp("rt.wav");
        write_wav(&path, &clip).unwrap();
        let back = decode_file(&path).unwrap();
        assert_eq!(back.frames(), 480);
        assert!((back.samples[100] - 0.1).abs() < 1e-3);
    }
}
