//! Telling the system that a job is under way, so that it carries on when the app
//! is out of sight (requirement F-7), and saying how it ended.
use std::time::{Duration, Instant};

use tauri::AppHandle;

use crate::media;

/// The most often the notification is redrawn.
const PAUSE: Duration = Duration::from_secs(1);

/// One job. It ends when this is dropped, however that comes about.
pub struct Job<'a> {
    app: &'a AppHandle,
    /// Names the part being worked on, such as "Picture 2 of 5".
    part: String,
    told: Instant,
    summary: Option<String>,
}

impl<'a> Job<'a> {
    pub fn start(app: &'a AppHandle, doing: &str) -> Job<'a> {
        media::working(app, doing, 0, 0);
        Job {
            app,
            part: doing.to_owned(),
            told: Instant::now(),
            summary: None,
        }
    }

    /// What is being worked on now.
    pub fn part(&mut self, part: String) {
        media::working(self.app, &part, 0, 0);
        self.part = part;
    }

    pub fn progress(&mut self, done: usize, total: usize) {
        if self.told.elapsed() < PAUSE && done < total {
            return;
        }
        self.told = Instant::now();
        let text = format!("{} · {}%", self.part, done * 100 / total.max(1));
        media::working(self.app, &text, done, total);
    }

    /// How the job ended, to be announced if nobody is looking.
    pub fn finish(mut self, summary: String) {
        self.summary = Some(summary);
    }
}

impl Drop for Job<'_> {
    fn drop(&mut self) {
        media::idle(self.app, self.summary.as_deref());
    }
}
