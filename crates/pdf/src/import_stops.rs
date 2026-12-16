//! The stops an axial or radial shading was made from, read back from its function.
//!
//! A gradient is written as a function of its axis: a ramp between each pair of stops, straight
//! (an exponent of 1) or bent by the pair's midpoint (another exponent, from either end), the
//! ramps joined where the stops are. Sampling its colour as RGB and keeping the samples a line
//! doesn't reproduce finds those stops only where the colour is RGB and the midpoints centred: a
//! CMYK, Lab or spot ramp isn't straight as RGB, and a bent ramp isn't straight at all, so a
//! gradient of three stops came in as dozens. Here the function is read in its own components:
//! its joins are the stops, and each ramp between two joins is checked to be one ramp (every
//! component changing by the same share), its midpoint where that share is one half.

/// How far a component may stray from a ramp and still be read as on it (1.5 of 255 levels).
const TOLERANCE: f32 = 1.5 / 255.0;
/// A step between the two sides of a join larger than this is two stops at one place.
const STEP: f32 = 8.0 / 255.0;
/// Even spans the axis is sampled in.
const SPANS: usize = 512;
/// A sample where the function turns by more than this (the second difference of a component)
/// may be a join.
const TURN: f32 = 2e-4;
/// The most stops read back; a function with more joins is sampled instead.
const MAX_STOPS: usize = 256;
/// The range a midpoint is kept in (as the Gradient panel keeps it).
const MIDPOINTS: std::ops::RangeInclusive<f32> = 0.13..=0.87;

/// One stop read back from a shading's function.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct AuthoredStop {
    /// Where on the axis (0..=1) to read the stop's colour: a hair inside its ramp at a step.
    pub at: f32,
    /// Where on the axis the stop is.
    pub offset: f32,
    /// The midpoint of the ramp to the next stop (0.5 for the last).
    pub midpoint: f32,
}

type Sample = (f32, Vec<f32>);

/// The stops the function `at` (axis position 0..=1 → components) was made from. `None`: it
/// isn't ramps between joins (a sampled picture, a calculator function), has components outside
/// 0..=1 by more than a little (Lab), or has too many joins; the caller samples it instead.
pub(crate) fn authored_stops(at: &dyn Fn(f32) -> Option<Vec<f32>>) -> Option<Vec<AuthoredStop>> {
    let samples = sample(at)?;
    let mut joins = vec![Join { left: samples.first()?.clone(), right: samples.first()?.clone(), stepped: false }];
    joins.extend(inner_joins(at, &samples)?);
    joins.push(Join { left: samples.last()?.clone(), right: samples.last()?.clone(), stepped: false });
    if joins.len() > MAX_STOPS {
        return None;
    }
    let mut stops: Vec<AuthoredStop> = Vec::with_capacity(joins.len() + 2);
    for (k, join) in joins.iter().enumerate() {
        let offset = round6((join.left.0 + join.right.0) / 2.0);
        // The ramp from this join to the next.
        let (midpoint, between) = match joins.get(k + 1) {
            Some(next) => match ramp(at, &join.right, &next.left)? {
                Ramp::Midpoint(m) => (m, vec![]),
                Ramp::Bent(places) => {
                    let (t0, t1) = (join.right.0, next.left.0);
                    (0.5, places.into_iter().map(|u| t0 + (t1 - t0) * u).collect())
                }
            },
            None => (0.5, vec![]),
        };
        if join.stepped {
            stops.push(AuthoredStop { at: join.left.0, offset, midpoint: 0.5 });
        }
        stops.push(AuthoredStop { at: join.right.0, offset, midpoint });
        stops.extend(between.into_iter().map(|t| AuthoredStop { at: t, offset: round6(t), midpoint: 0.5 }));
    }
    (stops.len() <= MAX_STOPS).then_some(stops)
}

/// Where two ramps meet: the function just before and just after (the same sample, but at a step).
struct Join {
    left: Sample,
    right: Sample,
    stepped: bool,
}

fn round6(v: f32) -> f32 {
    (v * 1e6).round() / 1e6
}

fn distance(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).fold(0.0f32, |m, (x, y)| m.max((x - y).abs()))
}

/// `a + (b - a) * u`, per component.
fn lerp(a: &[f32], b: &[f32], u: f32) -> Vec<f32> {
    a.iter().zip(b).map(|(x, y)| x + (y - x) * u).collect()
}

/// `at(t)` when it is components like the first sample's.
fn value(at: &dyn Fn(f32) -> Option<Vec<f32>>, t: f32, len: usize) -> Option<Vec<f32>> {
    at(t).filter(|v| v.len() == len && v.iter().all(|c| c.is_finite() && (-0.01..=1.01).contains(c)))
}

/// `at` at [`SPANS`] even spans of the axis.
fn sample(at: &dyn Fn(f32) -> Option<Vec<f32>>) -> Option<Vec<Sample>> {
    let len = at(0.0).filter(|v| !v.is_empty())?.len();
    (0..=SPANS).map(|i| i as f32 / SPANS as f32).map(|t| Some((t, value(at, t, len)?))).collect()
}

/// How much the function turns at sample `i`: the second difference there.
fn turn(samples: &[Sample], i: usize) -> f32 {
    let (Some(a), Some(b), Some(c)) = (i.checked_sub(1).and_then(|h| samples.get(h)), samples.get(i), samples.get(i + 1)) else { return 0.0 };
    a.1.iter().zip(&b.1).zip(&c.1).fold(0.0f32, |m, ((x, y), z)| m.max((x - 2.0 * y + z).abs()))
}

/// The joins between the ends: where the function turns sharply at one place (a ramp, even a bent
/// one, turns a little everywhere), found between the samples by the meeting of the lines on its
/// two sides, or as a step.
fn inner_joins(at: &dyn Fn(f32) -> Option<Vec<f32>>, samples: &[Sample]) -> Option<Vec<Join>> {
    let n = samples.len();
    let turns: Vec<f32> = (0..n).map(|i| turn(samples, i)).collect();
    let quiet = |i: Option<usize>, than: f32| i.and_then(|i| turns.get(i)).is_none_or(|t| t * 4.0 < than);
    let sharp: Vec<bool> = turns.iter().enumerate().map(|(i, &t)| t > TURN && quiet(i.checked_sub(2), t) && quiet(i.checked_add(2), t)).collect();
    let mut out = vec![];
    let mut i = 1;
    while i + 1 < n {
        if !sharp.get(i).copied().unwrap_or(false) {
            i += 1;
            continue;
        }
        let lo = i;
        while sharp.get(i + 1).copied().unwrap_or(false) && i + 2 < n {
            i += 1;
        }
        let hi = i;
        i += 1;
        // The lines through the two samples on each side.
        let (l0, l1, r0, r1) = (samples.get(lo - 1)?, samples.get(lo)?, samples.get(hi)?, samples.get(hi + 1)?);
        let h = (l1.0 - l0.0).max(1e-9);
        let jump = distance(&l1.1, &r0.1);
        if lo < hi && jump > STEP && jump > 4.0 * (distance(&l0.1, &l1.1) + distance(&r0.1, &r1.1)) {
            // A step: closed in on by halving.
            let (mut a, mut b) = (l1.clone(), r0.clone());
            for _ in 0..24 {
                let t = (a.0 + b.0) / 2.0;
                if t <= a.0 || t >= b.0 {
                    break;
                }
                let v = value(at, t, a.1.len())?;
                if distance(&v, &a.1) <= distance(&v, &b.1) { a = (t, v) } else { b = (t, v) }
            }
            out.push(Join { left: a, right: b, stepped: true });
            continue;
        }
        // Where the two lines meet, by the component whose slope changes most.
        let slopes = |a: &Sample, b: &Sample| -> Vec<f32> { a.1.iter().zip(&b.1).map(|(x, y)| (y - x) / h).collect() };
        let (sl, sr) = (slopes(l0, l1), slopes(r0, r1));
        let (c, change) =
            sl.iter().zip(&sr).map(|(a, b)| a - b).enumerate().fold((0, 0.0f32), |m, (c, d)| if d.abs() > m.1.abs() { (c, d) } else { m });
        if change.abs() < 1e-6 {
            continue;
        }
        let t = (r0.1.get(c)? - l1.1.get(c)? + sl.get(c)? * l1.0 - sr.get(c)? * r0.0) / change;
        if !t.is_finite() || t < l1.0 - h || t > r0.0 + h {
            return None;
        }
        let t = t.clamp(l1.0, r0.0);
        let v = value(at, t, l1.1.len())?;
        out.push(Join { left: (t, v.clone()), right: (t, v), stepped: false });
    }
    Some(out)
}

/// The ramp between samples `lo` and `hi` (two joins' facing sides), when the samples between
/// them are one ramp: every component the same share `g` of the way from its value at `lo` to its
/// value at `hi`, `g` straight, or bent as an exponent bends it from either end. The midpoint is
/// where `g` is one half; a gradient's midpoint keeps a ramp that is bent a little, and stops
/// between the two keep one that is bent more.
fn ramp(at: &dyn Fn(f32) -> Option<Vec<f32>>, a: &Sample, b: &Sample) -> Option<Ramp> {
    let span = b.0 - a.0;
    if span <= 0.0 {
        return None;
    }
    let delta: Vec<f32> = a.1.iter().zip(&b.1).map(|(x, y)| y - x).collect();
    let norm: f32 = delta.iter().map(|d| d * d).sum();
    let inside: Vec<Sample> = (1..32).map(|k| k as f32 / 32.0).map(|u| Some((u, value(at, a.0 + span * u, a.1.len())?))).collect::<Option<_>>()?;
    if norm < TOLERANCE * TOLERANCE {
        // One colour from end to end.
        return inside.iter().all(|s| distance(&s.1, &a.1) <= TOLERANCE).then_some(Ramp::Midpoint(0.5));
    }
    // The share of the way a value is, and whether every component agrees on it.
    let share = |v: &[f32]| -> Option<f32> {
        let g = v.iter().zip(&a.1).zip(&delta).map(|((c, c0), d)| (c - c0) * d).sum::<f32>() / norm;
        (distance(&lerp(&a.1, &b.1, g), v) <= TOLERANCE).then_some(g)
    };
    let curve: Vec<(f32, f32)> = inside.iter().map(|s| Some((s.0, share(&s.1)?))).collect::<Option<_>>()?;
    // Where the share is one half, by bisection (the share rises along a ramp).
    let (mut u0, mut u1) = (0.0f32, 1.0f32);
    for _ in 0..24 {
        let u = (u0 + u1) / 2.0;
        if share(&at(a.0 + span * u)?)? < 0.5 { u0 = u } else { u1 = u }
    }
    let m = (u0 + u1) / 2.0;
    let straight = |u: f32| u;
    let from_start = |u: f32| u.powf(0.5f32.ln() / m.ln());
    let from_end = |u: f32| 1.0 - (1.0 - u).powf(0.5f32.ln() / (1.0 - m).ln());
    // A gradient's own midpoint: straight to the half-way colour at the midpoint, straight on.
    let through = |u: f32| if u < m { 0.5 * u / m } else { 0.5 + 0.5 * (u - m) / (1.0 - m) };
    let scale = delta.iter().fold(0.0f32, |s, d| s.max(d.abs())).max(TOLERANCE);
    let fits = |f: &dyn Fn(f32) -> f32| curve.iter().all(|&(u, g)| ((f(u) - g) * scale).abs() <= TOLERANCE);
    if fits(&straight) {
        return Some(Ramp::Midpoint(0.5));
    }
    // (Twice the tolerance: three levels of 255 between a curve and the two lines of a midpoint.)
    let near = curve.iter().all(|&(u, g)| ((through(u) - g) * scale).abs() <= 2.0 * TOLERANCE);
    if MIDPOINTS.contains(&m) && near {
        return Some(Ramp::Midpoint(m));
    }
    // Bent more than a midpoint bends: the stops' own colours stay at its ends, with as few
    // places between them as keep the curve.
    let bent: &dyn Fn(f32) -> f32 = if fits(&from_start) {
        &from_start
    } else if fits(&from_end) {
        &from_end
    } else {
        return None;
    };
    let mut places = vec![];
    let m = m.clamp(0.01, 0.99);
    split(bent, 0.0, m, scale, 0, &mut places);
    places.push(m);
    split(bent, m, 1.0, scale, 0, &mut places);
    Some(Ramp::Bent(places))
}

/// How a ramp gets from one stop to the next.
enum Ramp {
    /// Straight through the half-way colour at this midpoint.
    Midpoint(f32),
    /// Along a curve, kept by stops at these places between the two (0..1, ascending).
    Bent(Vec<f32>),
}

/// The places between `u0` and `u1` where `f` must be pinned for straight lines to keep it.
fn split(f: &dyn Fn(f32) -> f32, u0: f32, u1: f32, scale: f32, depth: u32, out: &mut Vec<f32>) {
    let mid = (u0 + u1) / 2.0;
    let strays = [0.25f32, 0.5, 0.75].iter().any(|k| {
        let u = u0 + (u1 - u0) * k;
        ((f(u) - (f(u0) + (f(u1) - f(u0)) * k)) * scale).abs() > TOLERANCE
    });
    if strays && depth < 5 {
        split(f, u0, mid, scale, depth + 1, out);
        out.push(mid);
        split(f, mid, u1, scale, depth + 1, out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A function of ramps: `stops` as (offset, components, exponent of the ramp to the next,
    /// bent from its end rather than its start).
    fn ramps(stops: Vec<(f32, Vec<f32>, f32, bool)>) -> impl Fn(f32) -> Option<Vec<f32>> {
        move |t: f32| {
            let k = stops.windows(2).position(|w| t <= w[1].0).unwrap_or(stops.len() - 2);
            let (a, b) = (&stops[k], &stops[k + 1]);
            let u = ((t - a.0) / (b.0 - a.0).max(1e-9)).clamp(0.0, 1.0);
            let g = if a.3 { 1.0 - (1.0 - u).powf(a.2) } else { u.powf(a.2) };
            Some(lerp(&a.1, &b.1, g))
        }
    }

    fn offsets(stops: &[AuthoredStop]) -> Vec<f32> {
        stops.iter().map(|s| (s.offset * 1e4).round() / 1e4).collect()
    }

    #[test]
    fn straight_cmyk_ramps_give_back_their_stops() {
        // Not straight as RGB: sampled as RGB these four stops were dozens.
        let f = ramps(vec![
            (0.0, vec![1.0, 1.0, 0.0, 0.0], 1.0, false),
            (0.326531, vec![0.9, 0.3, 0.95, 0.3], 1.0, false),
            (0.637755, vec![0.0, 0.0, 1.0, 0.0], 1.0, false),
            (1.0, vec![0.0, 1.0, 1.0, 0.0], 1.0, false),
        ]);
        let stops = authored_stops(&f).unwrap();
        assert_eq!(offsets(&stops), [0.0, 0.3265, 0.6378, 1.0], "{stops:?}");
        assert!(stops.iter().all(|s| s.midpoint == 0.5), "{stops:?}");
    }

    #[test]
    fn a_ramp_bent_a_little_is_two_stops_and_a_midpoint() {
        for (exponent, from_end) in [(1.03286f32, false), (0.97, false), (1.04, true)] {
            let f = ramps(vec![(0.0, vec![0.0, 0.2, 1.0], exponent, from_end), (1.0, vec![1.0, 0.8, 0.0], 1.0, false)]);
            let want = if from_end { 1.0 - 0.5f32.powf(1.0 / exponent) } else { 0.5f32.powf(1.0 / exponent) };
            let stops = authored_stops(&f).unwrap();
            assert_eq!(stops.len(), 2, "{exponent} {from_end}: {stops:?}");
            assert!((stops[0].midpoint - want).abs() < 2e-3, "{exponent} {from_end}: {} not {want}", stops[0].midpoint);
        }
    }

    /// A gradient's midpoint draws two straight halves: a ramp bent more than that keeps its two
    /// stops and gets a few places between them, the half-way colour's among them, and straight
    /// lines through those stay on the curve.
    #[test]
    fn a_ramp_bent_a_lot_keeps_its_curve_with_a_few_stops_between() {
        for (exponent, from_end) in [(2.0f32, false), (0.8, false), (1.9094, true), (5.0, false)] {
            let f = ramps(vec![(0.0, vec![0.0, 0.2, 1.0], exponent, from_end), (1.0, vec![1.0, 0.8, 0.0], 1.0, false)]);
            let stops = authored_stops(&f).unwrap();
            assert!((3..=24).contains(&stops.len()), "{exponent} {from_end}: {} stops", stops.len());
            assert_eq!((stops[0].offset, stops[stops.len() - 1].offset), (0.0, 1.0));
            assert!(stops.windows(2).all(|w| w[0].offset < w[1].offset && w[0].midpoint == 0.5), "{stops:?}");
            for w in stops.windows(2) {
                for k in [0.25f32, 0.5, 0.75] {
                    let t = w[0].at + (w[1].at - w[0].at) * k;
                    let line = lerp(&f(w[0].at).unwrap(), &f(w[1].at).unwrap(), k);
                    assert!(distance(&line, &f(t).unwrap()) <= 2.0 * TOLERANCE, "{exponent} {from_end} at {t}");
                }
            }
        }
    }

    #[test]
    fn a_step_is_two_stops_at_one_place() {
        let f = |t: f32| Some(if t < 0.4 { vec![1.0, 0.0, 0.0] } else { vec![0.0, 0.0, 1.0] });
        let stops = authored_stops(&f).unwrap();
        assert_eq!(offsets(&stops), [0.0, 0.4, 0.4, 1.0], "{stops:?}");
        assert!(stops[1].at < 0.4 && stops[2].at >= 0.4, "{stops:?}");
    }

    #[test]
    fn something_other_than_ramps_is_left_to_sampling() {
        // A wave, a ramp whose components don't keep step, Lab components, a failing function.
        assert_eq!(authored_stops(&|t: f32| Some(vec![(t * 20.0).sin() * 0.5 + 0.5])), None);
        assert_eq!(authored_stops(&|t: f32| Some(vec![t, t * t * t])), None);
        assert_eq!(authored_stops(&|t: f32| Some(vec![50.0 + t, 0.0, 0.0])), None);
        assert_eq!(authored_stops(&|t: f32| (t < 0.5).then(|| vec![t])), None);
        assert_eq!(authored_stops(&|_| Some(vec![f32::NAN])), None);
        assert_eq!(authored_stops(&|_| Some(vec![])), None);
    }

    #[test]
    fn a_flat_function_is_its_two_ends() {
        let stops = authored_stops(&|_| Some(vec![0.25, 0.5])).unwrap();
        assert_eq!(offsets(&stops), [0.0, 1.0]);
    }
}
