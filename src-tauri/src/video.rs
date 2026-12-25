use std::{
    io::{self, Read},
    process::ChildStdout,
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
};

// A single private pipe per receiver. Pull one access unit at a time so a
// suspended WebView cannot accumulate unbounded video in the IPC queue.
pub struct Video<R = ChildStdout> {
    pipe: Mutex<R>,
    sender: OnceLock<[u8; 32]>,
    ended: AtomicBool,
}

impl<R: Read> Video<R> {
    pub fn new(pipe: R) -> Self {
        Self {
            pipe: Mutex::new(pipe),
            sender: OnceLock::new(),
            ended: AtomicBool::new(false),
        }
    }

    pub fn sender(&self) -> Option<&[u8; 32]> {
        self.sender.get().filter(|_| !self.ended())
    }

    pub fn ended(&self) -> bool {
        self.ended.load(Ordering::Acquire)
    }

    pub fn next_frame(&self) -> io::Result<Vec<u8>> {
        let mut pipe = self
            .pipe
            .try_lock()
            .map_err(|_| io::ErrorKind::WouldBlock)?;
        if self.ended() {
            return Ok(Vec::new());
        }
        let result = self.read_frame(&mut pipe);
        if !matches!(&result, Ok(frame) if !frame.is_empty()) {
            self.ended.store(true, Ordering::Release);
        }
        result
    }

    fn read_frame(&self, pipe: &mut R) -> io::Result<Vec<u8>> {
        if self.sender.get().is_none() {
            let mut key = [0; 32];
            pipe.read_exact(&mut key)?;
            if key == [0; 32] {
                return Err(io::ErrorKind::InvalidData.into());
            }
            self.sender.set(key).unwrap();
        }
        let mut length = [0; 4];
        pipe.read_exact(&mut length)?;
        let size = u32::from_le_bytes(length) as usize;
        if size == 0 {
            return Ok(Vec::new());
        }
        if !(5..=32 * 1024 * 1024 + 1024).contains(&size) {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let mut frame = vec![0; size];
        pipe.read_exact(&mut frame)?;
        if !frame.starts_with(&[0, 0, 0, 1]) {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(frame)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_video_reaches_the_webview_and_end_invalidates_the_sender() {
        let data = [&[7; 32][..], &[5, 0, 0, 0, 0, 0, 0, 1, 0x65, 0, 0, 0, 0]].concat();
        let video = Video::new(data.as_slice());
        assert!(video.sender().is_none());
        assert_eq!(video.next_frame().unwrap(), [0, 0, 0, 1, 0x65]);
        assert_eq!(video.sender(), Some(&[7; 32]));
        assert!(video.next_frame().unwrap().is_empty());
        assert!(video.ended());
        assert!(video.sender().is_none());
    }
    #[test]
    fn invalid_or_truncated_data_retires_the_stream() {
        for tail in [
            &[255u8; 4][..],
            &[5, 0, 0, 0, 1],
            &[5, 0, 0, 0, 0, 1, 2, 3, 4],
        ] {
            let data = [&[1; 32][..], tail].concat();
            let video = Video::new(data.as_slice());
            assert!(video.next_frame().is_err());
            assert!(video.ended());
            assert!(video.sender().is_none());
        }
        assert!(Video::new(&[0; 32][..]).next_frame().is_err());
    }
}
