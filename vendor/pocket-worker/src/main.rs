//! Daemon-owned Pocket worker. The only transport is an inherited Unix socketpair.

mod audio;
mod config;
mod defaults;
mod download;
mod model;
mod rng;
mod text;
mod tokenizer;
mod weights;

use anyhow::{Context, Result, bail};
use model::{LoadOptions, TtsModel};
use std::io::{Cursor, Read, Write};
use std::os::fd::FromRawFd;
use std::os::unix::net::UnixStream;
use std::sync::atomic::AtomicBool;

const MAX_WAV_BYTES: usize = 6_000_000;

fn main() -> std::process::ExitCode {
    if let Err(error) = run() {
        eprintln!("Pocket worker unavailable: {error:#}");
        return std::process::ExitCode::FAILURE;
    }
    std::process::ExitCode::SUCCESS
}

fn run() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let fd: i32 = args.next().context("missing private socket fd")?.parse()?;
    let root = args.next().context("missing package root")?;
    if fd < 3 || args.next().is_some() {
        bail!("invalid worker arguments");
    }
    std::env::set_current_dir(root)?;
    let mut stream = unsafe { UnixStream::from_raw_fd(fd) };
    xn::set_num_threads(4);
    let (config, origin) =
        config::Config::load(None, Some("models/pocket/english_18m_2026-10.local.yaml"))?;
    if config.weights_path.as_deref() != Some("models/pocket/model.safetensors")
        || config.flow_lm.lookup_table.tokenizer_path != "models/pocket/tokenizer.model"
        || config.mimi.sample_rate != 24_000
        || config.mimi.channels != 1
    {
        bail!("Pocket config differs from pinned full CPU model");
    }
    type Cpu = xn::Unquantized<f32, xn::CpuDevice>;
    let model = TtsModel::<Cpu>::load(config, origin, &LoadOptions::default())?;
    let alba = model.get_state_for_audio_prompt("models/pocket/voices/alba.safetensors", false)?;
    let anna = model.get_state_for_audio_prompt("models/pocket/voices/anna.safetensors", false)?;
    stream.write_all(&[1])?;

    loop {
        let mut header = [0_u8; 17];
        if let Err(error) = stream.read_exact(&mut header) {
            if error.kind() == std::io::ErrorKind::UnexpectedEof {
                return Ok(());
            }
            return Err(error.into());
        }
        let turn_id = u64::from_le_bytes(header[..8].try_into()?);
        let phrase_id = u32::from_le_bytes(header[8..12].try_into()?);
        let voice = header[12];
        let text_len = u32::from_le_bytes(header[13..17].try_into()?) as usize;
        if turn_id == 0 || phrase_id == 0 || text_len == 0 || text_len > 6000 || voice > 1 {
            bail!("invalid private Pocket request");
        }
        let mut text = vec![0_u8; text_len];
        stream.read_exact(&mut text)?;
        let text = std::str::from_utf8(&text)?;
        if text.trim().is_empty() || text.chars().count() > 2000 {
            bail!("invalid private Pocket text");
        }
        let selected = if voice == 0 { &alba } else { &anna };
        let result = synthesize(&model, selected, text);
        let mut response = [0_u8; 16];
        response[..8].copy_from_slice(&turn_id.to_le_bytes());
        response[8..12].copy_from_slice(&phrase_id.to_le_bytes());
        if let Ok(wav) = result {
            response[12..16].copy_from_slice(&(wav.len() as u32).to_le_bytes());
            stream.write_all(&response)?;
            stream.write_all(&wav)?;
        } else {
            stream.write_all(&response)?;
        }
    }
}

fn synthesize<Q: model::CpuBackend>(
    model: &TtsModel<Q>,
    voice: &model::VoiceState<Q>,
    text: &str,
) -> Result<Vec<u8>> {
    let mut writer =
        audio::StreamingWavWriter::new(Cursor::new(Vec::new()), model.sample_rate() as u32, true);
    writer.write_header_initial()?;
    let mut pcm_bytes = 0_usize;
    let mut on_chunk = |pcm: &[f32]| -> Result<()> {
        pcm_bytes = pcm_bytes.saturating_add(pcm.len() * 2);
        if pcm_bytes > MAX_WAV_BYTES - 44 - 9600 {
            bail!("Pocket output exceeds bounded WAV limit");
        }
        writer.write_pcm(pcm)?;
        Ok(())
    };
    model.generate_audio_stream(
        voice,
        text,
        defaults::MAX_TOKEN_PER_CHUNK,
        None,
        &AtomicBool::new(false),
        &mut on_chunk,
    )?;
    let wav = writer.finalize()?.into_inner();
    if wav.len() > MAX_WAV_BYTES {
        bail!("Pocket output exceeds bounded WAV limit");
    }
    Ok(wav)
}
