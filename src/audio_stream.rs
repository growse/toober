use anyhow::{Context, Result};
use atomic_float::AtomicF32;
use cpal::traits::{DeviceTrait, StreamTrait};
use cpal::{
    BufferSize, Device, InputCallbackInfo, OutputCallbackInfo, SampleFormat, Stream, StreamConfig,
};
use rtrb::{Consumer, Producer};
use std::ops::Sub;
use std::sync::Arc;
use std::sync::atomic::Ordering::{AcqRel, Acquire, Relaxed, Release};
use std::sync::atomic::{AtomicBool, AtomicU32};
use tracing::error;

/// A wrapper around a PCM Stream that can output a current meter level
pub struct AudioStream {
    meter: Arc<AtomicF32>,
    stream: Stream,
    stream_config: StreamConfig,
    pub(crate) name: String,
    paused: AtomicBool,
    latency_meter: Arc<AtomicU32>,
}

impl AudioStream {
    pub(crate) fn new_input(
        device: Device,
        stream_config: StreamConfig,
        mut rb_producer: Producer<f32>,
    ) -> Result<AudioStream> {
        let build_stream =
            |stream_config: StreamConfig, meter: Arc<AtomicF32>, latency_meter: Arc<AtomicU32>| {
                device
                    .build_input_stream(
                        stream_config,
                        move |pcm: &[f32], info: &InputCallbackInfo| {
                            // Put the PCM data into the RB
                            if let Err(e) = rb_producer.push_entire_slice(pcm) {
                                error!("error pushing rb: {}", e);
                            }
                            // Calculate the latency
                            let input_latency = info
                                .timestamp()
                                .callback
                                .sub(info.timestamp().capture)
                                .as_millis();
                            latency_meter.store(input_latency as u32, Relaxed);
                            // Calculate the peak
                            let peak = pcm.iter().fold(0.0f32, |acc, &x| acc.max(x.abs()));
                            let db = peak.to_db();
                            meter.store(db, Relaxed);
                        },
                        move |err| error!("stream error: {err}"),
                        None,
                    )
                    .context("Failed to build input stream")
            };
        Self::new(device.clone(), stream_config, build_stream)
    }

    pub(crate) fn new_output(
        device: Device,
        stream_config: StreamConfig,

        mut rb_consumer: Consumer<f32>,
    ) -> Result<AudioStream> {
        let build_stream =
            |stream_config: StreamConfig, meter: Arc<AtomicF32>, latency_meter: Arc<AtomicU32>| {
                device
                    .build_output_stream(
                        stream_config,
                        move |pcm: &mut [f32], info: &OutputCallbackInfo| {
                            // Shove the PCM from the RB into the output buffer
                            let (_popped, remainder) = rb_consumer.pop_partial_slice(pcm);
                            remainder.fill(0.0);
                            // Calculate the input latency
                            let output_latency = info
                                .timestamp()
                                .playback
                                .sub(info.timestamp().callback)
                                .as_millis();
                            latency_meter.store(output_latency as u32, Relaxed);
                            // Calculate the current sample peak.
                            let peak = pcm.iter().fold(0.0f32, |acc, &x| acc.max(x.abs()));
                            let db = peak.to_db();
                            meter.store(db, Relaxed);
                        },
                        move |err| error!("output stream error: {err}"),
                        None,
                    )
                    .context("Unable to build output stream")
            };
        Self::new(device.clone(), stream_config, build_stream)
    }

    fn new(
        device: Device,
        stream_config: StreamConfig,
        build_stream: impl FnOnce(StreamConfig, Arc<AtomicF32>, Arc<AtomicU32>) -> Result<Stream>,
    ) -> Result<AudioStream> {
        let name = device.description()?.name().to_string();
        let meter = Arc::new(AtomicF32::new(FLOOR));
        let latency_meter = Arc::new(AtomicU32::new(0));

        let stream = build_stream(stream_config, meter.clone(), latency_meter.clone())?;
        stream.play()?;
        Ok(AudioStream {
            meter,
            stream,
            stream_config,
            paused: AtomicBool::new(false),
            name,
            latency_meter,
        })
    }

    pub(crate) fn level(&self) -> f32 {
        self.meter.load(Relaxed)
    }
    pub(crate) fn latency(&self) -> u32 {
        self.latency_meter.load(Relaxed)
    }
    pub(crate) fn sample_rate(&self) -> u32 {
        self.stream_config.sample_rate
    }
    pub(crate) fn sample_format(&self) -> SampleFormat {
        SampleFormat::F32
    }
    pub(crate) fn buffer_size(&self) -> BufferSize {
        self.stream_config.buffer_size
    }

    pub fn is_muted(&self) -> bool {
        self.paused.load(Relaxed)
    }
    pub fn toggle(&mut self) -> Result<()> {
        if self.is_muted() {
            if self
                .paused
                .compare_exchange(true, false, AcqRel, Acquire)
                .is_ok()
            {
                self.stream.play()?;
            }
        } else {
            if self
                .paused
                .compare_exchange(false, true, AcqRel, Acquire)
                .is_ok()
            {
                self.stream.pause()?;
                self.meter.store(FLOOR, Release);
            }
        }

        Ok(())
    }
    pub(crate) fn stop(&self) -> Result<()> {
        Ok(self.stream.pause()?)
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
