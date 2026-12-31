use anyhow::Result;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{Device, StreamConfig};
use std::sync::Arc;
use tokio::sync::mpsc;
use tracing::debug;

use crate::audio::AudioChunk;

pub struct AudioCapture {
    device: Device,
    config: StreamConfig,
    sender: mpsc::Sender<AudioChunk>,
}

impl AudioCapture {
    pub fn new(device: Device, config: StreamConfig, sender: mpsc::Sender<AudioChunk>) -> Result<Self> {
        Ok(Self { device, config, sender })
    }

    pub fn start(self) -> Result<cpal::Stream> {
        let sender = self.sender.clone();
        let channels = self.config.channels() as usize;
        let sample_rate = self.config.sample_rate().0;

        let stream = self.device.build_input_stream(
            &self.config.into(),
            move |data: &[f32], _: &cpal::InputCallbackInfo| {
                let chunk = AudioChunk {
                    data: data.to_vec(),
                    sample_rate,
                    channels: channels as u16,
                    timestamp_ms: chrono::Utc::now().timestamp_millis(),
                    is_final: false,
                };

                if sender.try_send(chunk).is_err() {
                    debug!("Audio channel full, dropping chunk");
                }
            },
            |err| tracing::warn!("Audio input error: {}", err),
            None,
        )?;

        stream.play()?;
        Ok(stream)
    }
}