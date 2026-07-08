use anyhow::Result;
use atomic_float::AtomicF32;
use cpal::traits::{DeviceTrait, StreamTrait};
use cpal::{BufferSize, ChannelCount, Device, InputCallbackInfo, SampleRate, Stream, StreamConfig};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering::{AcqRel, Acquire, Relaxed, Release};
use tracing::info;

/// A wrapper around a PCM Stream that can output a current meter level
pub struct StreamWithMeter {
    meter: Arc<AtomicF32>,
    stream: Option<Stream>,
    paused: AtomicBool,
}

impl StreamWithMeter {
    pub(crate) fn level(&self) -> f32 {
        self.meter.load(Relaxed)
    }
    pub fn is_muted(&self) -> bool {
        self.paused.load(Relaxed)
    }
    pub fn toggle(&mut self) -> Result<()> {
        if let Some(stream) = &self.stream {
            if self.is_muted() {
                if self
                    .paused
                    .compare_exchange(true, false, AcqRel, Acquire)
                    .is_ok()
                {
                    info!("Unmuting input");
                    stream.play()?;
                }
            } else {
                if self
                    .paused
                    .compare_exchange(false, true, AcqRel, Acquire)
                    .is_ok()
                {
                    info!("Muting input");
                    stream.pause()?;
                    self.meter.store(FLOOR, Release);
                }
            }
        }
        Ok(())
    }
    pub(crate) fn stop(&self) -> Result<()> {
        Ok(self.stream.as_ref().unwrap().pause()?)
    }
}

pub const FLOOR: f32 = -40.0;

trait ToDb {
    fn to_db(&self) -> f32;
}

impl ToDb for f32 {
    fn to_db(&self) -> f32 {
        (20.0 * self.max(1e-6).log10()).max(FLOOR)
    }
}

pub fn new_stream_with_meter(
    device: Device,
    channel_count: ChannelCount,
    sample_rate: SampleRate,
    buffer_size: BufferSize,
) -> Result<StreamWithMeter> {
    let mut i = StreamWithMeter {
        meter: Arc::new(AtomicF32::new(FLOOR)),
        stream: None,
        paused: AtomicBool::new(true),
    };
    let input_stream_config = StreamConfig {
        channels: channel_count,
        sample_rate,
        buffer_size,
    };

    let meter = i.meter.clone();

    let stream = device.build_input_stream(
        input_stream_config,
        move |pcm: &[f32], _info: &InputCallbackInfo| {
            let peak = pcm.iter().fold(0.0f32, |acc, &x| acc.max(x.abs()));
            let db = peak.to_db();
            meter.store(db, Relaxed);
        },
        move |err| {
            tracing::error!("stream error: {err}");
        },
        None,
    )?;
    i.stream = Some(stream);
    Ok(i)
}
