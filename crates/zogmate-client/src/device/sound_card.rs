//! La carte son d'un ordinateur, par `cpal`.

use super::{Cons, Drain, Input, Output, OutputNeeds, OutputQueue, Prod, side};
use crate::link::Link;
use anyhow::{Context, Result, anyhow};
pub use cpal::Stream;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample};
use ringbuf::HeapRb;
use ringbuf::traits::{Producer, Split};
use std::sync::Arc;

/// Noms des périphériques d'entrée et de sortie (pour les réglages).
pub fn device_names() -> (Vec<String>, Vec<String>) {
    let host = cpal::default_host();
    let name = |d: cpal::Device| d.description().map(|d| d.name().to_string()).ok();
    let inputs = host
        .input_devices()
        .map(|it| it.filter_map(name).collect())
        .unwrap_or_default();
    let outputs = host
        .output_devices()
        .map(|it| it.filter_map(name).collect())
        .unwrap_or_default();
    (inputs, outputs)
}

fn find_device(input: bool, wanted: &Option<String>) -> Result<cpal::Device> {
    let host = cpal::default_host();
    match wanted {
        None => if input {
            host.default_input_device()
        } else {
            host.default_output_device()
        }
        .ok_or_else(|| {
            anyhow!(
                "aucun périphérique {} par défaut",
                if input { "d'entrée" } else { "de sortie" }
            )
        }),
        Some(w) => {
            let devices = if input {
                host.input_devices()?
            } else {
                host.output_devices()?
            };
            let (names, mut devices): (Vec<_>, Vec<_>) = devices
                .filter_map(|d| Some((d.description().ok()?.name().to_string(), d)))
                .unzip();
            pick(&names, w)
                .map(|i| devices.swap_remove(i))
                .ok_or_else(|| anyhow!("périphérique « {w} » introuvable"))
        }
    }
}

/// L'appareil demandé : son nom exact, sinon un nom qui le contient, sinon le
/// même rebranché sur une autre prise, que Windows numérote (« 2- Casque »).
fn pick(names: &[String], wanted: &str) -> Option<usize> {
    let plain = |name: &str| {
        let part = |p: &str| {
            let rest = p.trim_start_matches(|c: char| c.is_ascii_digit());
            let cut = rest.strip_prefix("- ").filter(|_| rest.len() < p.len());
            cut.unwrap_or(p).to_string()
        };
        name.split('(').map(part).collect::<Vec<_>>().join("(")
    };
    let wanted = wanted.to_lowercase();
    let names: Vec<_> = names.iter().map(|n| n.to_lowercase()).collect();
    let same = plain(&wanted);
    (names.iter().position(|n| *n == wanted))
        .or_else(|| names.iter().position(|n| n.contains(&wanted)))
        .or_else(|| names.iter().position(|n| plain(n) == same))
}

/// Ouvre un micro et le met en marche.
pub fn open_input(device: &Option<String>) -> Result<Input> {
    let device = &find_device(true, device)?;
    let supported = device
        .default_input_config()
        .context("configuration du micro")?;
    let format = supported.sample_format();
    let config: cpal::StreamConfig = supported.into();
    let rate = config.sample_rate;
    // 500 ms de marge à la fréquence du périphérique.
    let (prod, cons) = HeapRb::<f32>::new(rate as usize / 2).split();
    let link = Arc::new(Link::mic());
    let stream = match format {
        SampleFormat::F32 => build_input::<f32>(device, config, prod, link.clone()),
        SampleFormat::I16 => build_input::<i16>(device, config, prod, link.clone()),
        SampleFormat::I32 => build_input::<i32>(device, config, prod, link.clone()),
        SampleFormat::U16 => build_input::<u16>(device, config, prod, link.clone()),
        SampleFormat::U8 => build_input::<u8>(device, config, prod, link.clone()),
        other => Err(anyhow!("format d'échantillon non géré : {other}")),
    }?;
    stream.play().context("démarrage du micro")?;
    Ok((stream, cons, rate, link))
}

fn build_input<T>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    mut prod: Prod,
    link: Arc<Link>,
) -> Result<Stream>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let channels = config.channels as usize;
    let watch = link.clone();
    let stream = device.build_input_stream(
        config,
        move |data: &[T], _: &cpal::InputCallbackInfo| {
            let mut sound = false;
            // Mixage en mono, sans allocation.
            for frame in data.chunks(channels) {
                let sum: f32 = frame.iter().map(|s| f32::from_sample_(*s)).sum();
                sound |= sum != 0.0;
                let _ = prod.try_push(sum / channels as f32);
            }
            link.captured(sound);
            link.ring();
        },
        move |e| watch.error("erreur micro", &e),
        None,
    )?;
    Ok(stream)
}

/// Ouvre une sortie et la met en marche.
pub fn open_output(device: &Option<String>) -> Result<Output> {
    let device = &find_device(false, device)?;
    let supported = device
        .default_output_config()
        .context("configuration de la sortie")?;
    let format = supported.sample_format();
    let config: cpal::StreamConfig = supported.into();
    let rate = config.sample_rate;
    let (prod, cons) = HeapRb::<f32>::new(rate as usize).split();
    let needs = Arc::new(OutputNeeds::default());
    let stream = match format {
        SampleFormat::F32 => build_output::<f32>(device, config, cons, needs.clone()),
        SampleFormat::I16 => build_output::<i16>(device, config, cons, needs.clone()),
        SampleFormat::I32 => build_output::<i32>(device, config, cons, needs.clone()),
        SampleFormat::U16 => build_output::<u16>(device, config, cons, needs.clone()),
        SampleFormat::U8 => build_output::<u8>(device, config, cons, needs.clone()),
        other => Err(anyhow!("format d'échantillon non géré : {other}")),
    }?;
    stream.play().context("démarrage de la sortie")?;
    Ok((stream, OutputQueue::new(prod), rate, needs))
}

fn build_output<T>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    cons: Cons,
    needs: Arc<OutputNeeds>,
) -> Result<Stream>
where
    T: SizedSample + FromSample<f32>,
{
    let channels = config.channels as usize;
    let mut drain = Drain::new(cons, needs.clone(), config.sample_rate);
    let watch = needs.link.clone();
    let stream = device.build_output_stream(
        config,
        move |data: &mut [T], _: &cpal::OutputCallbackInfo| {
            drain.asked(data.len() / channels);
            for frame in data.chunks_mut(channels) {
                let sides = drain.sides();
                for (i, out) in frame.iter_mut().enumerate() {
                    *out = T::from_sample_(side(sides, i, channels));
                }
            }
            drain.served();
        },
        move |e| watch.error("erreur haut-parleurs", &e),
        None,
    )?;
    Ok(stream)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_headset_is_found_again_on_another_port() {
        let names = |n: &[&str]| n.iter().map(|n| n.to_string()).collect::<Vec<_>>();
        let two = names(&["Casque (HyperX 2)", "Casque (HyperX)"]);
        assert_eq!(pick(&two, "Casque (HyperX)"), Some(1));
        assert_eq!(pick(&two, "hyperx 2"), Some(0));
        let moved = names(&["Écran (NVIDIA)", "Casque (2- HyperX)"]);
        assert_eq!(pick(&moved, "Casque (HyperX)"), Some(1));
        assert_eq!(pick(&moved, "Casque (3- HyperX)"), Some(1));
        assert_eq!(pick(&moved, "Casque (Autre)"), None);
    }
}
