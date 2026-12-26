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

#[cfg(test)]
mod tests {
    use super::*;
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
