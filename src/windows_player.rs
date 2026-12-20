use crate::stream::Stream;
use std::sync::{
    Arc,
    atomic::{AtomicI32, Ordering},
};
use windows::{
    Foundation::{TimeSpan, TypedEventHandler, Uri},
    Media::{
        Core::MediaSource,
        Playback::{MediaPlaybackState, MediaPlayer, MediaPlayerFailedEventArgs},
    },
    core::{IInspectable, Result},
};

#[derive(Default)]
pub struct Player {
    inner: Option<MediaPlayer>,
    stream: Option<Stream>,
    state: Arc<AtomicI32>,
    rate: f32,
    pub volume: f32,
    pub seconds: f64,
    pub duration: f64,
    pub paused: bool,
    pub started: bool,
    held: bool,
}
impl Player {
    pub fn loaded(&self) -> bool {
        self.stream.is_some()
    }
    pub fn speed(&mut self, rate: f32) {
        self.rate = rate;
        if let Some(p) = &self.inner {
            let _ = p
                .PlaybackSession()
                .and_then(|s| s.SetPlaybackRate(rate as f64));
        }
    }
    fn create(&self, url: &str) -> Result<MediaPlayer> {
        let p = MediaPlayer::new()?;
        p.SetAutoPlay(false)?;
        p.SetVolume(self.volume as f64)?;
        let ended = self.state.clone();
        p.MediaEnded(&TypedEventHandler::<MediaPlayer, IInspectable>::new(
            move |_, _| {
                ended.store(2, Ordering::Release);
                Ok(())
            },
        ))?;
        let failed = self.state.clone();
        p.MediaFailed(
            &TypedEventHandler::<MediaPlayer, MediaPlayerFailedEventArgs>::new(move |_, _| {
                failed.store(-1, Ordering::Release);
                Ok(())
            }),
        )?;
        p.SetSource(&MediaSource::CreateFromUri(&Uri::CreateUri(&url.into())?)?)?;
        if !self.paused && !self.held {
            p.Play()?;
        }
        Ok(p)
    }
    pub fn open(&mut self, s: Stream, hold: bool) {
        self.held = hold;
        self.state = Arc::default();
        match self.create(&s.url) {
            Ok(p) => self.inner = Some(p),
            Err(_) => self.state.store(-1, Ordering::Release),
        }
        self.stream = Some(s);
    }
    pub fn stop(&mut self) {
        if let Some(p) = self.inner.take() {
            let _ = p.Pause();
            let _ = p.Close();
        }
        self.stream = None;
        self.state = Arc::default();
        self.started = false;
        self.seconds = 0.;
        self.duration = 0.;
        self.paused = false;
        self.held = false;
    }
    pub fn toggle(&mut self) {
        self.paused = !self.paused;
        if let Some(p) = &self.inner {
            let _ = if self.paused || self.held {
                p.Pause()
            } else {
                p.Play()
            };
        }
    }
    pub fn toggle_with_hold(&mut self, hold: bool) {
        if hold {
            self.paused = !self.paused;
        } else {
            self.toggle();
        }
    }
    pub fn release_start_hold(&mut self) {
        if self.held {
            self.held = false;
            if let Some(p) = &self.inner {
                let _ = if self.paused { p.Pause() } else { p.Play() };
            }
        }
    }
    pub fn volume(&mut self, v: f32) {
        self.volume = v.clamp(0., 1.);
        if let Some(p) = &self.inner {
            let _ = p.SetVolume(self.volume as f64);
        }
    }
    pub fn seek(&self, f: f64) {
        if let Some(p) = &self.inner {
            let _ = p.PlaybackSession().and_then(|s| {
                s.SetPosition(TimeSpan {
                    Duration: (self.duration * f.clamp(0., 1.) * 1e7) as i64,
                })
            });
        }
    }
    pub fn poll(&mut self) -> i32 {
        let event = self.state.load(Ordering::Acquire);
        if event != 0 {
            return event;
        }
        let Some(p) = &self.inner else { return 0 };
        let Ok(s) = p.PlaybackSession() else {
            return -1;
        };
        self.seconds = s.Position().map_or(0., |v| v.Duration as f64 / 1e7);
        self.duration = s.NaturalDuration().map_or(0., |v| v.Duration as f64 / 1e7);
        match s.PlaybackState() {
            Ok(MediaPlaybackState::Playing) => {
                if !self.started && self.rate > 0. {
                    let _ = s.SetPlaybackRate(self.rate as f64);
                }
                self.paused = false;
                1
            }
            Ok(MediaPlaybackState::Paused) => {
                if self.started {
                    self.paused = true
                }
                3
            }
            _ => 3,
        }
    }
}
