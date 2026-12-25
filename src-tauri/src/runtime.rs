use std::{fs, path::Path, process::Command};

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
                "Missing {}. Reinstall Nearside to restore the receiver.",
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
