//! One explicitly requested clipboard item. No background sync or shell.
pub mod wire;

use base64::prelude::*;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits, RgbaImage};
use std::{
    io::Cursor,
    net::Ipv4Addr,
    time::{Duration, Instant},
};

pub const MAX_WIRE: usize = 12 * 1024 * 1024;
const MAX_ITEM: usize = 8 * 1024 * 1024;
const MAX_PIXELS: u64 = 16_000_000;
const INVALID: &str = "Copy plain text, a PNG or a JPEG and try again.";
const LARGE: &str = "Use an item under 8 MiB and an image up to 16 megapixels.";

// Only accept a direct neighbor of the selected private interface.
pub fn local_peer(host: Ipv4Addr, mask: Ipv4Addr, peer: Ipv4Addr) -> bool {
    host.is_private()
        && peer.is_private()
        && peer != host
        && !mask.is_unspecified()
        && peer & mask == host & mask
}

pub struct Candidate {
    pub target: [u8; 32],
    pub token: u64,
    pub address: Ipv4Addr,
    pub phone: String,
    pub seen: Instant,
}

impl Candidate {
    pub fn matches(&self, target: [u8; 32], token: u64, phone: &str, now: Instant) -> bool {
        self.target == target
            && self.token == token
            && self.phone == phone
            && now.saturating_duration_since(self.seen) < Duration::from_secs(120)
    }
}

#[derive(PartialEq)]
#[cfg_attr(test, derive(Debug))]
pub enum Item {
    Text(String),
    Image(RgbaImage),
}

fn check_pixels(width: u32, height: u32) -> Result<(), &'static str> {
    if width == 0
        || height == 0
        || width > 8192
        || height > 8192
        || u64::from(width) * u64::from(height) > MAX_PIXELS
    {
        return Err(LARGE);
    }
    Ok(())
}

impl Item {
    // Shortcuts handles text output more consistently than untyped binary files.
    // PNG's Base64 signature cannot prefix valid UTF-8 encoded this way.
    pub fn encode(self) -> Result<String, &'static str> {
        let bytes = match self {
            Self::Text(text) if !text.is_empty() && !text.contains('\0') => text.into_bytes(),
            Self::Text(_) => return Err(INVALID),
            Self::Image(image) => {
                check_pixels(image.width(), image.height())?;
                let mut out = Cursor::new(Vec::new());
                image
                    .write_to(&mut out, ImageFormat::Png)
                    .map_err(|_| INVALID)?;
                out.into_inner()
            }
        };
        if bytes.len() > MAX_ITEM {
            return Err(LARGE);
        }
        Ok(BASE64_STANDARD.encode(bytes))
    }

    pub fn decode(mut wire: Vec<u8>) -> Result<Self, &'static str> {
        if wire.len() > MAX_WIRE {
            return Err(LARGE);
        }
        wire.retain(|b| !b.is_ascii_whitespace());
        let bytes = BASE64_STANDARD.decode(wire).map_err(|_| INVALID)?;
        if bytes.len() > MAX_ITEM {
            return Err(LARGE);
        }
        match image::guess_format(&bytes) {
            Ok(format @ (ImageFormat::Png | ImageFormat::Jpeg)) => {
                let mut limits = Limits::default();
                limits.max_alloc = Some(128 * 1024 * 1024);
                limits.max_image_width = Some(8192);
                limits.max_image_height = Some(8192);
                let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
                reader.limits(limits);
                let mut decoder = reader.into_decoder().map_err(|_| INVALID)?;
                let (w, h) = decoder.dimensions();
                check_pixels(w, h)?;
                let orientation = decoder.orientation().map_err(|_| INVALID)?;
                let mut image = DynamicImage::from_decoder(decoder).map_err(|_| INVALID)?;
                image.apply_orientation(orientation);
                Ok(Self::Image(image.into_rgba8()))
            }
            _ if bytes.is_empty() || bytes.contains(&0) => Err(INVALID),
            _ => String::from_utf8(bytes)
                .map(Self::Text)
                .map_err(|_| INVALID),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_different_device_on_the_selected_private_subnet_is_eligible() {
        let host = Ipv4Addr::new(192, 168, 10, 5);
        let mask = Ipv4Addr::new(255, 255, 255, 0);
        let peer = Ipv4Addr::new(192, 168, 10, 6);
        assert!(local_peer(host, mask, peer));
        for other in [
            host,
            Ipv4Addr::LOCALHOST,
            Ipv4Addr::new(192, 168, 4, 6),
            Ipv4Addr::new(8, 8, 8, 8),
        ] {
            assert!(!local_peer(host, mask, other));
        }
        assert!(!local_peer(host, Ipv4Addr::UNSPECIFIED, peer));
    }

    #[test]
    fn approval_expires_and_cannot_follow_a_changed_phone_key_or_session() {
        let now = Instant::now();
        let pending = Candidate {
            target: [3; 32],
            token: 9,
            address: Ipv4Addr::LOCALHOST,
            phone: "phone".into(),
            seen: now,
        };
        assert!(pending.matches([3; 32], 9, "phone", now));
        assert!(!pending.matches([5; 32], 9, "phone", now));
        assert!(!pending.matches([3; 32], 10, "phone", now));
        assert!(!pending.matches([3; 32], 9, "other", now));
        assert!(!pending.matches([3; 32], 9, "phone", now + Duration::from_secs(120)));
    }

    #[test]
    fn jpeg_decodes_to_rgba_without_becoming_text() {
        let mut data = Cursor::new(Vec::new());
        image::RgbImage::new(4, 3)
            .write_to(&mut data, ImageFormat::Jpeg)
            .unwrap();
        let Ok(Item::Image(image)) =
            Item::decode(BASE64_STANDARD.encode(data.into_inner()).into_bytes())
        else {
            panic!("expected an image");
        };
        assert_eq!(image.dimensions(), (4, 3));
        assert_eq!(image.get_pixel(0, 0)[3], 255);
    }

    #[test]
    fn text_preserves_unicode_whitespace_and_line_breaks() {
        let value = "  schön 👋\r\n東京\t";
        let wire = Item::Text(value.into()).encode().unwrap();
        assert_eq!(
            Item::decode(format!("\n{wire}\r\n").into_bytes()),
            Ok(Item::Text(value.into()))
        );
    }

    #[test]
    fn images_preserve_dimensions_color_and_alpha() {
        let pixels = RgbaImage::from_raw(2, 1, vec![1, 2, 3, 4, 0, 100, 200, 255]).unwrap();
        let data = Item::Image(pixels.clone()).encode().unwrap();
        assert!(data.starts_with("iVBORw0KGgo"));
        assert_eq!(Item::decode(data.into_bytes()), Ok(Item::Image(pixels)));
    }

    #[test]
    fn malformed_or_oversized_input_never_becomes_an_item() {
        for data in ["", "broken!", "AA==", "/w==", "iVBORw0KGgo="] {
            assert!(Item::decode(data.as_bytes().to_vec()).is_err());
        }
        assert_eq!(Item::decode(vec![0; MAX_WIRE + 1]), Err(LARGE));
        assert_eq!(check_pixels(8192, 8192), Err(LARGE));
        assert_eq!(Item::Text("x".repeat(MAX_ITEM + 1)).encode(), Err(LARGE));
    }
}
