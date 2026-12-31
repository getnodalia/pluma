//! The fitted FOGRA press models against the characterisation data they were fitted to.
//!
//! The patches below are rows of Fogra's characterisation data (Fogra, www.fogra.org; free use
//! and redistribution with Fogra named as the source). A model is Pluma's own: it matches the
//! patches within the tolerances stated here and is no Fogra profile.

use super::*;
use crate::cms::generic::{GenericCmyk, fogra39, fogra51, fogra52};
use crate::cms::lab::Lab;

/// `(C, M, Y, K in %, L*, a*, b*)` rows of FOGRA39, FOGRA51 and FOGRA52, absolute Lab (D50).
type Patch = (u8, u8, u8, u8, f32, f32, f32);

const FOGRA39_PATCHES: &[Patch] = &[
    (0, 0, 0, 0, 95.00, 0.00, -2.00),
    (100, 0, 0, 0, 55.00, -37.00, -50.00),
    (0, 100, 0, 0, 48.00, 74.00, -3.00),
    (0, 0, 100, 0, 89.00, -5.00, 93.00),
    (0, 0, 0, 100, 16.00, 0.00, 0.00),
    (100, 100, 0, 0, 24.00, 22.00, -46.00),
    (0, 100, 100, 0, 47.00, 68.00, 48.00),
    (100, 0, 100, 0, 50.00, -65.00, 27.00),
    (100, 100, 100, 0, 23.00, 0.00, 0.00),
    (100, 100, 100, 100, 8.71, -0.07, 2.06),
    (50, 0, 0, 0, 75.62, -16.48, -26.70),
    (0, 50, 0, 0, 71.23, 33.64, -7.30),
    (0, 0, 50, 0, 91.55, -4.00, 41.00),
    (0, 0, 0, 50, 61.82, 0.00, -1.16),
    (30, 30, 30, 0, 69.92, 4.08, 2.41),
    (70, 70, 70, 0, 38.53, 6.58, 3.87),
    (20, 20, 20, 20, 68.40, 2.06, 0.57),
    (0, 0, 0, 20, 82.79, 0.00, -1.69),
    (0, 0, 0, 80, 36.62, 0.00, -0.52),
];

const FOGRA51_PATCHES: &[Patch] = &[
    (0, 0, 0, 0, 95.00, 1.50, -6.00),
    (100, 0, 0, 0, 56.12, -34.90, -52.52),
    (0, 100, 0, 0, 48.06, 75.29, -5.18),
    (0, 0, 100, 0, 88.94, -4.04, 92.37),
    (0, 0, 0, 100, 16.00, 0.07, -0.33),
    (100, 100, 0, 0, 24.74, 21.12, -47.45),
    (0, 100, 100, 0, 47.99, 69.33, 45.87),
    (100, 0, 100, 0, 49.45, -65.93, 24.34),
    (100, 100, 100, 0, 23.26, -1.43, -1.68),
    (100, 100, 100, 100, 12.71, 0.53, 4.89),
    (50, 0, 0, 0, 75.02, -16.20, -29.84),
    (0, 50, 0, 0, 70.47, 36.07, -9.54),
    (0, 0, 50, 0, 91.62, -3.44, 39.94),
    (0, 0, 0, 50, 62.72, 0.31, -4.44),
    (30, 30, 30, 0, 68.15, 4.97, 0.52),
    (70, 70, 70, 0, 37.56, 6.18, 2.28),
    (20, 20, 20, 20, 67.10, 2.82, -1.15),
    (0, 0, 0, 20, 82.71, 0.94, -5.62),
    (0, 0, 0, 80, 37.53, -0.06, -2.55),
];

const FOGRA52_PATCHES: &[Patch] = &[
    (0, 0, 0, 0, 93.50, 2.50, -10.00),
    (100, 0, 0, 0, 58.70, -22.35, -48.12),
    (0, 100, 0, 0, 54.54, 60.07, -4.30),
    (0, 0, 100, 0, 87.66, -2.65, 72.38),
    (0, 0, 0, 100, 32.69, 1.24, 0.11),
    (100, 100, 0, 0, 38.47, 9.76, -31.96),
    (0, 100, 100, 0, 52.59, 55.96, 25.52),
    (100, 0, 100, 0, 51.97, -41.41, 11.25),
    (100, 100, 100, 0, 34.61, 0.58, -4.25),
    (100, 100, 100, 100, 26.36, 1.50, 1.35),
    (50, 0, 0, 0, 72.89, -12.97, -33.07),
    (0, 50, 0, 0, 69.73, 36.19, -9.91),
    (0, 0, 50, 0, 90.00, -2.61, 37.42),
    (0, 0, 0, 50, 60.65, 1.55, -5.23),
    (30, 30, 30, 0, 65.15, 5.33, -2.53),
    (70, 70, 70, 0, 43.21, 3.74, -3.16),
    (20, 20, 20, 20, 63.40, 3.77, -2.79),
    (0, 0, 0, 20, 79.36, 2.03, -8.10),
    (0, 0, 0, 80, 42.14, 1.38, -1.76),
];

fn check(params: crate::cms::generic::GenericCmykParams, patches: &[Patch], mean_max: f32, worst_max: f32) {
    let m = GenericCmyk::new(params);
    let (mut sum, mut worst) = (0.0f32, 0.0f32);
    for &(c, mm, y, k, l, a, b) in patches {
        let cmyk = [c, mm, y, k].map(|v| f32::from(v) / 100.0);
        let e = delta_e2000(m.to_lab_abs(cmyk), Lab::new(l, a, b));
        sum += e;
        worst = worst.max(e);
    }
    let mean = sum / patches.len() as f32;
    assert!(mean <= mean_max, "{}: mean ΔE2000 {mean} over {mean_max}", m.name());
    assert!(worst <= worst_max, "{}: worst ΔE2000 {worst} over {worst_max}", m.name());
}

#[test]
fn press_models_are_listed_and_resolve() {
    for n in [FOGRA39, FOGRA51, FOGRA52] {
        let p = profile(n).unwrap();
        assert_eq!(p.kind, ProfileKind::Cmyk);
        assert!(p.builtin);
        let cms = Cms::new(&ColorSettings { cmyk: n.into(), ..Default::default() }).unwrap();
        // The paper is the model's own paper, not the generic one.
        let white = cms.cmyk_to_lab([0.0; 4]);
        assert!((white.l - 93.0).abs() > 0.1 || n == FOGRA52, "{n} uses the generic paper");
        let icc = icc_bytes(n).unwrap();
        assert!(icc.get(36..40) == Some(b"acsp".as_slice()));
    }
}

#[test]
fn fitted_models_match_the_characterisation_patches() {
    // Measured over every patch of each file (`fit_report`): mean ΔE2000 1.9 to 2.4, worst 5.5 to
    // 6.7. A Neugebauer model without a dot-gain optical correction is not closer than that.
    check(fogra39(), FOGRA39_PATCHES, 2.5, 6.5);
    check(fogra51(), FOGRA51_PATCHES, 2.5, 6.5);
    check(fogra52(), FOGRA52_PATCHES, 3.0, 7.5);
}

/// Measure the fit against the whole data file (`FOGRA_DATA_DIR` has FOGRA39.txt…): prints the
/// mean and worst ΔE2000 over every patch. `cargo test -p pluma-color fit_report -- --ignored --nocapture`.
#[test]
#[ignore = "needs Fogra's data files"]
fn fit_report() {
    let Ok(dir) = std::env::var("FOGRA_DATA_DIR") else { return };
    for (file, p) in [("FOGRA39", fogra39()), ("FOGRA51", fogra51()), ("FOGRA52", fogra52())] {
        let text = std::fs::read_to_string(format!("{dir}/{file}.txt")).unwrap();
        let m = GenericCmyk::new(p);
        let (mut n, mut sum, mut worst, mut over3) = (0, 0.0f32, 0.0f32, 0);
        let mut in_data = false;
        for line in text.lines() {
            let f: Vec<&str> = line.split_whitespace().collect();
            match f.first().copied() {
                Some("BEGIN_DATA") => in_data = true,
                Some("END_DATA") => in_data = false,
                Some(_) if in_data => {
                    let v: Vec<f32> = f.iter().map(|s| s.parse().unwrap()).collect();
                    let n_cols = v.len();
                    let lab = Lab::new(v[n_cols - 3], v[n_cols - 2], v[n_cols - 1]);
                    let e = delta_e2000(m.to_lab_abs([v[1], v[2], v[3], v[4]].map(|x| x / 100.0)), lab);
                    n += 1;
                    sum += e;
                    worst = worst.max(e);
                    over3 += usize::from(e > 3.0);
                }
                _ => {}
            }
        }
        println!("{file}: {n} patches, mean {:.2}, worst {worst:.2}, over 3: {over3}", sum / n as f32);
    }
}
