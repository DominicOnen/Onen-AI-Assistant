use anyhow::Result;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{Device, StreamConfig};
use std::sync::Arc;
use tokio::sync::{mpsc, Mutex};
use tracing::{debug, info};

use crate::audio::AudioChunk;

pub struct AudioPlayback {
    device: Device,
    config: StreamConfig,
    receiver: Arc<Mutex<mpsc::Receiver<AudioChunk>>>,
}

impl AudioPlayback {
    pub fn new(device: Device, config: StreamConfig, receiver: mpsc::Receiver<AudioChunk>) -> Result<Self> {
        Ok(Self {
            device,
            config,
            receiver: Arc::new(Mutex::new(receiver)),
        })
    }

    pub fn start(self) -> Result<cpal::Stream> {
        let receiver = self.receiver.clone();
        let channels = self.config.channels() as usize;
        let sample_rate = self.config.sample_rate().0;

        let stream = self.device.build_output_stream(
            &self.config.into(),
            move |data: &mut [f32], _: &cpal::OutputCallbackInfo| {
                let mut receiver_guard = receiver.try_lock();
                if let Ok(mut rx) = receiver_guard {
                    while let Ok(chunk) = rx.try_recv() {
                        let samples_needed = data.len();
                        let samples_available = chunk.data.len();
                        let samples_to_copy = samples_needed.min(samples_available);
                        
                        for (i, sample) in chunk.data.iter().take(samples_to_copy).enumerate() {
                            if i < data.len() {
                                data[i] = *sample;
                            }
                        }
                        
                        if samples_to_copy < samples_needed {
                            for i in samples_to_copy..samples_needed {
                                data[i] = 0.0;
                            }
                        }
                    }
                }
            },
            |err| tracing::warn!("Audio output error: {}", err),
            None,
        )?;

        stream.play()?;
        info!("Audio playback started");
        Ok(stream)
    }
}