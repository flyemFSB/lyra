use std::fmt::Write as _;

use crate::cipher::{fingerprint_edt, md5_hex, random_string_with, rsa_oaep_sha256_base64};
use crate::consts::FP_RSA_PUBLIC;
use crate::error::{Error, Result};
use crate::rng::{JsRng, OsRng, js_round, ri};

const WIN_W: i64 = 750;
const WIN_H: i64 = 500;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Simulate {
    pub edt: String,
    pub sid: String,
}

#[derive(Debug, Clone, Copy)]
pub struct SimInputs<'a> {
    pub mid: &'a str,
    pub userid: &'a str,
    pub dfid: &'a str,
    pub webgl: &'a str,
    pub ts_millis: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Draw {
    pub sentinel: u32,
    pub key: String,
    pub points: i64,
    pub start: (f64, f64),
    pub end: (f64, f64),
}

impl Draw {
    pub fn take(rng: &mut impl JsRng) -> Self {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let sentinel = 0xffff_ffff_u32 - (rng.next_f64() * 20.0).floor() as u32;
        let mut key = md5_hex(random_string_with(rng, 16).as_bytes());
        key.truncate(16);
        let points = ri(rng, 30, 60);
        #[allow(clippy::cast_precision_loss)]
        let start = (ri(rng, 200, 600) as f64, ri(rng, 200, 500) as f64);
        #[allow(clippy::cast_precision_loss)]
        let end = (ri(rng, 500, 700) as f64, ri(rng, 80, 150) as f64);
        Self {
            sentinel,
            key,
            points,
            start,
            end,
        }
    }
}

pub fn simulate(rng: &mut impl JsRng, inputs: &SimInputs<'_>) -> Result<Simulate> {
    if inputs.webgl.is_empty() {
        return Err(Error::Invalid("webgl 指纹不可为空".to_owned()));
    }
    let draw = Draw::take(rng);
    let data = edt_events(rng, draw.sentinel, draw.start, draw.end, draw.points);

    let plaintext = format!(
        "mid={};userid={};dfid={};webgl={};webdriver=0;ts={};data={data}",
        or_zero(inputs.mid),
        or_zero(inputs.userid),
        or_zero(inputs.dfid),
        inputs.webgl,
        inputs.ts_millis,
    );

    Ok(Simulate {
        edt: fingerprint_edt(&plaintext, &draw.key)?,
        sid: rsa_oaep_sha256_base64(draw.key.as_bytes(), FP_RSA_PUBLIC)?,
    })
}

pub fn simulate_now(inputs: &SimInputs<'_>) -> Result<Simulate> {
    #[allow(clippy::cast_possible_truncation)]
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64);
    let inputs = SimInputs {
        ts_millis: ts,
        ..*inputs
    };
    simulate(&mut OsRng, &inputs)
}

fn or_zero(s: &str) -> &str {
    if s.is_empty() { "0" } else { s }
}

#[must_use]
pub fn edt_events(rng: &mut impl JsRng, sentinel: u32, start: (f64, f64), end: (f64, f64), points: i64) -> String {
    let points = points.max(1);
    let mut out = String::with_capacity(points as usize * 48 + 512);
    let mut ts: i64 = 0;
    let mut ei: i64 = 0;

    push_event(&mut out, '5', 0, 0, None);
    push_event(&mut out, '5', i64::from(sentinel), 0, None);
    push_event(&mut out, '5', 0, 0, None);
    push_event(&mut out, '5', i64::from(sentinel), 0, None);

    ts += ri(rng, 5, 20);
    push_event(&mut out, '6', ts, ei, Some((WIN_W, WIN_H)));
    push_event(&mut out, '6', i64::from(sentinel), ei, Some((WIN_W, WIN_H)));
    ei += 1;

    for _ in 0..3 {
        ts += ri(rng, 80, 600);
        push_event(&mut out, '5', ts, ei, None);
        push_event(&mut out, '5', i64::from(sentinel), ei, None);
        ei += 1;
    }

    let path = bezier_path(rng, start.0, start.1, end.0, end.1, points);
    let mut si: i64 = 0;
    for (i, &(x, y)) in path.iter().enumerate() {
        let (xi, yi) = (js_round(x), js_round(y));
        ts += ri(rng, 8, 50);
        push_event(&mut out, '3', ts, si, Some((xi, yi)));
        push_event(&mut out, '3', i64::from(sentinel), si, Some((xi, yi)));

        if i > 0 && i % 12 == 0 {
            ts += ri(rng, 20, 60);
            push_event(&mut out, '5', ts, ei, None);
            push_event(&mut out, '5', i64::from(sentinel), ei, None);
            ei += 1;
        }
        si = (si + 1) % 2;
    }

    ts += ri(rng, 5, 30);
    #[allow(clippy::cast_precision_loss)]
    let (dx, dy) = (ri(rng, -5, 5) as f64, ri(rng, -5, 5) as f64);
    push_event(&mut out, '3', ts, 1, Some((js_round(end.0 + dx), js_round(end.1 + dy))));
    push_event(
        &mut out,
        '3',
        i64::from(sentinel),
        1,
        Some((js_round(end.0), js_round(end.1))),
    );
    out
}

fn push_event(out: &mut String, kind: char, t: i64, i: i64, coords: Option<(i64, i64)>) {
    if !out.is_empty() {
        out.push(':');
    }
    match coords {
        Some((x, y)) => {
            let _ = write!(out, "{kind},{t},{i},{x},{y}");
        }
        None => {
            let _ = write!(out, "{kind},{t},{i}");
        }
    }
}

#[must_use]
pub fn bezier_path(rng: &mut impl JsRng, sx: f64, sy: f64, ex: f64, ey: f64, n: i64) -> Vec<(f64, f64)> {
    let n = n.max(1);
    #[allow(clippy::cast_precision_loss)]
    let c1x = sx + (ex - sx) * 0.3 + ri(rng, -80, 80) as f64;
    #[allow(clippy::cast_precision_loss)]
    let c1y = sy + (ey - sy) * 0.2 + ri(rng, -60, 60) as f64;
    #[allow(clippy::cast_precision_loss)]
    let c2x = sx + (ex - sx) * 0.7 + ri(rng, -60, 60) as f64;
    #[allow(clippy::cast_precision_loss)]
    let c2y = sy + (ey - sy) * 0.8 + ri(rng, -40, 40) as f64;

    let mut pts = Vec::with_capacity(n as usize + 1);
    for i in 0..=n {
        #[allow(clippy::cast_precision_loss)]
        let t = i as f64 / n as f64;
        let u = 1.0 - t;
        let x = u * u * u * sx + 3.0 * u * u * t * c1x + 3.0 * u * t * t * c2x + t * t * t * ex;
        let y = u * u * u * sy + 3.0 * u * u * t * c1y + 3.0 * u * t * t * c2y + t * t * t * ey;
        let jitter = (3.0 - t * 2.5).max(0.5);
        pts.push((x + (rng.next_f64() - 0.5) * jitter, y + (rng.next_f64() - 0.5) * jitter));
    }
    pts
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::rng::Mulberry32;

    #[test]
    fn events_start_with_two_zero_type5_pairs() {
        let mut rng = Mulberry32::new(1);
        let s = edt_events(&mut rng, 0xffff_ffff, (0.0, 0.0), (1.0, 1.0), 1);
        assert!(s.starts_with("5,0,0:5,4294967295,0:5,0,0:5,4294967295,0:6,"), "{s}");
    }

    #[test]
    fn bezier_path_has_n_plus_one_points() {
        let mut rng = Mulberry32::new(2);
        assert_eq!(bezier_path(&mut rng, 0.0, 0.0, 10.0, 10.0, 7).len(), 8);
    }

    #[test]
    fn simulate_produces_decodable_output() {
        let mut rng = Mulberry32::new(3);
        let s = simulate(
            &mut rng,
            &SimInputs {
                mid: "123",
                userid: "456",
                dfid: "789",
                webgl: "111",
                ts_millis: 1,
            },
        )
        .unwrap();
        assert_ne!(s.edt, "");
        assert_ne!(s.sid, "");
    }

    #[test]
    fn simulate_rejects_an_empty_webgl() {
        let mut rng = Mulberry32::new(4);
        let error = simulate(
            &mut rng,
            &SimInputs {
                mid: "123",
                userid: "456",
                dfid: "789",
                webgl: "",
                ts_millis: 1,
            },
        )
        .unwrap_err();
        assert!(matches!(error, Error::Invalid(_)), "{error:?}");
    }
}
