use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

/// Exact Data Contract matching `apps/esim-ui/src/bridge/engine_client.ts` (`SignalMetrics`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SignalMetrics {
    pub avg: f64,
    pub rms: f64,
    pub min: f64,
    pub max: f64,
    #[serde(rename = "tMin", default)]
    pub t_min: f64,
    #[serde(rename = "tMax", default)]
    pub t_max: f64,
    pub ripple_pp: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub overshoot_pct: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thd_pct: Option<f64>,
}

/// Binary-ready decimated waveform chunk matching `EngineClient` (`WaveformBinaryChunk`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WaveformBinaryChunk {
    pub signal: String,
    pub mode: String,
    pub point_count: usize,
    pub time: Vec<f64>,
    pub values: Vec<f32>,
}

/// Exact Phase 2 FFT Data Contract (`FftSpectrum`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FftSpectrum {
    pub signal: String,
    pub frequencies: Vec<f64>,
    pub magnitudes: Vec<f32>,
    pub fundamental_hz: f64,
    pub thd_pct: f64,
}

/// Compute metrics over the entire slice of signal samples.
pub fn compute_metrics(values: &[f32]) -> SignalMetrics {
    if values.is_empty() {
        return SignalMetrics {
            avg: 0.0,
            rms: 0.0,
            min: 0.0,
            max: 0.0,
            t_min: 0.0,
            t_max: 0.0,
            ripple_pp: 0.0,
            overshoot_pct: None,
            thd_pct: None,
        };
    }

    let mut sum = 0.0_f64;
    let mut sum_sq = 0.0_f64;
    let mut min = f64::INFINITY;
    let mut max = f64::NEG_INFINITY;

    for &v in values {
        let vf = v as f64;
        sum += vf;
        sum_sq += vf * vf;
        if vf < min {
            min = vf;
        }
        if vf > max {
            max = vf;
        }
    }

    let n = values.len() as f64;
    SignalMetrics {
        avg: sum / n,
        rms: (sum_sq / n).sqrt(),
        min,
        max,
        t_min: 0.0,
        t_max: 0.0,
        ripple_pp: max - min,
        overshoot_pct: None,
        thd_pct: None,
    }
}

/// Compute metrics over a time window `[t_start, t_end]` using time-weighted
/// Trapezoidal integration for `avg` and `rms` (exact for variable-step / EventQueue data).
/// When `t_start` is `None`, defaults to the second half of the simulation (steady-state window).
/// Also computes `overshoot_pct` and `thd_pct` (when sufficient AC samples exist).
pub fn compute_metrics_window(
    time: &[f64],
    values: &[f32],
    t_start: Option<f64>,
    t_end: Option<f64>,
) -> SignalMetrics {
    let n = time.len().min(values.len());
    if n == 0 {
        return compute_metrics(&[]);
    }

    let t_first = time[0];
    let t_last = time[n - 1];
    let start = t_start.unwrap_or(t_first + 0.5 * (t_last - t_first));
    let end = t_end.unwrap_or(t_last);

    let i_start = time[..n].partition_point(|&t| t < start);
    let i_end = time[..n].partition_point(|&t| t <= end);

    let (t_slice, v_slice) = if i_start < i_end {
        (&time[i_start..i_end], &values[i_start..i_end])
    } else {
        (&time[..n], &values[..n])
    };

    let mut m = if t_slice.len() >= 2 {
        let total_dt = t_slice[t_slice.len() - 1] - t_slice[0];
        if total_dt > 0.0 {
            let mut area = 0.0_f64;
            let mut sq_area = 0.0_f64;
            let mut min = f64::INFINITY;
            let mut max = f64::NEG_INFINITY;
            let mut t_min = t_slice[0];
            let mut t_max = t_slice[0];

            for (&t, &v) in t_slice.iter().zip(v_slice.iter()) {
                let vf = v as f64;
                if vf < min {
                    min = vf;
                    t_min = t;
                }
                if vf > max {
                    max = vf;
                    t_max = t;
                }
            }

            for i in 0..(t_slice.len() - 1) {
                let dt_i = t_slice[i + 1] - t_slice[i];
                if dt_i <= 0.0 {
                    continue;
                }
                let x0 = v_slice[i] as f64;
                let x1 = v_slice[i + 1] as f64;
                area += 0.5 * (x0 + x1) * dt_i;
                sq_area += ((x0 * x0 + x0 * x1 + x1 * x1) / 3.0) * dt_i;
            }

            SignalMetrics {
                avg: area / total_dt,
                rms: (sq_area / total_dt).max(0.0).sqrt(),
                min,
                max,
                t_min,
                t_max,
                ripple_pp: max - min,
                overshoot_pct: None,
                thd_pct: None,
            }
        } else {
            let mut fallback = compute_metrics(v_slice);
            fallback.t_min = t_slice[0];
            fallback.t_max = t_slice[0];
            fallback
        }
    } else {
        let mut fallback = compute_metrics(v_slice);
        if let Some(&t0) = t_slice.first() {
            fallback.t_min = t0;
            fallback.t_max = t0;
        }
        fallback
    };

    // Overshoot relative to steady-state average using global waveform maximum.
    // Suppress on AC / zero-mean waveforms (`|avg| < 0.05 * rms`) to avoid exploding percentages.
    let global_max = values[..n]
        .iter()
        .copied()
        .map(f64::from)
        .fold(f64::NEG_INFINITY, f64::max);
    if m.rms > 1e-12 && m.avg.abs() >= 0.05 * m.rms && global_max.is_finite() {
        let overshoot = ((global_max - m.avg) / m.avg.abs() * 100.0).max(0.0);
        m.overshoot_pct = Some(overshoot);
    }

    // Compute real THD (%) via Radix-2 FFT when window has enough samples and non-zero AC ripple
    if v_slice.len() >= 64 && m.ripple_pp > 1e-9 {
        let fft = compute_fft("", time, values, Some(start), Some(end));
        if fft.fundamental_hz > 0.0 && fft.thd_pct.is_finite() {
            m.thd_pct = Some(fft.thd_pct);
        }
    }

    m
}

/// Real Radix-2 FFT with Uniform Resampling (for Event-Driven variable steps) and Hann Window.
/// Computes single-sided amplitude spectrum, fundamental frequency (Hz), and THD (%).
pub fn compute_fft(
    signal: &str,
    time: &[f64],
    values: &[f32],
    t_start: Option<f64>,
    t_end: Option<f64>,
) -> FftSpectrum {
    let n = time.len().min(values.len());
    if n < 4 {
        return FftSpectrum {
            signal: signal.to_string(),
            frequencies: Vec::new(),
            magnitudes: Vec::new(),
            fundamental_hz: 0.0,
            thd_pct: 0.0,
        };
    }

    let t_first = time[0];
    let t_last = time[n - 1];
    let start = t_start
        .unwrap_or(t_first + 0.5 * (t_last - t_first))
        .max(t_first);
    let end = t_end.unwrap_or(t_last).min(t_last);
    let duration = end - start;
    if duration <= 0.0 {
        return FftSpectrum {
            signal: signal.to_string(),
            frequencies: Vec::new(),
            magnitudes: Vec::new(),
            fundamental_hz: 0.0,
            thd_pct: 0.0,
        };
    }

    let i_start = time[..n].partition_point(|&t| t < start);
    let i_end = time[..n].partition_point(|&t| t <= end);
    let raw_count = i_end.saturating_sub(i_start);
    if raw_count < 4 {
        return FftSpectrum {
            signal: signal.to_string(),
            frequencies: Vec::new(),
            magnitudes: Vec::new(),
            fundamental_hz: 0.0,
            thd_pct: 0.0,
        };
    }

    // Choose power-of-2 FFT size (capped at 65,536 for real-time responsiveness)
    let mut fft_n = 1usize;
    while fft_n * 2 <= raw_count && fft_n < 65_536 {
        fft_n *= 2;
    }
    if fft_n < 8 {
        fft_n = 8;
    }

    // Uniform linear resampling across [start, end)
    let dt_uniform = duration / (fft_n as f64);
    let fs = 1.0 / dt_uniform;
    let mut samples = vec![0.0_f64; fft_n];
    let mut cursor = i_start.min(n - 1);
    let mut mean = 0.0_f64;

    for (k, slot) in samples.iter_mut().enumerate() {
        let tk = start + (k as f64) * dt_uniform;
        while cursor + 1 < n && time[cursor + 1] < tk {
            cursor += 1;
        }
        let val = if cursor + 1 < n {
            let t0 = time[cursor];
            let t1 = time[cursor + 1];
            let span = t1 - t0;
            if span > 1e-18 {
                let alpha = ((tk - t0) / span).clamp(0.0, 1.0);
                (values[cursor] as f64) * (1.0 - alpha) + (values[cursor + 1] as f64) * alpha
            } else {
                values[cursor] as f64
            }
        } else {
            values[cursor] as f64
        };
        *slot = val;
        mean += val;
    }
    mean /= fft_n as f64;

    // Apply Hann window to AC component (keep DC separately at bin 0)
    let mut re = vec![0.0_f64; fft_n];
    let mut im = vec![0.0_f64; fft_n];
    let mut win_sum = 0.0_f64;
    let denom = (fft_n - 1).max(1) as f64;
    for i in 0..fft_n {
        let w = 0.5 * (1.0 - (2.0 * PI * (i as f64) / denom).cos());
        re[i] = (samples[i] - mean) * w;
        win_sum += w;
    }

    // Iterative Cooley-Tukey Radix-2 FFT
    radix2_fft(&mut re, &mut im);

    let half = fft_n / 2;
    let scale = if win_sum > 0.0 { 2.0 / win_sum } else { 0.0 };
    let mut frequencies = Vec::with_capacity(half + 1);
    let mut magnitudes = Vec::with_capacity(half + 1);

    frequencies.push(0.0);
    magnitudes.push(mean.abs() as f32);

    let mut fund_bin = 0usize;
    let mut fund_mag = 0.0_f64;

    for k in 1..=half {
        let f = (k as f64) * fs / (fft_n as f64);
        let mag = (re[k] * re[k] + im[k] * im[k]).sqrt() * scale;
        frequencies.push(f);
        magnitudes.push(mag as f32);
        if mag > fund_mag {
            fund_mag = mag;
            fund_bin = k;
        }
    }

    let fundamental_hz = if fund_bin > 0 {
        frequencies[fund_bin]
    } else {
        0.0
    };

    // THD (%) across harmonics h = 2..=40 (guard against overlapping fundamental Hann main lobe)
    let thd_pct = if fund_bin > 0 && fund_mag > 1e-12 {
        let mut harmonic_sq_sum = 0.0_f64;
        let min_harmonic_bin = fund_bin + 2;
        for h in 2..=40 {
            let center = fund_bin * h;
            if center > half {
                break;
            }
            if center < min_harmonic_bin {
                continue;
            }
            let peak = if fund_bin <= 2 {
                magnitudes[center] as f64
            } else {
                let lo = center.saturating_sub(1).max(min_harmonic_bin);
                let hi = (center + 1).min(half);
                let mut p = 0.0_f64;
                for &m in &magnitudes[lo..=hi] {
                    let mf = m as f64;
                    if mf > p {
                        p = mf;
                    }
                }
                p
            };
            harmonic_sq_sum += peak * peak;
        }
        (harmonic_sq_sum.sqrt() / fund_mag) * 100.0
    } else {
        0.0
    };

    FftSpectrum {
        signal: signal.to_string(),
        frequencies,
        magnitudes,
        fundamental_hz,
        thd_pct,
    }
}

fn radix2_fft(re: &mut [f64], im: &mut [f64]) {
    let n = re.len();
    debug_assert!(n.is_power_of_two());

    // Bit-reversal permutation
    let mut j = 0usize;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }

    // Butterfly stages
    let mut len = 2usize;
    while len <= n {
        let half = len >> 1;
        let angle = -2.0 * PI / (len as f64);
        let wlen_re = angle.cos();
        let wlen_im = angle.sin();
        let mut i = 0;
        while i < n {
            let mut w_re = 1.0_f64;
            let mut w_im = 0.0_f64;
            for k in 0..half {
                let u_re = re[i + k];
                let u_im = im[i + k];
                let v_re = re[i + k + half] * w_re - im[i + k + half] * w_im;
                let v_im = re[i + k + half] * w_im + im[i + k + half] * w_re;
                re[i + k] = u_re + v_re;
                im[i + k] = u_im + v_im;
                re[i + k + half] = u_re - v_re;
                im[i + k + half] = u_im - v_im;
                let next_w_re = w_re * wlen_re - w_im * wlen_im;
                w_im = w_re * wlen_im + w_im * wlen_re;
                w_re = next_w_re;
            }
            i += len;
        }
        len <<= 1;
    }
}

/// Min-Max Decimation for 60 FPS Waveform rendering (supports 1,000,000+ points in < 5 ms).
/// Divides `[t_start, t_end]` into `pixel_width` buckets and emits `[min0, max0, min1, max1, ...]`.
/// Falls back to `"raw"` mode when the window has `<= pixel_width * 2` points.
pub fn decimate_minmax(
    signal: &str,
    time: &[f64],
    values: &[f32],
    t_start: f64,
    t_end: f64,
    pixel_width: usize,
) -> WaveformBinaryChunk {
    let n = time.len().min(values.len());
    if n == 0 || t_end < t_start || t_end < time[0] || t_start > time[n - 1] {
        return WaveformBinaryChunk {
            signal: signal.to_string(),
            mode: "raw".to_string(),
            point_count: 0,
            time: Vec::new(),
            values: Vec::new(),
        };
    }

    let lo = time[..n].partition_point(|&t| t < t_start);
    let hi = time[..n].partition_point(|&t| t <= t_end);
    // [V1.2-BE-2] Include 1 boundary sample before `t_start` and 1 after `t_end` so deep horizontal
    // zoom (even narrower than a single `dt` step) always has >= 2 points to draw a continuous line.
    let i_start = lo.saturating_sub(1);
    let i_end = (hi + 1).min(n);
    if i_start >= i_end {
        return WaveformBinaryChunk {
            signal: signal.to_string(),
            mode: "raw".to_string(),
            point_count: 0,
            time: Vec::new(),
            values: Vec::new(),
        };
    }

    let slice_t = &time[i_start..i_end];
    let slice_v = &values[i_start..i_end];
    let count = slice_t.len();

    if pixel_width == 0 || count <= pixel_width * 2 {
        return WaveformBinaryChunk {
            signal: signal.to_string(),
            mode: "raw".to_string(),
            point_count: count,
            time: slice_t.to_vec(),
            values: slice_v.to_vec(),
        };
    }

    let buckets = pixel_width;
    let mut out_time = Vec::with_capacity(buckets);
    let mut out_values = Vec::with_capacity(buckets * 2);

    for b in 0..buckets {
        let b_start = (b * count) / buckets;
        let b_end = (((b + 1) * count) / buckets).max(b_start + 1).min(count);
        let mut vmin = f32::INFINITY;
        let mut vmax = f32::NEG_INFINITY;
        for &v in &slice_v[b_start..b_end] {
            if v < vmin {
                vmin = v;
            }
            if v > vmax {
                vmax = v;
            }
        }
        let t_mid = 0.5 * (slice_t[b_start] + slice_t[b_end - 1]);
        out_time.push(t_mid);
        out_values.push(vmin);
        out_values.push(vmax);
    }

    WaveformBinaryChunk {
        signal: signal.to_string(),
        mode: "minmax".to_string(),
        point_count: out_time.len(),
        time: out_time,
        values: out_values,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_metrics_window_and_overshoot() {
        let time: Vec<f64> = (0..100).map(|i| i as f64 * 1e-4).collect();
        let mut vals = vec![10.0_f32; 100];
        vals[10] = 12.0;
        let m = compute_metrics_window(&time, &vals, None, None);
        assert!((m.avg - 10.0).abs() < 1e-6);
        assert!((m.ripple_pp).abs() < 1e-6);
        assert!((m.overshoot_pct.unwrap() - 20.0).abs() < 1e-4);
    }

    #[test]
    fn test_metrics_ac_zero_mean_overshoot_is_none() {
        // 50 Hz pure sine wave over 2 cycles [0, 0.04s] => avg ~ 0, rms ~ 10/sqrt(2)
        let n = 4000usize;
        let t_end = 0.04_f64;
        let time: Vec<f64> = (0..=n)
            .map(|i| t_end * (i as f64) / (n as f64))
            .collect();
        let vals: Vec<f32> = time
            .iter()
            .map(|&t| (10.0 * (2.0 * PI * 50.0 * t).sin()) as f32)
            .collect();

        let m = compute_metrics_window(&time, &vals, Some(0.0), Some(t_end));
        assert!(
            m.overshoot_pct.is_none(),
            "Expected overshoot_pct = None on zero-mean AC sine, got {:?}",
            m.overshoot_pct
        );

        // Verify DC step response still produces Some(...)
        let mut dc_vals = vec![12.0_f32; n + 1];
        dc_vals[500] = 15.0;
        let m_dc = compute_metrics_window(&time, &dc_vals, None, None);
        assert!(
            m_dc.overshoot_pct.is_some(),
            "Expected overshoot_pct = Some(...) on DC step response"
        );
        assert!((m_dc.overshoot_pct.unwrap() - 25.0).abs() < 1e-3);
    }

    #[test]
    fn test_decimate_minmax_preserves_extrema() {
        let n = 1000;
        let time: Vec<f64> = (0..n).map(|i| i as f64 * 1e-6).collect();
        let mut vals: Vec<f32> = (0..n).map(|i| (i as f32 * 0.1).sin()).collect();
        vals[123] = 5.0;
        vals[777] = -4.0;

        let chunk = decimate_minmax("vout", &time, &vals, 0.0, 1e-3, 100);
        assert_eq!(chunk.mode, "minmax");
        assert_eq!(chunk.point_count, 100);
        assert_eq!(chunk.time.len(), 100);
        assert_eq!(chunk.values.len(), 200);
        assert!(chunk.values.iter().any(|&v| (v - 5.0).abs() < 1e-6));
        assert!(chunk.values.iter().any(|&v| (v + 4.0).abs() < 1e-6));
    }

    #[test]
    fn test_fft_fundamental_and_thd_accuracy() {
        // 50 Hz fundamental (amp = 10.0) + 150 Hz 3rd harmonic (amp = 1.0) => exact THD = 10.0%
        let fs = 10_240.0;
        let n = 2048; // 0.2s = exact 10 cycles of 50Hz
        let time: Vec<f64> = (0..n).map(|i| i as f64 / fs).collect();
        let vals: Vec<f32> = time
            .iter()
            .map(|&t| {
                (10.0 * (2.0 * PI * 50.0 * t).sin() + 1.0 * (2.0 * PI * 150.0 * t).sin()) as f32
            })
            .collect();

        let fft = compute_fft("v_ac", &time, &vals, Some(0.0), Some((n - 1) as f64 / fs));
        assert!(
            (fft.fundamental_hz - 50.0).abs() < 1.0,
            "Expected 50 Hz, got {:.2} Hz",
            fft.fundamental_hz
        );
        assert!(
            (fft.thd_pct - 10.0).abs() < 0.5,
            "Expected ~10% THD, got {:.2}%",
            fft.thd_pct
        );
    }

    #[test]
    fn test_decimate_minmax_one_million_points() {
        let n = 1_000_000;
        let time: Vec<f64> = (0..n).map(|i| i as f64 * 1e-6).collect();
        let vals: Vec<f32> = (0..n).map(|i| (i % 100) as f32 * 0.1).collect();

        let chunk = decimate_minmax("big", &time, &vals, 0.0, 1.0, 1200);
        assert_eq!(chunk.mode, "minmax");
        assert_eq!(chunk.point_count, 1200);
        assert_eq!(chunk.values.len(), 2400);
        assert!((chunk.values[0] - 0.0).abs() < 1e-5);
        assert!((chunk.values[1] - 9.9).abs() < 1e-4);
    }

    #[test]
    fn test_decimate_minmax_deep_zoom_sub_dt_includes_boundary_points() {
        // [V1.2-BE-2] Samples spaced by dt = 100 us (0.0 ms, 0.1 ms, ..., 2.0 ms).
        let n = 21;
        let time: Vec<f64> = (0..n).map(|i| i as f64 * 100e-6).collect();
        let vals: Vec<f32> = (0..n).map(|i| i as f32 * 0.5).collect();

        // 1. Sub-dt zoom [1.340 ms, 1.341 ms] strictly between samples 13 (1.3 ms) and 14 (1.4 ms)
        //    -> 0 points strictly inside, must return 2 boundary points [1.3 ms, 1.4 ms]
        let chunk = decimate_minmax("vout", &time, &vals, 1.340e-3, 1.341e-3, 800);
        assert_eq!(chunk.mode, "raw");
        assert!(
            chunk.point_count >= 2,
            "Expected >= 2 boundary points on sub-dt zoom, got {}",
            chunk.point_count
        );
        assert_eq!(chunk.point_count, 2);
        assert!((chunk.time[0] - 1.3e-3).abs() < 1e-12);
        assert!((chunk.time[1] - 1.4e-3).abs() < 1e-12);

        // 2. Single-sample zoom [1.29 ms, 1.31 ms] (only 1.3 ms strictly inside)
        //    -> returns 3 points [1.2 ms, 1.3 ms, 1.4 ms] so line spans both edges
        let chunk_one = decimate_minmax("vout", &time, &vals, 1.29e-3, 1.31e-3, 800);
        assert_eq!(chunk_one.mode, "raw");
        assert_eq!(chunk_one.point_count, 3);
        assert!((chunk_one.time[0] - 1.2e-3).abs() < 1e-12);
        assert!((chunk_one.time[2] - 1.4e-3).abs() < 1e-12);

        // 3. Completely out-of-range zoom returns 0 points cleanly
        let chunk_oor = decimate_minmax("vout", &time, &vals, 5.0e-3, 6.0e-3, 800);
        assert_eq!(chunk_oor.point_count, 0);
    }

    #[test]
    fn test_metrics_window_t_min_t_max_cursor_snap() {
        // 50 Hz sine wave over [0, 0.04 s]:
        // - Over full window [0, 0.04]: max at t = 0.005 s (5 ms), min at t = 0.015 s (15 ms)
        // - Over sub-window [0.02, 0.04]: max at t = 0.025 s (25 ms), min at t = 0.035 s (35 ms)
        let n = 4000usize;
        let t_end = 0.04_f64;
        let time: Vec<f64> = (0..=n).map(|i| t_end * (i as f64) / (n as f64)).collect();
        let vals: Vec<f32> = time
            .iter()
            .map(|&t| (10.0 * (2.0 * PI * 50.0 * t).sin()) as f32)
            .collect();

        let m_full = compute_metrics_window(&time, &vals, Some(0.0), Some(t_end));
        assert!((m_full.max - 10.0).abs() < 1e-3);
        assert!((m_full.min + 10.0).abs() < 1e-3);
        assert!((m_full.t_max - 0.005).abs() < 2e-4 || (m_full.t_max - 0.025).abs() < 2e-4);
        assert!((m_full.t_min - 0.015).abs() < 2e-4 || (m_full.t_min - 0.035).abs() < 2e-4);

        let m_sub = compute_metrics_window(&time, &vals, Some(0.02), Some(0.04));
        assert!((m_sub.t_max - 0.025).abs() < 2e-4, "Expected tMax ~ 0.025s, got {:.6}s", m_sub.t_max);
        assert!((m_sub.t_min - 0.035).abs() < 2e-4, "Expected tMin ~ 0.035s, got {:.6}s", m_sub.t_min);

        // Verify JSON serialization uses exact camelCase keys `tMin` and `tMax`
        let json = serde_json::to_string(&m_sub).unwrap();
        assert!(json.contains("\"tMin\""), "Missing tMin in JSON: {}", json);
        assert!(json.contains("\"tMax\""), "Missing tMax in JSON: {}", json);
    }

    #[test]
    fn test_metrics_time_weighted_variable_step() {
        // Waveform: v(t) = 5.0 + 10.0 * sin(2*pi*50*t) over 1 full cycle [0, 0.02s]
        // Exact analytical: avg = 5.0, rms = sqrt(25 + 50) = sqrt(75) = 8.6602540378
        let t_end = 0.02_f64;
        let wave = |t: f64| -> f32 { (5.0 + 10.0 * (2.0 * PI * 50.0 * t).sin()) as f32 };

        // 1. Fixed-step grid (2000 uniform steps)
        let n_fixed = 2000usize;
        let t_fixed: Vec<f64> = (0..=n_fixed)
            .map(|i| t_end * (i as f64) / (n_fixed as f64))
            .collect();
        let v_fixed: Vec<f32> = t_fixed.iter().map(|&t| wave(t)).collect();

        // 2. Strongly non-uniform variable-step grid (dense in first half, 10x coarser in second half)
        let mut t_var = Vec::new();
        let mut t = 0.0_f64;
        while t < t_end {
            t_var.push(t);
            let dt = if t < 0.01 { 2e-6 } else { 20e-6 };
            t = (t + dt).min(t_end);
        }
        t_var.push(t_end);
        let v_var: Vec<f32> = t_var.iter().map(|&t| wave(t)).collect();

        let m_fixed = compute_metrics_window(&t_fixed, &v_fixed, Some(0.0), Some(t_end));
        let m_var = compute_metrics_window(&t_var, &v_var, Some(0.0), Some(t_end));

        let avg_diff_pct = (m_var.avg - m_fixed.avg).abs() / m_fixed.avg.abs() * 100.0;
        let rms_diff_pct = (m_var.rms - m_fixed.rms).abs() / m_fixed.rms.abs() * 100.0;

        assert!(
            avg_diff_pct < 0.05,
            "Variable-step avg={:.6} vs fixed-step avg={:.6} (diff {:.4}% >= 0.05%)",
            m_var.avg,
            m_fixed.avg,
            avg_diff_pct
        );
        assert!(
            rms_diff_pct < 0.05,
            "Variable-step rms={:.6} vs fixed-step rms={:.6} (diff {:.4}% >= 0.05%)",
            m_var.rms,
            m_fixed.rms,
            rms_diff_pct
        );
    }
}
