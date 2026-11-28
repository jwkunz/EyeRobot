//! Many pictures, one after another (requirement F-2). This is only the order of
//! things; the caller says how one picture is done.
use std::sync::atomic::{AtomicBool, Ordering};

use serde::Serialize;

/// Why one picture was not done.
pub enum Failure {
    /// The user asked to stop, so the rest are left alone too.
    Cancelled,
    /// This picture could not be done. The others still can.
    Failed(String),
}

/// News about one picture of a batch.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct News {
    pub index: usize,
    /// "working", "saved", "failed" or "cancelled".
    pub state: &'static str,
    /// Where it was saved, or what went wrong.
    pub detail: String,
}

#[derive(Debug, Default, PartialEq, Serialize)]
pub struct Summary {
    pub saved: usize,
    pub failed: usize,
    /// Left undone because the user stopped.
    pub cancelled: usize,
}

impl Summary {
    /// How a finished batch is announced.
    pub fn announcement(&self) -> String {
        let pictures = |n| format!("{n} {}", if n == 1 { "picture" } else { "pictures" });
        let saved = format!("{} saved to Pictures/EyeRobot", pictures(self.saved));
        match self.failed {
            0 => format!("{saved}."),
            failed => format!("{saved}, {} failed.", pictures(failed)),
        }
    }
}

/// Does `count` pictures in turn. `one` returns where a picture was saved.
pub fn run(
    count: usize,
    cancel: &AtomicBool,
    mut one: impl FnMut(usize) -> Result<String, Failure>,
    mut tell: impl FnMut(News),
) -> Summary {
    let mut summary = Summary::default();
    for index in 0..count {
        let mut news = |state, detail| {
            tell(News {
                index,
                state,
                detail,
            })
        };
        let outcome = if cancel.load(Ordering::Relaxed) {
            Err(Failure::Cancelled)
        } else {
            news("working", String::new());
            one(index)
        };
        match outcome {
            Ok(saved) => {
                summary.saved += 1;
                news("saved", saved);
            }
            Err(Failure::Failed(why)) => {
                summary.failed += 1;
                news("failed", why);
            }
            Err(Failure::Cancelled) => {
                cancel.store(true, Ordering::Relaxed);
                summary.cancelled += 1;
                news("cancelled", String::new());
            }
        }
    }
    summary
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_failure_does_not_stop_the_rest() {
        let mut told = Vec::new();
        let summary = run(
            3,
            &AtomicBool::new(false),
            |i| match i {
                1 => Err(Failure::Failed("damaged".into())),
                _ => Ok(format!("out-{i}")),
            },
            |news| told.push((news.index, news.state)),
        );
        assert_eq!(
            summary,
            Summary {
                saved: 2,
                failed: 1,
                cancelled: 0
            }
        );
        assert_eq!(
            told,
            [
                (0, "working"),
                (0, "saved"),
                (1, "working"),
                (1, "failed"),
                (2, "working"),
                (2, "saved")
            ]
        );
    }

    #[test]
    fn a_batch_is_announced_in_words() {
        let summary = |saved, failed| Summary {
            saved,
            failed,
            cancelled: 0,
        };
        assert_eq!(
            summary(1, 0).announcement(),
            "1 picture saved to Pictures/EyeRobot."
        );
        assert_eq!(
            summary(0, 2).announcement(),
            "0 pictures saved to Pictures/EyeRobot, 2 pictures failed."
        );
    }

    #[test]
    fn cancelling_leaves_the_rest_alone() {
        let mut started = Vec::new();
        let mut told = Vec::new();
        let summary = run(
            4,
            &AtomicBool::new(false),
            |i| {
                started.push(i);
                match i {
                    0 => Ok("out".into()),
                    _ => Err(Failure::Cancelled),
                }
            },
            |news| told.push((news.index, news.state)),
        );
        assert_eq!(
            summary,
            Summary {
                saved: 1,
                failed: 0,
                cancelled: 3
            }
        );
        assert_eq!(started, [0, 1]);
        assert_eq!(told.last(), Some(&(3, "cancelled")));
    }
}
