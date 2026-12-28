use std::io;
use std::path::Path;

use base64::{Engine as _, engine::general_purpose::STANDARD};

use crate::tools::read::ReadGrant;

const MAX_IMAGE_BYTES: usize = 4 * 1024 * 1024;

pub(super) fn data_url(path: &Path) -> io::Result<String> {
    let mut grant = ReadGrant::from_user_selection(path)?;
    let bytes = grant.read_bytes(MAX_IMAGE_BYTES)?;
    let mime = image_mime(&bytes).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "Selected image must be PNG, JPEG, or WebP",
        )
    })?;
    Ok(format!("data:{mime};base64,{}", STANDARD.encode(bytes)))
}

fn image_mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.starts_with(b"\xff\xd8\xff") {
        Some("image/jpeg")
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        Some("image/webp")
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::{data_url, image_mime};
    use std::fs;

    #[test]
    fn accepts_only_supported_image_signatures() {
        assert_eq!(image_mime(b"\x89PNG\r\n\x1a\nrest"), Some("image/png"));
        assert_eq!(image_mime(b"\xff\xd8\xffrest"), Some("image/jpeg"));
        assert_eq!(image_mime(b"RIFF0000WEBPrest"), Some("image/webp"));
        assert_eq!(image_mime(b"not an image"), None);
    }

    #[test]
    fn refuses_symlink_selection() {
        let dir = tempfile::tempdir().unwrap();
        let image = dir.path().join("image.png");
        fs::write(&image, b"\x89PNG\r\n\x1a\n").unwrap();
        std::os::unix::fs::symlink(&image, dir.path().join("link.png")).unwrap();
        assert!(data_url(&dir.path().join("link.png")).is_err());
        assert!(
            data_url(&image)
                .unwrap()
                .starts_with("data:image/png;base64,")
        );
    }
}
