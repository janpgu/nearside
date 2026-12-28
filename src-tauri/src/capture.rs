use std::{
    fs::{self, File},
    io::{self, Write},
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

// The WebView never chooses a filesystem path. A repeated click in the same
// millisecond or an existing file must not overwrite an earlier capture.
fn create(dir: &Path, extension: &str) -> io::Result<(File, String)> {
    fs::create_dir_all(dir)?;
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    for suffix in 0..100 {
        let name = format!("Nearside-{timestamp}-{suffix:02}.{extension}");
        match File::create_new(dir.join(&name)) {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            result => return result.map(|file| (file, name)),
        }
    }
    Err(io::ErrorKind::AlreadyExists.into())
}

pub fn screenshot(dir: &Path, bytes: &[u8]) -> Result<String, &'static str> {
    if bytes.len() > 48 * 1024 * 1024
        || !bytes.starts_with(b"\x89PNG\r\n\x1a\n")
        || !bytes.ends_with(b"IEND\xaeB\x60\x82")
    {
        return Err("Cannot save this frame as a PNG.");
    }
    let (mut file, name) =
        create(dir, "png").map_err(|_| "Cannot create a screenshot in Pictures.")?;
    if file.write_all(bytes).and_then(|_| file.flush()).is_err() {
        drop(file);
        let _ = fs::remove_file(dir.join(&name));
        return Err("Cannot save screenshot. Check available disk space.");
    }
    Ok(name)
}

#[derive(Default)]
pub struct Recorder(Option<Recording>);

struct Recording {
    id: String,
    dir: PathBuf,
    output: Option<(File, String)>,
}

impl Recorder {
    pub fn begin(&mut self, dir: PathBuf) -> Result<String, &'static str> {
        if self.0.is_some() {
            return Err("Finish the current recording first.");
        }
        let id = getrandom::u64()
            .map_err(|_| "Cannot start recording.")?
            .to_string();
        self.0 = Some(Recording {
            id: id.clone(),
            dir,
            output: None,
        });
        Ok(id)
    }

    pub fn append(&mut self, id: &str, data: &[u8]) -> Result<(), &'static str> {
        let run = self
            .0
            .as_mut()
            .filter(|run| run.id == id)
            .ok_or("Recording ended.")?;
        if data.is_empty() || data.len() > 16 * 1024 * 1024 {
            return Err("Invalid recording chunk.");
        }
        if run.output.is_none() {
            let extension = if data.starts_with(&[0x1a, 0x45, 0xdf, 0xa3]) {
                "webm"
            } else if data.len() >= 16
                && &data[4..8] == b"ftyp"
                && u32::from_be_bytes(data[..4].try_into().unwrap()) >= 16
            {
                "mp4"
            } else {
                return Err("Expected WebM or MP4 video.");
            };
            run.output = Some(
                create(&run.dir, extension).map_err(|_| "Cannot create recording in Videos.")?,
            );
        }
        let (file, _) = run.output.as_mut().ok_or("No video file.")?;
        file.write_all(data)
            .map_err(|_| "Recording interrupted. Check available disk space.")
    }

    pub fn finish(&mut self, id: &str) -> Result<Option<String>, &'static str> {
        let run = self
            .0
            .take_if(|run| run.id == id)
            .ok_or("Recording ended.")?;
        if let Some((mut file, name)) = run.output {
            file.flush().map_err(|_| "Cannot finish recording.")?;
            // The first write can fail after creating the file.
            if file.metadata().is_ok_and(|m| m.len() == 0) {
                drop(file);
                let _ = fs::remove_file(run.dir.join(name));
                return Ok(None);
            }
            Ok(Some(name))
        } else {
            Ok(None)
        }
    }
}

pub struct Recordings<T> {
    // CloseRequested runs on the window thread. Never wait for disk I/O there.
    state: Mutex<Lifecycle<T>>,
    file: Mutex<Recorder>,
}

enum Lifecycle<T> {
    Idle,
    Active {
        id: String,
        stop: T,
        closing: Option<Instant>,
    },
    Exiting,
}

pub enum Close<T> {
    Exit,
    Stop(T),
    Wait,
    Confirm,
}

impl<T> Default for Recordings<T> {
    fn default() -> Self {
        Self {
            state: Mutex::new(Lifecycle::Idle),
            file: Mutex::default(),
        }
    }
}

impl<T: Clone> Recordings<T> {
    pub fn idle(&self) -> bool {
        matches!(*self.state.lock().unwrap(), Lifecycle::Idle)
    }
    pub fn begin(&self, dir: PathBuf, stop: T) -> Result<String, &'static str> {
        let mut state = self.state.lock().unwrap();
        if !matches!(*state, Lifecycle::Idle) {
            return Err("Finish the current recording first.");
        }
        let id = self
            .file
            .lock()
            .map_err(|_| "Recorder unavailable.")?
            .begin(dir)?;
        *state = Lifecycle::Active {
            id: id.clone(),
            stop,
            closing: None,
        };
        Ok(id)
    }

    pub fn append(&self, id: &str, data: &[u8]) -> Result<(), &'static str> {
        self.file
            .lock()
            .map_err(|_| "Recorder unavailable.")?
            .append(id, data)
    }

    pub fn request_close(&self, now: Instant) -> Close<T> {
        let mut state = self.state.lock().unwrap();
        match &mut *state {
            Lifecycle::Idle | Lifecycle::Exiting => {
                *state = Lifecycle::Exiting;
                Close::Exit
            }
            Lifecycle::Active { closing, stop, .. } => match closing {
                None => {
                    *closing = Some(now);
                    Close::Stop(stop.clone())
                }
                Some(since) if now.duration_since(*since) >= Duration::from_secs(10) => {
                    Close::Confirm
                }
                Some(_) => Close::Wait,
            },
        }
    }

    pub fn finish(&self, id: &str, failed: bool) -> Result<(Option<String>, bool), &'static str> {
        let result = self
            .file
            .lock()
            .map_err(|_| "Recorder unavailable.")
            .and_then(|mut file| file.finish(id));
        let mut state = self.state.lock().unwrap();
        let Lifecycle::Active {
            id: current,
            closing,
            ..
        } = &*state
        else {
            return Err("Recording ended.");
        };
        if current != id {
            return Err("Recording ended.");
        }
        let exit = closing.is_some() && !failed && result.is_ok();
        *state = if exit {
            Lifecycle::Exiting
        } else {
            Lifecycle::Idle
        };
        result.map(|file| (file, exit))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn close_is_idempotent_and_does_not_block_on_the_file_lock() {
        let recordings = Recordings::default();
        let id = recordings.begin(std::env::temp_dir(), 42).unwrap();
        let now = Instant::now();
        let file = recordings.file.lock().unwrap();
        assert!(matches!(recordings.request_close(now), Close::Stop(42)));
        assert!(matches!(recordings.request_close(now), Close::Wait));
        assert!(matches!(
            recordings.request_close(now + Duration::from_secs(10)),
            Close::Confirm
        ));
        drop(file);
        assert!(recordings.finish("stale", false).is_err());
        assert!(matches!(recordings.request_close(now), Close::Wait));
        assert_eq!(recordings.finish(&id, false), Ok((None, true)));
        assert!(matches!(recordings.request_close(now), Close::Exit));
        assert!(recordings.begin(std::env::temp_dir(), 42).is_err());
    }

    #[test]
    fn closing_accepts_the_last_chunk_before_releasing_the_file() {
        let dir =
            std::env::temp_dir().join(format!("nearside-close-{}", getrandom::u64().unwrap()));
        let recordings = Recordings::default();
        let id = recordings.begin(dir.clone(), ()).unwrap();
        recordings.append(&id, &[0x1a, 0x45, 0xdf, 0xa3]).unwrap();
        assert!(matches!(
            recordings.request_close(Instant::now()),
            Close::Stop(())
        ));
        recordings.append(&id, &[1, 2, 3]).unwrap();
        let (file, exit) = recordings.finish(&id, false).unwrap();
        assert!(exit);
        assert!(recordings.append(&id, &[4]).is_err());
        let path = dir.join(file.unwrap());
        assert_eq!(fs::read(&path).unwrap(), [0x1a, 0x45, 0xdf, 0xa3, 1, 2, 3]);
        fs::remove_file(path).unwrap();
        fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn failed_save_keeps_the_window_open_for_the_error() {
        let recordings = Recordings::default();
        let id = recordings.begin(std::env::temp_dir(), 42).unwrap();
        assert!(matches!(
            recordings.request_close(Instant::now()),
            Close::Stop(42)
        ));
        assert_eq!(recordings.finish(&id, true), Ok((None, false)));
        let next = recordings.begin(std::env::temp_dir(), 42).unwrap();
        assert_eq!(recordings.finish(&next, false), Ok((None, false)));
        assert!(matches!(
            recordings.request_close(Instant::now()),
            Close::Exit
        ));
    }

    #[test]
    fn mp4_uses_a_native_file_extension_only_for_a_movie_header() {
        let dir = std::env::temp_dir().join(format!("nearside-mp4-{}", getrandom::u64().unwrap()));
        let mut recorder = Recorder::default();
        let id = recorder.begin(dir.clone()).unwrap();
        assert!(recorder.append(&id, b"\0\0\0\x10ftyp").is_err());
        let header = b"\0\0\0\x10ftypisom\0\0\0\0";
        recorder.append(&id, header).unwrap();
        let name = recorder.finish(&id).unwrap().unwrap();
        assert!(name.ends_with(".mp4"));
        assert_eq!(fs::read(dir.join(name)).unwrap(), header);
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn a_recording_with_nothing_written_is_not_reported_as_saved() {
        let dir =
            std::env::temp_dir().join(format!("nearside-empty-{}", getrandom::u64().unwrap()));
        let mut recorder = Recorder::default();
        let id = recorder.begin(dir.clone()).unwrap();
        recorder.0.as_mut().unwrap().output = Some(create(&dir, "webm").unwrap());
        assert_eq!(recorder.finish(&id), Ok(None));
        fs::remove_dir(dir).unwrap();
    }
    #[test]
    fn recorder_keeps_one_stream_and_ignores_stale_writes() {
        let dir =
            std::env::temp_dir().join(format!("nearside-record-{}", getrandom::u64().unwrap()));
        let mut recorder = Recorder::default();
        let old = recorder.begin(dir.clone()).unwrap();
        assert!(recorder.append(&old, b"not a webm").is_err());
        assert_eq!(recorder.finish(&old), Ok(None));
        assert!(!dir.exists());
        let id = recorder.begin(dir.clone()).unwrap();
        assert!(recorder.begin(dir.clone()).is_err());
        assert!(recorder.finish(&old).is_err());
        let header = [0x1a, 0x45, 0xdf, 0xa3];
        recorder.append(&id, &header).unwrap();
        assert!(recorder.append(&old, &[9]).is_err());
        recorder.append(&id, &[4, 5]).unwrap();
        let name = recorder.finish(&id).unwrap().unwrap();
        assert!(name.ends_with(".webm"));
        assert!(recorder.append(&id, &[6]).is_err());
        assert_eq!(
            fs::read(dir.join(name)).unwrap(),
            [0x1a, 0x45, 0xdf, 0xa3, 4, 5]
        );
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn screenshots_have_unique_names_and_incomplete_data_is_rejected() {
        let dir =
            std::env::temp_dir().join(format!("nearside-shots-{}", getrandom::u64().unwrap()));
        let png = include_bytes!("../icons/icon.png");
        assert!(screenshot(&dir, &png[..20]).is_err());
        assert!(!dir.exists());
        let a = screenshot(&dir, png).unwrap();
        let b = screenshot(&dir, png).unwrap();
        assert_ne!(a, b);
        for name in [a, b] {
            assert!(name.ends_with(".png"));
            assert_eq!(fs::read(dir.join(name)).unwrap(), png);
        }
        fs::remove_dir_all(dir).unwrap();
    }
}
