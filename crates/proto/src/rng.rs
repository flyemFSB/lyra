use rand::Rng;

pub trait JsRng {
    fn next_f64(&mut self) -> f64;
}

#[derive(Debug, Clone)]
pub struct Mulberry32 {
    state: u32,
}

impl Mulberry32 {
    #[must_use]
    pub const fn new(seed: u32) -> Self {
        Self { state: seed }
    }
}

impl JsRng for Mulberry32 {
    fn next_f64(&mut self) -> f64 {
        self.state = self.state.wrapping_add(0x6d2b_79f5);
        let mut t = self.state;
        t = (t ^ (t >> 15)).wrapping_mul(t | 1);
        t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 0b0011_1101));
        f64::from(t ^ (t >> 14)) / 4_294_967_296.0
    }
}

#[derive(Debug, Clone, Default)]
pub struct OsRng;

impl JsRng for OsRng {
    fn next_f64(&mut self) -> f64 {
        rand::thread_rng().r#gen::<f64>()
    }
}

pub(crate) fn ri(rng: &mut impl JsRng, min: i64, max: i64) -> i64 {
    (rng.next_f64() * ((max - min + 1) as f64)).floor() as i64 + min
}

pub(crate) fn js_round(x: f64) -> i64 {
    (x + 0.5).floor() as i64
}
