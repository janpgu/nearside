//! Bounded hand-off of captured PCM to a reader that may stall.
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::sync::watch;

pub const SAMPLE_RATE: u32 = 44_100;
/// Bytes in one interleaved 16-bit stereo frame.
pub const FRAME: usize = 4;
// 250 ms. A returning reader needs only the newest audio, because the video
// recorded during its stall was not replayed either.
const LIMIT: usize = SAMPLE_RATE as usize * FRAME / 4;
const ABANDONED: Duration = Duration::from_secs(10);

/// The WebView matches on `code`. Messages are for people only.
#[derive(Debug, PartialEq, serde::Serialize)]
#[serde(tag = "code", content = "message", rename_all = "camelCase")]
pub enum AudioError {
    /// The recording stopped or its mirror disconnected.
    Ended,
    Failed(&'static str),
}

#[derive(Default)]
struct Backlog {
    pcm: Vec<u8>,
    last_read: Option<Instant>,
}

impl Backlog {
    /// Drops the oldest frames over the limit. Returns false once the reader
    /// has been gone for too long to be a passing stall.
    fn push(&mut self, pcm: &[u8], now: Instant) -> bool {
        self.pcm.extend_from_slice(pcm);
        let excess = self.pcm.len().saturating_sub(LIMIT);
        self.pcm.drain(..excess.next_multiple_of(FRAME));
        now.duration_since(*self.last_read.get_or_insert(now)) < ABANDONED
    }

    fn take(&mut self, now: Instant) -> Vec<u8> {
        self.last_read = Some(now);
        std::mem::take(&mut self.pcm)
    }
}

pub struct Writer {
    backlog: Arc<Mutex<Backlog>>,
    tick: watch::Sender<()>,
}

pub struct Reader {
    backlog: Arc<Mutex<Backlog>>,
    tick: watch::Receiver<()>,
}

pub fn channel() -> (Writer, Reader) {
    let backlog = Arc::<Mutex<Backlog>>::default();
    let (tx, rx) = watch::channel(());
    (
        Writer {
            backlog: backlog.clone(),
            tick: tx,
        },
        Reader { backlog, tick: rx },
    )
}

impl Writer {
    /// Wakes the reader even without audio, so it can notice that its
    /// recording ended. Returns false when capture should stop.
    pub fn push(&self, pcm: &[u8]) -> bool {
        let active = self.backlog.lock().unwrap().push(pcm, Instant::now());
        self.tick.send_replace(());
        active && !self.tick.is_closed()
    }
}

impl Reader {
    /// Everything captured since the last read, possibly empty. None after
    /// the writer has gone.
    pub async fn next(&mut self) -> Option<Vec<u8>> {
        self.tick.changed().await.ok()?;
        Some(self.backlog.lock().unwrap().take(Instant::now()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stall_keeps_only_the_newest_whole_frames() {
        let mut backlog = Backlog::default();
        let now = Instant::now();
        let frames: Vec<u8> = (0..LIMIT as u32 / 2).flat_map(u32::to_le_bytes).collect();
        for chunk in frames.chunks(441 * FRAME) {
            assert!(backlog.push(chunk, now));
            assert!(backlog.pcm.len() <= LIMIT);
        }
        assert_eq!(backlog.take(now), frames[frames.len() - LIMIT..]);
        assert!(backlog.take(now).is_empty());
    }

    #[test]
    fn only_a_long_absence_abandons_the_reader() {
        let mut backlog = Backlog::default();
        let start = Instant::now();
        assert!(backlog.push(&[], start));
        assert!(backlog.push(&[0; FRAME], start + Duration::from_secs(9)));
        backlog.take(start + Duration::from_secs(9));
        assert!(backlog.push(&[0; FRAME], start + Duration::from_secs(18)));
        assert!(!backlog.push(&[0; FRAME], start + Duration::from_secs(19)));
    }

    #[tokio::test]
    async fn a_late_reader_gets_one_batch_and_silence_still_wakes_it() {
        let (writer, mut reader) = channel();
        for sample in 0..100 {
            assert!(writer.push(&[sample; FRAME]));
            assert!(writer.push(&[]));
        }
        let batch = reader.next().await.unwrap();
        assert_eq!(batch.len(), 100 * FRAME);
        assert_eq!(batch[..FRAME], [0; FRAME]);
        assert!(writer.push(&[]));
        assert_eq!(reader.next().await, Some(Vec::new()));
    }

    #[tokio::test]
    async fn either_side_can_end_the_stream() {
        let (writer, mut reader) = channel();
        writer.push(&[7; FRAME]);
        drop(writer);
        assert_eq!(reader.next().await, Some(vec![7; FRAME]));
        assert_eq!(reader.next().await, None);

        let (writer, reader) = channel();
        drop(reader);
        assert!(!writer.push(&[]));
    }

    #[test]
    fn errors_carry_a_stable_code_for_the_webview() {
        assert_eq!(
            serde_json::to_value(AudioError::Ended).unwrap(),
            serde_json::json!({ "code": "ended" })
        );
        assert_eq!(
            serde_json::to_value(AudioError::Failed("No audio.")).unwrap(),
            serde_json::json!({ "code": "failed", "message": "No audio." })
        );
    }
}
