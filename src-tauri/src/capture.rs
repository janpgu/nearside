use std::{
    fs::{self, File},
    io::{self, Write},
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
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
    dir: std::path::PathBuf,
    output: Option<(File, String)>,
}

impl Recorder {
    pub fn begin(&mut self, dir: std::path::PathBuf) -> Result<String, &'static str> {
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
            if !data.starts_with(&[0x1a, 0x45, 0xdf, 0xa3]) {
                return Err("Expected WebM video.");
            }
            run.output =
                Some(create(&run.dir, "webm").map_err(|_| "Cannot create recording in Videos.")?);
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
            Ok(Some(name))
        } else {
            Ok(None)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
