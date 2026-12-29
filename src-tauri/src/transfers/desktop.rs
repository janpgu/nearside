use arboard::{Clipboard, ImageData};
use image::{
    DynamicImage, ImageDecoder, ImageEncoder, ImageFormat, ImageReader, codecs::png::PngEncoder,
};
use nearside::transfer::{Destination, Identity, Kind, Offer, Publish};
use std::{
    ffi::OsString,
    fs,
    io::{self, Cursor, Write},
    mem::size_of,
    os::windows::ffi::OsStringExt,
    path::{Path, PathBuf},
};
use windows::{
    Win32::{
        Foundation::{
            ERROR_FILE_NOT_FOUND, ERROR_INVALID_FUNCTION, ERROR_INVALID_NAME,
            ERROR_INVALID_PARAMETER, ERROR_NOT_SUPPORTED, HLOCAL, HWND, LocalFree, WIN32_ERROR,
        },
        Security::Cryptography::{
            CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
        },
        UI::Controls::Dialogs::*,
    },
    core::{PCWSTR, PWSTR, w},
};

pub(super) struct Desktop {
    pub downloads: PathBuf,
    pub pairing: PathBuf,
}

fn protect(mut bytes: Vec<u8>, encrypt: bool) -> io::Result<Vec<u8>> {
    let source = CRYPT_INTEGER_BLOB {
        cbData: bytes.len().try_into().map_err(io::Error::other)?,
        pbData: bytes.as_mut_ptr(),
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    // Only this Windows user can recover the data.
    // SAFETY: `source` points into `bytes`, which outlives both calls and is only read.
    // On success DPAPI sets `output` to `cbData` initialized bytes from LocalAlloc. They
    // are copied before the single LocalFree, and the pointer is not used after it.
    unsafe {
        if encrypt {
            CryptProtectData(
                &source,
                PCWSTR::null(),
                None,
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        } else {
            CryptUnprotectData(
                &source,
                None,
                None,
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        }
        .map_err(io::Error::other)?;
        let result = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        let _ = LocalFree(Some(HLOCAL(output.pbData.cast())));
        Ok(result)
    }
}

impl Desktop {
    pub fn identity(&self) -> io::Result<Identity> {
        match fs::read(&self.pairing) {
            Ok(data) => Ok(serde_json::from_slice(&protect(data, false)?)?),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Identity::new(),
            Err(e) => Err(e),
        }
    }

    pub fn forget(&self) -> io::Result<()> {
        match fs::remove_file(&self.pairing) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            result => result,
        }
    }

    fn staged(&self, identity: &Identity) -> io::Result<tempfile::NamedTempFile> {
        let bytes = protect(serde_json::to_vec(identity)?, true)?;
        let parent = self.pairing.parent().ok_or(io::ErrorKind::InvalidInput)?;
        fs::create_dir_all(parent)?;
        let mut file = tempfile::NamedTempFile::new_in(parent)?;
        file.write_all(&bytes)?;
        Ok(file)
    }

    pub fn update(&self, identity: &Identity) -> io::Result<()> {
        self.staged(identity)?
            .persist(&self.pairing)
            .map_err(|e| e.error)?;
        Ok(())
    }
}

impl Destination for Desktop {
    fn unlocked(&self) -> bool {
        crate::receiver::desktop_active()
    }

    fn sharing_allowed(&self, address: std::net::Ipv4Addr) -> bool {
        // Binding can precede the atomic save. Never grant access on a failed save.
        self.pairing.is_file()
            && self
                .identity()
                .is_ok_and(|id| id.paired() && id.shared_address == Some(address))
            && super::sharing::allowed(address)
    }

    fn read_clipboard(&self, kind: Kind) -> Result<Offer, &'static str> {
        clipboard_offer(Some(kind))
    }

    fn remember(&self, identity: &Identity) -> io::Result<()> {
        self.staged(identity)?
            .persist_noclobber(&self.pairing)
            .map_err(|e| e.error)?;
        Ok(())
    }

    fn folder(&self) -> io::Result<PathBuf> {
        Ok(self.downloads.join("Nearside"))
    }

    fn mark(&self, file: &Path) -> io::Result<bool> {
        match fs::write(zone(file), ZONE) {
            Ok(()) => Ok(true),
            // FAT and exFAT drives and some network shares have no alternate data streams.
            // The user approved this file, so save it there and say that it has no mark.
            Err(error) if no_streams(&error) => Ok(false),
            Err(error) => Err(error),
        }
    }

    fn clipboard(&self, kind: Kind, bytes: Vec<u8>) -> io::Result<Publish> {
        Ok(match kind {
            Kind::Text => {
                let text = String::from_utf8(bytes).map_err(io::Error::other)?;
                publish(|mut clipboard| clipboard.set_text(text))
            }
            Kind::Png => {
                let pixels = decode(&bytes)?;
                publish(|mut clipboard| clipboard.set_image(pixels))
            }
            Kind::File => return Err(io::ErrorKind::InvalidInput.into()),
        })
    }
}

/// Mark of the Web for the Internet zone. It names neither the file nor the sender.
const ZONE: &str = "[ZoneTransfer]\r\nZoneId=3\r\n";

fn zone(file: &Path) -> OsString {
    let mut stream = file.as_os_str().to_owned();
    stream.push(":Zone.Identifier");
    stream
}

/// Whether creating a stream on an existing file failed because the drive has none.
fn no_streams(error: &io::Error) -> bool {
    const CODES: [WIN32_ERROR; 5] = [
        ERROR_INVALID_FUNCTION,
        ERROR_FILE_NOT_FOUND,
        ERROR_NOT_SUPPORTED,
        ERROR_INVALID_PARAMETER,
        ERROR_INVALID_NAME,
    ];
    error
        .raw_os_error()
        .is_some_and(|code| CODES.iter().any(|known| known.0 as i32 == code))
}

fn publish(
    write: impl FnOnce(Clipboard) -> Result<(), arboard::Error> + Send + 'static,
) -> Publish {
    Box::new(|| Clipboard::new().and_then(write).map_err(io::Error::other))
}

fn dimensions(width: usize, height: usize) -> bool {
    (1..=8192).contains(&width) && (1..=8192).contains(&height) && width * height <= 16_777_216
}

fn decode(data: &[u8]) -> io::Result<ImageData<'static>> {
    let mut reader = ImageReader::with_format(Cursor::new(data), ImageFormat::Png);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(128 * 1024 * 1024);
    reader.limits(limits);
    let decoder = reader.into_decoder().map_err(io::Error::other)?;
    let (width, height) = decoder.dimensions();
    if !dimensions(width as usize, height as usize) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let pixels = DynamicImage::from_decoder(decoder)
        .map_err(io::Error::other)?
        .into_rgba8();
    Ok(ImageData {
        width: width as usize,
        height: height as usize,
        bytes: pixels.into_raw().into(),
    })
}

fn encode(pixels: ImageData<'_>) -> Result<Vec<u8>, &'static str> {
    if !dimensions(pixels.width, pixels.height)
        || pixels.bytes.len() != pixels.width * pixels.height * 4
    {
        return Err("Choose an image up to 16 megapixels and 8192 pixels per side.");
    }
    let mut bytes = Vec::new();
    PngEncoder::new(&mut bytes)
        .write_image(
            &pixels.bytes,
            pixels.width as u32,
            pixels.height as u32,
            image::ExtendedColorType::Rgba8,
        )
        .map_err(|_| "Could not encode the image.")?;
    Ok(bytes)
}

pub(super) fn clipboard_offer(kind: Option<Kind>) -> Result<Offer, &'static str> {
    let mut clipboard = Clipboard::new().map_err(|_| "The clipboard is busy.")?;
    if kind != Some(Kind::Text) {
        if let Ok(pixels) = clipboard.get_image() {
            return Offer::clipboard(Kind::Png, encode(pixels)?);
        }
        if kind.is_some() {
            return Err("Copy an image first.");
        }
    }
    let text = clipboard
        .get_text()
        .map_err(|_| "Copy text or an image first.")?;
    Offer::clipboard(Kind::Text, text.into_bytes())
}

pub(super) fn choose_file(owner: HWND) -> Result<Option<PathBuf>, &'static str> {
    let mut file = [0u16; 32768];
    let mut dialog = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner,
        lpstrFile: PWSTR(file.as_mut_ptr()),
        nMaxFile: file.len() as u32,
        lpstrTitle: w!("Send a file to your paired device"),
        lpstrFilter: w!("All files\0*.*\0\0"),
        Flags: OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | OFN_EXPLORER,
        ..Default::default()
    };
    // SAFETY: `dialog` has its own size and points to `file`, a writable buffer of `nMaxFile`
    // units that starts with a null, and to static strings that end in a null. All outlive
    // the modal call. Windows checks the owner handle. CommDlgExtendedError has no
    // preconditions and reads the result of this thread's last dialog.
    unsafe {
        if !GetOpenFileNameW(&mut dialog).as_bool() {
            return match CommDlgExtendedError().0 {
                0 => Ok(None),
                _ => Err("Cannot open the file picker."),
            };
        }
    }
    let len = file.iter().position(|&n| n == 0).unwrap_or(file.len());
    Ok(Some(OsString::from_wide(&file[..len]).into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn png_roundtrip_preserves_alpha_and_rejects_bad_data() {
        let rgba = [1, 2, 3, 4, 5, 6, 7, 255];
        let png = encode(ImageData {
            width: 2,
            height: 1,
            bytes: rgba.as_slice().into(),
        })
        .unwrap();
        let image = decode(&png).unwrap();
        assert_eq!(&*image.bytes, &rgba);
        assert!(decode(&png[..12]).is_err());
        assert!(!dimensions(8192, 8192));
        assert!(!dimensions(usize::MAX, 1));
    }

    #[test]
    fn received_files_keep_the_internet_zone_when_they_get_their_final_name() {
        let dir = tempfile::tempdir().unwrap();
        let desktop = Desktop {
            downloads: dir.path().to_owned(),
            pairing: dir.path().join("test.dat"),
        };
        let mut file = tempfile::NamedTempFile::new_in(&dir).unwrap();
        file.write_all(b"content").unwrap();
        assert!(desktop.mark(file.path()).unwrap());
        let saved = dir.path().join("Nearside-0-Grüezi 👨‍👩‍👧.exe");
        file.persist_noclobber(&saved).unwrap();
        assert_eq!(fs::read(&saved).unwrap(), b"content");
        assert_eq!(
            fs::read_to_string(zone(&saved)).unwrap(),
            "[ZoneTransfer]\r\nZoneId=3\r\n"
        );
        // Only a drive without streams may skip the mark.
        assert!(no_streams(&io::Error::from_raw_os_error(123)));
        assert!(!no_streams(&io::Error::from_raw_os_error(5)));
        assert!(!no_streams(&io::Error::from_raw_os_error(112)));
    }

    #[test]
    fn saved_pairing_requires_dpapi_and_cannot_be_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        let desktop = Desktop {
            downloads: dir.path().to_owned(),
            pairing: dir.path().join("test.dat"),
        };
        let identity = desktop.identity().unwrap();
        desktop.remember(&identity).unwrap();
        let clear = serde_json::to_vec(&identity).unwrap();
        assert_ne!(fs::read(&desktop.pairing).unwrap(), clear);
        assert_eq!(
            serde_json::to_vec(&desktop.identity().unwrap()).unwrap(),
            clear
        );
        assert!(desktop.remember(&identity).is_err());
        let mut changed = identity;
        changed.shared_address = Some("192.168.1.25".parse().unwrap());
        desktop.update(&changed).unwrap();
        assert_eq!(
            desktop.identity().unwrap().shared_address,
            changed.shared_address
        );
        changed.shared_address = None;
        desktop.update(&changed).unwrap();
        assert!(desktop.identity().unwrap().shared_address.is_none());
        desktop.forget().unwrap();
        assert!(!desktop.pairing.exists());
    }
}
