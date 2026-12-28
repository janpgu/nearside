use std::{
    fs,
    io::Write,
    path::Path,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

// UxPlay interpolates the sink into a GStreamer pipeline. Restrict its grammar
// even for device IDs supplied by Windows and never accept a pipeline from IPC.
pub fn audio_sink(id: &str) -> Option<String> {
    (!id.is_empty()
        && id.len() <= 256
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"{}.-_".contains(&b)))
    .then(|| format!(r#"wasapi2sink device="{id}" continue-on-error=true"#))
}

#[test]
fn sink_accepts_windows_endpoints_but_rejects_pipeline_syntax() {
    let id = "{0.0.0.00000000}.{01234567-89ab-cdef-0123-456789abcdef}";
    assert!(audio_sink(id).unwrap().contains(id));
    for invalid in ["", "a ! fakesink", "a\"", "a\\", "a\nb", "id=true"] {
        assert!(audio_sink(invalid).is_none());
    }
}

fn new_pin() -> Result<String, String> {
    loop {
        // Rejection sampling gives each of UxPlay's 9999 valid codes equal weight.
        let sample = getrandom::u32().map_err(|_| "Cannot generate an AirPlay PIN.")?;
        if sample < u32::MAX - u32::MAX % 9999 {
            return Ok(format!("{:04}", sample % 9999 + 1));
        }
    }
}

pub struct ReceiverProcess {
    child: Child,
    pub pin: String,
    pub video: std::sync::Arc<crate::video::Video>,
}

impl ReceiverProcess {
    pub fn start(command: &mut Command) -> Result<Self, String> {
        let pin = new_pin()?;
        let mut child = command
            .args(["-pin", "stdin"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("Cannot start receiver: {e}"))?;
        let video = std::sync::Arc::new(crate::video::Video::new(
            child.stdout.take().ok_or("Missing video pipe.")?,
        ));
        let mut process = Self { child, pin, video };
        let pipe = process
            .child
            .stdin
            .as_mut()
            .ok_or("Missing receiver pipe.")?;
        writeln!(pipe, "{}", process.pin).map_err(|_| "Cannot initialize receiver.")?;
        Ok(process)
    }

    pub fn pid(&self) -> u32 {
        self.child.id()
    }

    pub fn volume(&mut self, percent: u8) -> Result<(), String> {
        if percent > 100 {
            return Err("Invalid playback volume.".into());
        }
        // The GLib loop drains raw gain bytes after the one-time launch PIN.
        self.child
            .stdin
            .as_mut()
            .ok_or("Receiver stopped.")?
            .write_all(&[percent])
            .map_err(|_| "Cannot adjust mirror audio.".into())
    }

    pub fn check(&mut self) -> Result<(), String> {
        match self.child.try_wait() {
            Ok(None) => Ok(()),
            Ok(Some(status)) => Err(format!("Receiver stopped ({status}). Start it again.")),
            Err(e) => Err(format!("Cannot check receiver: {e}")),
        }
    }
}

impl Drop for ReceiverProcess {
    fn drop(&mut self) {
        // EOF asks our receiver to quit. Never terminate an independently started UxPlay.
        drop(self.child.stdin.take());
        let deadline = Instant::now() + Duration::from_millis(350);
        while matches!(self.child.try_wait(), Ok(None)) {
            if Instant::now() >= deadline {
                if self.child.kill().is_ok() {
                    let _ = self.child.wait();
                }
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

// Use a private plugin directory, registry and pairing key even if a different
// GStreamer or UxPlay installation has configured the parent environment.
pub fn configure(command: &mut Command, exe: &Path, data: &Path) -> Result<(), String> {
    let bin = exe.parent().ok_or("Missing receiver directory.")?;
    let root = bin.parent().ok_or("Missing receiver runtime.")?;
    let plugins = root.join("lib").join("gstreamer-1.0");
    let scanner = root
        .join("libexec")
        .join("gstreamer-1.0")
        .join("gst-plugin-scanner.exe");
    for file in [
        exe.to_owned(),
        scanner.clone(),
        plugins.join("libgstlibav.dll"),
        plugins.join("libgstd3d11.dll"),
    ] {
        if !file.is_file() {
            return Err(format!(
                "Missing {}. Restore the packaged receiver folder beside Nearside.",
                file.display()
            ));
        }
    }
    fs::create_dir_all(data).map_err(|e| format!("Cannot prepare receiver data: {e}"))?;
    command
        .env("PATH", bin)
        .env("HOME", data)
        .env("XDG_CONFIG_HOMEDIR", data)
        .env_remove("UXPLAYRC")
        .env_remove("GST_PLUGIN_PATH")
        .env_remove("GST_PLUGIN_PATH_1_0")
        .env("GST_PLUGIN_SYSTEM_PATH_1_0", plugins)
        .env("GST_PLUGIN_SCANNER_1_0", scanner)
        .env("GST_REGISTRY_1_0", data.join("gstreamer.bin"));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{collections::HashMap, ffi::OsStr};

    #[test]
    fn airplay_codes_are_four_decimal_digits_and_never_zero() {
        for _ in 0..100 {
            let pin = new_pin().unwrap();
            assert_eq!(pin.len(), 4);
            assert!(pin.bytes().all(|b| b.is_ascii_digit()));
            assert_ne!(pin, "0000");
        }
    }

    #[cfg(unix)]
    #[test]
    fn managed_process_receives_its_pin_over_stdin_and_stops_on_eof() {
        let marker = std::env::temp_dir().join(format!("nearside-eof-{}", std::process::id()));
        let mut command = Command::new("sh");
        command
            .args([
                "-c",
                r#"
            test "$1" = "-pin" && test "$2" = "stdin" || exit 1
            read -r pin || exit 1
            case "$pin" in
                [0-9][0-9][0-9][0-9]) ;;
                *) exit 1 ;;
            esac
            read -r extra && exit 1
            printf stopped > "$0"
        "#,
            ])
            .arg(&marker);
        let mut process = ReceiverProcess::start(&mut command).unwrap();
        process.check().unwrap();
        assert!(!command.get_args().any(|arg| arg == process.pin.as_str()));
        drop(process);
        assert_eq!(fs::read_to_string(&marker).unwrap(), "stopped");
        fs::remove_file(marker).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn receiver_gets_only_valid_volume_bytes_after_pin() {
        let mut command = Command::new("sh");
        command.args([
            "-c",
            r#"
          read -r pin && test "${#pin}" = 4 || exit 1
          test "$(od -An -tu1 -N3 | xargs)" = "100 0 42"
        "#,
        ]);
        let mut process = ReceiverProcess::start(&mut command).unwrap();
        assert!(process.volume(101).is_err());
        for level in [100, 0, 42] {
            process.volume(level).unwrap();
        }
        drop(process.child.stdin.take());
        assert!(process.child.wait().unwrap().success());
    }

    #[cfg(unix)]
    #[test]
    fn unexpected_exit_is_reported_without_receiver_output() {
        let mut command = Command::new("sh");
        command.args(["-c", "read -r pin; echo sensitive; exit 7", "receiver"]);
        let mut process = ReceiverProcess::start(&mut command).unwrap();
        process.child.wait().unwrap();
        let message = process.check().unwrap_err();
        assert!(message.contains("Receiver stopped"));
        assert!(!message.contains("sensitive"));
    }

    #[test]
    fn receiver_uses_only_its_packaged_runtime() {
        let root = std::env::temp_dir().join(format!(
            "nearside-runtime-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&root).unwrap();
        let exe = root.join("bin/uxplay.exe");
        let data = root.join("data");
        let mut command = Command::new(&exe);
        assert!(configure(&mut command, &exe, &data).is_err());
        assert!(!data.exists());
        for path in [
            "bin/uxplay.exe",
            "libexec/gstreamer-1.0/gst-plugin-scanner.exe",
            "lib/gstreamer-1.0/libgstlibav.dll",
            "lib/gstreamer-1.0/libgstd3d11.dll",
        ] {
            let path = root.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, []).unwrap();
        }
        configure(&mut command, &exe, &data).unwrap();
        let vars: HashMap<_, _> = command.get_envs().collect();
        assert_eq!(vars[OsStr::new("PATH")], Some(root.join("bin").as_os_str()));
        assert_eq!(vars[OsStr::new("HOME")], Some(data.as_os_str()));
        assert_eq!(vars[OsStr::new("GST_PLUGIN_PATH")], None);
        assert_eq!(
            vars[OsStr::new("GST_PLUGIN_SYSTEM_PATH_1_0")],
            Some(root.join("lib").join("gstreamer-1.0").as_os_str())
        );
        fs::remove_dir_all(root).unwrap();
    }
}
