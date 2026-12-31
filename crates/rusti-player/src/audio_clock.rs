//! Utilidades puras de reloj musical (BPM, offset, beats y steps) para juegos de ritmo.

pub const MIN_BPM: f64 = 20.0;
pub const MAX_BPM: f64 = 600.0;
pub const MAX_OFFSET_MS: f64 = 60_000.0;

pub fn clamp_bpm(bpm: f64) -> f64 {
    if bpm.is_finite() && bpm > 0.0 {
        bpm.clamp(MIN_BPM, MAX_BPM)
    } else {
        0.0
    }
}

pub fn clamp_offset_ms(offset_ms: f64) -> f64 {
    if offset_ms.is_finite() {
        offset_ms.clamp(-MAX_OFFSET_MS, MAX_OFFSET_MS)
    } else {
        0.0
    }
}

pub fn secs_to_ms(secs: f64) -> f64 {
    if secs.is_finite() { (secs * 1000.0).max(0.0) } else { 0.0 }
}

/// Calcula el beat continuo actual (`0.0` en `offset_ms`). Si `bpm <= 0`, devuelve `0.0`.
pub fn beat_from_pos_ms(pos_ms: f64, bpm: f64, offset_ms: f64) -> f64 {
    if !pos_ms.is_finite() || !bpm.is_finite() || bpm <= 0.0 {
        return 0.0;
    }
    let off = if offset_ms.is_finite() { offset_ms } else { 0.0 };
    ((pos_ms - off) / 60_000.0) * bpm
}

/// Calcula el step continuo actual (4 steps por beat = semicorcheas, estándar en juegos de ritmo).
pub fn step_from_pos_ms(pos_ms: f64, bpm: f64, offset_ms: f64) -> f64 {
    beat_from_pos_ms(pos_ms, bpm, offset_ms) * 4.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn beat_and_step_math_matches_rhythm_timing() {
        // 120 BPM = 2 beats/sec = 500 ms per beat, 125 ms per step.
        assert!((beat_from_pos_ms(1000.0, 120.0, 0.0) - 2.0).abs() < 1e-6);
        assert!((step_from_pos_ms(1000.0, 120.0, 0.0) - 8.0).abs() < 1e-6);
        // Offset shifts beat 0 forward by 250 ms.
        assert!((beat_from_pos_ms(750.0, 120.0, 250.0) - 1.0).abs() < 1e-6);
        assert!((step_from_pos_ms(375.0, 120.0, 250.0) - 1.0).abs() < 1e-6);
        // Negative beat before offset is preserved cleanly for countdowns.
        assert!((beat_from_pos_ms(0.0, 120.0, 500.0) + 1.0).abs() < 1e-6);
        assert_eq!(beat_from_pos_ms(1000.0, 0.0, 0.0), 0.0);
    }
}
