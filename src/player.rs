use crate::stream::Stream;
use std::ffi::{CString, c_char};
unsafe extern "C" {
    fn bm_open(url: *const c_char, volume: f32);
    fn bm_stop();
    fn bm_speed(speed: f32);
    fn bm_time() -> f64;
    fn bm_duration() -> f64;
    fn bm_state() -> i32;
    fn bm_pause(pause: i32);
    fn bm_volume(v: f32);
    #[allow(dead_code)]
    fn bm_fixture_output_volume() -> f32;
    fn bm_seek(t: f64);
    fn bm_seek_exact(t: f64);
    fn bm_seek_mini_exact(t: f64);
    fn bm_seek_mini_pending() -> i32;
}
#[derive(Default)]
pub struct Player {
    stream: Option<Stream>,
    pub paused: bool,
    pub seconds: f64,
    pub duration: f64,
    pub volume: f32,
    output_multiplier: Option<f32>,
    pub started: bool,
}
impl Player {
    pub fn speed(&self, v: f32) {
        unsafe { bm_speed(v) }
    }
    pub fn loaded(&self) -> bool {
        self.stream.is_some()
    }
    pub fn open(&mut self, s: Stream, hold: bool) {
        let url = CString::new(s.url.as_str()).unwrap();
        unsafe {
            bm_open(url.as_ptr(), self.output_volume());
            bm_pause((self.paused || hold).into());
        }
        self.stream = Some(s);
    }
    pub fn stop(&mut self) {
        unsafe {
            bm_stop();
        }
        self.stream = None;
        self.output_multiplier = None;
        self.seconds = 0.;
        self.duration = 0.;
        self.paused = false;
        self.started = false;
    }
    pub fn poll(&mut self) -> i32 {
        unsafe {
            self.seconds = bm_time().max(0.);
            self.duration = bm_duration().max(0.);
            bm_state()
        }
    }
    pub fn release_start_hold(&self) {
        unsafe {
            bm_pause(self.paused.into());
        }
    }
    pub fn toggle(&mut self) {
        self.paused = !self.paused;
        unsafe { bm_pause(self.paused.into()) }
    }
    pub fn toggle_with_hold(&mut self, hold: bool) {
        if hold {
            self.paused = !self.paused;
        } else {
            self.toggle();
        }
    }
    pub fn volume(&mut self, v: f32) {
        self.volume = v.clamp(0., 1.);
        unsafe { bm_volume(self.output_volume()) }
    }
    #[allow(dead_code)]
    pub fn fixture_output_volume(&self) -> f32 {
        unsafe { bm_fixture_output_volume() }
    }

    fn output_volume(&self) -> f32 {
        self.volume * self.output_multiplier.unwrap_or(1.)
    }
    #[allow(dead_code)]
    pub fn set_output_multiplier(&mut self, factor: Option<f32>) {
        self.output_multiplier = factor.filter(|v| v.is_finite() && (0. ..=1.).contains(v));
        unsafe { bm_volume(self.output_volume()) }
    }
    #[allow(dead_code)] // The standalone stream example uses the ordinary scrubbing seek.
    pub fn seek_exact(&self, seconds: f64) {
        unsafe { bm_seek_exact(seconds) }
    }
    #[allow(dead_code)]
    pub fn mini_seek_exact(&self, seconds: f64) {
        unsafe { bm_seek_mini_exact(seconds) };
    }
    #[allow(dead_code)]
    pub fn mini_seek_pending(&self) -> bool {
        unsafe { bm_seek_mini_pending() != 0 }
    }
    pub fn seek(&self, fraction: f64) {
        if self.duration > 0. {
            unsafe { bm_seek(self.duration * fraction.clamp(0., 1.)) }
        }
    }
}
