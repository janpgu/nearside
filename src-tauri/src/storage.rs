use std::{fs, io, path::Path};

/// Replaces `path` in one step, so an interrupted or failed write keeps the
/// previous contents.
pub fn write_json(path: &Path, value: &impl serde::Serialize) -> io::Result<()> {
    let temp = path.with_extension(format!(
        "{:016x}.tmp",
        getrandom::u64().map_err(|_| io::Error::other("Cannot create settings file"))?
    ));
    let mut file = fs::File::create_new(&temp)?;
    let result = (|| {
        serde_json::to_writer(&mut file, value)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::ser::{Error, Serialize, SerializeSeq, Serializer};

    struct Interrupted;
    impl Serialize for Interrupted {
        fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            let mut seq = serializer.serialize_seq(None)?;
            seq.serialize_element("partial")?;
            Err(S::Error::custom("interrupted"))
        }
    }

    #[test]
    fn replaces_the_file_and_keeps_it_when_a_write_fails() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("window.json");
        write_json(&path, &[1, 2, 3]).unwrap();
        write_json(&path, &[4]).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"[4]");
        assert!(write_json(&path, &Interrupted).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"[4]");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}
