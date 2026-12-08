// SPDX-License-Identifier: MIT

use super::{particles::Field, *};

#[test]
fn a_glitch_waits_a_second_after_the_last_one() {
    assert!(glitch_allowed(5, None));
    assert!(!glitch_allowed(GLITCH_GAP_MICROS - 1, Some(0)));
    assert!(glitch_allowed(GLITCH_GAP_MICROS, Some(0)));
}

#[test]
fn a_glitch_cycles_its_frames_then_ends() {
    assert_eq!(glitch_class(0), Some("glitch-1"));
    assert_eq!(glitch_class(GLITCH_FRAME_MICROS), Some("glitch-2"));
    assert_eq!(glitch_class(GLITCH_FRAME_MICROS * 3), Some("glitch-1"));
    assert_eq!(glitch_class(GLITCH_MICROS), None);
    assert_eq!(glitch_class(-1), None);
    let frames = GLITCH_MICROS / GLITCH_FRAME_MICROS;
    assert!(frames <= 6, "one short burst");
}

#[test]
fn particles_drift_up_and_come_back_at_the_bottom() {
    let mut field = Field::new(7);
    let start: Vec<f64> = field.particles.iter().map(|particle| particle.y).collect();
    field.advance(0.05);
    for (before, particle) in start.iter().zip(&field.particles) {
        assert!(
            particle.y < *before || particle.y > 1.0,
            "moved up or wrapped"
        );
    }
    for _ in 0..2_000 {
        field.advance(0.1);
    }
    for particle in &field.particles {
        assert!((-0.03..=1.03).contains(&particle.y), "{}", particle.y);
        assert!((0.0..1.0).contains(&particle.x));
    }
}

#[test]
fn a_long_pause_moves_the_dots_only_one_short_step() {
    let mut paused = Field::new(3);
    let mut stepped = Field::new(3);
    paused.advance(60.0);
    stepped.advance(0.1);
    assert_eq!(paused.particles, stepped.particles);
}
