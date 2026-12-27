use std::f64::consts::TAU;
use std::str::FromStr;
use crate::settings::DT;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
/// Represents the type of waveform this synthesizer can generate.
pub enum SoundWave {
    Sine,
    Square,
    Triangle,
    Sawtooth,
}

impl FromStr for SoundWave {
    type Err = &'static str;

    /// Parses the lowercase name of a waveform.
    fn from_str(name: &str) -> Result<Self, Self::Err> {
        match name {
            "sine" => Ok(Self::Sine),
            "square" => Ok(Self::Square),
            "triangle" => Ok(Self::Triangle),
            "sawtooth" => Ok(Self::Sawtooth),
            _ => Err("sine, square, triangle, or sawtooth"),
        }
    }
}

impl SoundWave {
    /// Generate samples at a constant ``frequency``.
    ///
    /// The generated sample is always in the range ``[-1,1]`` and is stored in the `out` buffer.
    /// `phase` is the current phase of the waveform, which will be updated after generating samples.
    pub fn sample(&self, phase: &mut f64, frequency: f64, out: &mut [f32]) {
        self.render(phase, frequency, None, out, false);
    }

    /// Generate samples with additive frequency modulation.
    ///
    /// The [`voltage_to_frequency()`](voltage_to_frequency) function will be used to convert values
    /// provided in the ``modulation`` vector into Hz.
    /// `phase` is the current phase of the waveform, which will be updated after generating samples.
    /// The result is stored in the `out` buffer.
    pub fn sample_modulated(&self, phase: &mut f64, frequency: f64, modulation: &[f32], out: &mut [f32]) {
        self.render(phase, frequency, Some(modulation), out, false);
    }

    /// Shared waveform dispatch.
    pub(crate) fn render(&self, phase: &mut f64, frequency: f64, modulation: Option<&[f32]>, out: &mut [f32], bandlimited: bool) {

        self.render_with_modulation::<false>(phase, frequency, modulation, out, bandlimited);
    }

    /// Renders using precomputed pitch multipliers shared by multiple voices.
    pub(crate) fn render_with_ratios(&self, phase: &mut f64, frequency: f64, ratios: Option<&[f32]>,
                                     out: &mut [f32], bandlimited: bool) {

        self.render_with_modulation::<true>(phase, frequency, ratios, out, bandlimited);
    }

    fn render_with_modulation<const RATIOS: bool>(&self, phase: &mut f64, frequency: f64,
                                modulation: Option<&[f32]>, out: &mut [f32], bandlimited: bool) {

        match (self, bandlimited) {
            (SoundWave::Sine, _) => {
                generate::<false, RATIOS, _>(phase, frequency, modulation, out, |p, _| {
                    (TAU * p).sin() as f32
                });
            }
            (SoundWave::Square, false) => {
                generate::<false, RATIOS, _>(phase, frequency, modulation, out, |p, _| {
                    if p < 0.5 { 1.0 } else { -1.0 }
                });
            }
            (SoundWave::Square, true) => {  // --- with PolyBLEP bandlimiting
                generate::<true, RATIOS, _>(phase, frequency, modulation, out, |p, dt| {
                    let mut value = if p < 0.5 { 1.0 } else { -1.0 };
                    value += poly_blep(p, dt);
                    let shifted_phase = if p < 0.5 { p + 0.5 } else { p - 0.5 };
                    value -= poly_blep(shifted_phase, dt);
                    value as f32
                });
            }
            (SoundWave::Triangle, false) => {
                generate::<false, RATIOS, _>(phase, frequency, modulation, out, |p, _| {
                    (1.0 - 4.0 * (p - 0.5).abs()) as f32
                });
            }
            (SoundWave::Triangle, true) => {    // --- with PolyBLAMP bandlimiting
                generate::<true, RATIOS, _>(phase, frequency, modulation, out, |p, dt| {
                    let value = 1.0 - 4.0 * (p - 0.5).abs();
                    let shifted_phase = if p < 0.5 { p + 0.5 } else { p - 0.5 };
                    // The slope jumps by +8 at the trough and -8 at the peak.
                    (value + 4.0 * (poly_blamp(p, dt) - poly_blamp(shifted_phase, dt))) as f32
                });
            }
            (SoundWave::Sawtooth, false) => {
                generate::<false, RATIOS, _>(phase, frequency, modulation, out, |p, _| {
                    (2.0 * p - 1.0) as f32
                });
            }
            (SoundWave::Sawtooth, true) => {    // --- with PolyBLEP bandlimiting
                generate::<true, RATIOS, _>(phase, frequency, modulation, out, |p, dt| {
                    (2.0 * p - 1.0 - poly_blep(p, dt)) as f32
                });
            }
        }
    }
}

/// Shared sample generation loop.
///
/// Legacy waveforms use the original phase increment. Bandlimited waveforms
/// only advance phase for finite, nonnegative frequencies below Nyquist.
#[inline]
fn generate<const BANDLIMITED: bool, const RATIOS: bool, F: Fn(f64, f64) -> f32>(phase: &mut f64, frequency: f64, modulation: Option<&[f32]>, out: &mut [f32], waveform: F) {

    let mut p = *phase;
    if BANDLIMITED && !(0.0..1.0).contains(&p) {
        p = 0.0;
    }

    match modulation {
        None => {
            let step = phase_increment::<BANDLIMITED>(frequency);

            for sample in out.iter_mut() {
                *sample = waveform(p, step);
                p += step;
                if p >= 1.0 { p -= 1.0; }
            }
        }

        Some(buffer) => {
            assert_eq!(buffer.len(), out.len(), "Modulation and output buffers must have equal lengths");
            for (sample, &m) in out.iter_mut().zip(buffer.iter()) {
                let modulated = if RATIOS { frequency * f64::from(m) } else { voltage_to_frequency(frequency, m) };
                let step = phase_increment::<BANDLIMITED>(modulated);
                *sample = waveform(p, step);
                p += step;
                if p >= 1.0 { p -= 1.0; }
            }
        }
    }

    *phase = p;
}

#[inline]
fn phase_increment<const BANDLIMITED: bool>(frequency: f64) -> f64 {
    let step = frequency * DT;
    if BANDLIMITED && !(0.0..0.5).contains(&step) { 0.0 } else { step }
}


/// Convert voltage signal into frequency values in ``Hz``
#[inline]
pub fn voltage_to_frequency(base_frequency: f64, voltage: f32) -> f64 {
    const OCTAVES_PER_VOLT: f32 = 1.0;

    base_frequency * (voltage * OCTAVES_PER_VOLT).exp2() as f64
}

/// Polynomial bandlimited step correction.
///
/// p: normalized phase in [0, 1)
/// dt: instantaneous phase increment
#[inline]
fn poly_blep(p: f64, dt: f64) -> f64 {
    if p < dt {
        let t = p / dt;
        t + t - t * t - 1.0
    } else if p > 1.0 - dt {
        let t = (p - 1.0) / dt;
        t * t + t + t + 1.0
    } else {
        0.0
    }
}

/// Phase integral of the PolyBLAMP residual for a two-unit step.
#[inline]
fn poly_blamp(p: f64, dt: f64) -> f64 {
    let t = if p < dt {
        1.0 - p / dt
    } else if p > 1.0 - dt {
        1.0 + (p - 1.0) / dt
    } else {
        return 0.0;
    };
    (dt * (1.0 / 3.0)) * t * t * t
}
