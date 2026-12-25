//! What of a placed photo goes into an exported file: its picture and its colour profile.
//!
//! A photo's file also holds what the camera and other programs wrote: the place, the camera's
//! number, the photographer's name, and a small picture of the whole photo as it was taken.

use std::borrow::Cow;

const START: [u8; 2] = [0xFF, 0xD8];
const END: u8 = 0xD9;
const START_OF_SCAN: u8 = 0xDA;
const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
/// The PNG chunks its picture, colours and size need, and those of an animated PNG.
const PNG_CHUNKS: [&[u8; 4]; 15] =
    [b"IHDR", b"PLTE", b"tRNS", b"IDAT", b"IEND", b"iCCP", b"sRGB", b"gAMA", b"cHRM", b"cICP", b"sBIT", b"pHYs", b"acTL", b"fcTL", b"fdAT"];

/// JPEG `jpeg` with only the segments its picture needs: the JFIF header without its thumbnail, the
/// ICC profile, Adobe's colour transform, the tables and the scans. What stands after the end of
/// the picture (a phone's second picture) is left out. `None` when the segments can't be walked.
pub fn jpeg_picture_only(jpeg: &[u8]) -> Option<Vec<u8>> {
    let mut out = jpeg.get(..2).filter(|start| *start == START)?.to_vec();
    let mut at = 2;
    loop {
        // Fill bytes may stand before a marker.
        while jpeg.get(at..at + 2)? == [0xFF, 0xFF] {
            at += 1;
        }
        let [0xFF, marker] = *jpeg.get(at..at + 2)? else { return None };
        if marker == END {
            out.extend([0xFF, END]);
            return Some(out);
        }
        let length = usize::from(u16::from_be_bytes([*jpeg.get(at + 2)?, *jpeg.get(at + 3)?]));
        let segment = jpeg.get(at..at.checked_add(2)?.checked_add(length.max(2))?)?;
        let data = segment.get(4..)?;
        match marker {
            0xE0 => {
                if let Some(header) = data.strip_prefix(b"JFIF\0").and_then(|d| d.get(..7)) {
                    // Version, unit and density; then a thumbnail of 0 × 0.
                    out.extend([0xFF, 0xE0, 0, 16]);
                    out.extend(b"JFIF\0");
                    out.extend(header);
                    out.extend([0, 0]);
                }
            }
            0xE2 if data.starts_with(b"ICC_PROFILE\0") => out.extend(segment),
            0xEE if data.starts_with(b"Adobe") => out.extend(segment),
            0xE1..=0xEF | 0xFE => {}
            _ => out.extend(segment),
        }
        at += segment.len();
        if marker == START_OF_SCAN {
            let end = scan_end(jpeg, at);
            out.extend(jpeg.get(at..end)?);
            at = end;
            if at >= jpeg.len() {
                // Cut off: the picture shows as far as it goes, as before.
                return Some(out);
            }
        }
    }
}

/// Where the entropy-coded data from `at` ends: at the next marker that isn't a restart.
fn scan_end(jpeg: &[u8], at: usize) -> usize {
    let rest = jpeg.get(at..).unwrap_or_default();
    rest.windows(2).position(|two| matches!(two, [0xFF, marker] if !matches!(marker, 0 | 0xD0..=0xD7 | 0xFF))).map_or(jpeg.len(), |found| at + found)
}

/// Image `bytes` of type `mime` for a web page or an SVG, which turn a JPEG as its EXIF orientation
/// says: a JPEG as [`jpeg_picture_only`] with that orientation, a PNG and a WebP without their
/// metadata chunks. Other types, and bytes that can't be walked, are returned as they are.
pub fn web_picture_only<'a>(bytes: &'a [u8], mime: &str) -> Cow<'a, [u8]> {
    let clean = match mime {
        "image/jpeg" | "image/jpg" => jpeg_picture_only(bytes).map(|jpeg| match jpeg_orientation(bytes) {
            Some(turn @ 2..=8) => with_orientation(&jpeg, turn),
            _ => jpeg,
        }),
        "image/png" => png_picture_only(bytes),
        "image/webp" => webp_picture_only(bytes),
        _ => None,
    };
    clean.map_or(Cow::Borrowed(bytes), Cow::Owned)
}

fn png_picture_only(png: &[u8]) -> Option<Vec<u8>> {
    let mut rest = png.strip_prefix(PNG_SIGNATURE)?;
    let mut out = PNG_SIGNATURE.to_vec();
    loop {
        let length = usize::try_from(u32::from_be_bytes(rest.first_chunk().copied()?)).ok()?;
        let (chunk, after) = rest.split_at_checked(length.checked_add(12)?)?;
        let kind = chunk.get(4..8)?;
        if PNG_CHUNKS.iter().any(|keep| *keep == kind) {
            out.extend(chunk);
        }
        if kind == b"IEND" {
            return Some(out);
        }
        rest = after;
    }
}

fn webp_picture_only(webp: &[u8]) -> Option<Vec<u8>> {
    let mut rest = webp.strip_prefix(b"RIFF")?.get(4..)?.strip_prefix(b"WEBP")?;
    let mut chunks = Vec::new();
    while !rest.is_empty() {
        let kind = rest.get(..4)?;
        let length = usize::try_from(u32::from_le_bytes(rest.get(4..8)?.try_into().ok()?)).ok()?;
        let end = length.checked_add(8)?;
        let chunk = rest.get(..end)?;
        if kind == b"VP8X" {
            // Its flags say which chunks follow: no EXIF (8) and no XMP (4) any more.
            let mut header = chunk.to_vec();
            *header.get_mut(8)? &= !(8 | 4);
            chunks.extend(header);
        } else if kind != b"EXIF" && kind != b"XMP " {
            chunks.extend(chunk);
            if length % 2 == 1 {
                chunks.push(0);
            }
        }
        rest = rest.get(end + length % 2..).unwrap_or_default();
    }
    let size = u32::try_from(chunks.len().checked_add(4)?).ok()?;
    Some([&b"RIFF"[..], &size.to_le_bytes(), b"WEBP", &chunks].concat())
}

/// The orientation (1 to 8) in the EXIF of `jpeg`, when it has one.
fn jpeg_orientation(jpeg: &[u8]) -> Option<u8> {
    let mut at = 2;
    while let [0xFF, marker, high, low] = *jpeg.get(at..at + 4)? {
        if marker == START_OF_SCAN {
            return None;
        }
        let end = at + 2 + usize::from(u16::from_be_bytes([high, low])).max(2);
        if marker == 0xE1
            && let Some(tiff) = jpeg.get(at + 4..end)?.strip_prefix(b"Exif\0\0")
        {
            return tiff_orientation(tiff);
        }
        at = end;
    }
    None
}

fn tiff_orientation(tiff: &[u8]) -> Option<u8> {
    let little = match tiff.get(..4)? {
        b"II*\0" => true,
        b"MM\0*" => false,
        _ => return None,
    };
    let short = |at: usize| -> Option<u16> {
        let two = tiff.get(at..at.checked_add(2)?)?.try_into().ok()?;
        Some(if little { u16::from_le_bytes(two) } else { u16::from_be_bytes(two) })
    };
    let long = tiff.get(4..8)?.try_into().ok()?;
    let directory = usize::try_from(if little { u32::from_le_bytes(long) } else { u32::from_be_bytes(long) }).ok()?;
    let first = directory.checked_add(2)?;
    (0..usize::from(short(directory)?))
        .map(|entry| first + entry * 12)
        .find(|entry| short(*entry) == Some(0x0112))
        .and_then(|entry| u8::try_from(short(entry + 8)?).ok())
        .filter(|turn| (1..=8).contains(turn))
}

/// `jpeg` with an EXIF that holds its orientation and nothing else.
fn with_orientation(jpeg: &[u8], turn: u8) -> Vec<u8> {
    let exif = [&[0xFF, 0xE1, 0, 34][..], b"Exif\0\0II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0", &[turn, 0, 0, 0, 0, 0, 0, 0]].concat();
    match jpeg.split_at_checked(2) {
        Some((start, rest)) => [start, &exif, rest].concat(),
        None => jpeg.to_vec(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn segment(marker: u8, data: &[u8]) -> Vec<u8> {
        [&[0xFF, marker][..], &((data.len() + 2) as u16).to_be_bytes(), data].concat()
    }

    fn encoded(format: craft_image_codecs::Format) -> Vec<u8> {
        let pixels = (0..33 * 17 * 3).map(|i| (i * 7 % 251) as u8).collect();
        let layout = craft_image_codecs::ChannelLayout::Rgb;
        let image = craft_image_codecs::Image::from_raw(33, 17, layout, craft_image_codecs::SampleType::U8, pixels).unwrap();
        craft_image_codecs::encode(&image, format, &craft_image_codecs::EncodeOptions::default()).unwrap()
    }

    fn pixels(bytes: &[u8]) -> Vec<u8> {
        craft_image_codecs::decode(bytes).unwrap().to_rgba8()
    }

    fn holds(bytes: &[u8], what: &[u8]) -> bool {
        bytes.windows(what.len()).any(|window| window == what)
    }

    /// A real JPEG with everything a phone writes around it, turned a quarter.
    fn phone_photo() -> Vec<u8> {
        let plain = encoded(craft_image_codecs::Format::Jpeg);
        let exif = b"Exif\0\0MM\0*\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0\x06\0\0\0\0\0\0PLACE 47.37 N, NUMBER 4711";
        [
            &plain[..2],
            &segment(0xE1, exif),
            &segment(0xE1, b"http://ns.adobe.com/xap/1.0/\0NAME Ada"),
            &segment(0xED, b"Photoshop 3.0\0CITY Bern"),
            &segment(0xE2, b"MPF\0SECOND"),
            &segment(0xE2, b"ICC_PROFILE\0\x01\x01profile"),
            &segment(0xFE, b"COMMENT"),
            &plain[2..],
            b"\xFF\xD8\xFF\xE1TRAILER\xFF\xD9",
        ]
        .concat()
    }

    const PRIVATE: [&str; 7] = ["PLACE", "NUMBER", "NAME", "CITY", "SECOND", "COMMENT", "TRAILER"];

    #[test]
    fn a_photo_keeps_its_picture_and_profile_and_nothing_else() {
        let photo = phone_photo();
        let clean = jpeg_picture_only(&photo).unwrap();
        let web = web_picture_only(&photo, "image/jpeg");
        for gone in PRIVATE {
            assert!(holds(&photo, gone.as_bytes()) && !holds(&clean, gone.as_bytes()) && !holds(&web, gone.as_bytes()), "{gone}");
        }
        assert!(holds(&clean, b"ICC_PROFILE\0\x01\x01profile") && !holds(&clean, b"Exif"));
        assert_eq!(jpeg_picture_only(&clean).as_deref(), Some(&clean[..]), "done once");
        // An SVG viewer turns the picture: it still knows how.
        assert_eq!((jpeg_orientation(&photo), jpeg_orientation(&web)), (Some(6), Some(6)));
        assert_eq!(web_picture_only(&web, "image/jpg"), web, "done once");
        let plain = encoded(craft_image_codecs::Format::Jpeg);
        assert_eq!(pixels(&jpeg_picture_only(&plain).unwrap()), pixels(&plain));
        assert_eq!(jpeg_orientation(&web_picture_only(&plain, "image/jpeg")), None);
    }

    #[test]
    fn a_png_and_a_webp_lose_their_metadata_and_keep_their_pixels() {
        let png = encoded(craft_image_codecs::Format::Png);
        let chunk = |kind: &[u8; 4], data: &[u8]| [&(data.len() as u32).to_be_bytes()[..], kind, data, &[0; 4]].concat();
        let end = png.len() - 12;
        let full =
            [&png[..33], &chunk(b"eXIf", b"PLACE"), &chunk(b"iTXt", b"NAME"), &png[33..end], &chunk(b"tIME", b"CITY"), &png[end..], b"TRAILER"]
                .concat();
        let clean = web_picture_only(&full, "image/png");
        assert!(!["PLACE", "NAME", "CITY", "TRAILER"].iter().any(|gone| holds(&clean, gone.as_bytes())));
        assert_eq!(pixels(&clean), pixels(&png));

        let webp = encoded(craft_image_codecs::Format::WebP);
        let chunk = |kind: &[u8; 4], data: &[u8]| {
            let pad = if data.len() % 2 == 1 { &[0][..] } else { &[] };
            [&kind[..], &(data.len() as u32).to_le_bytes(), data, pad].concat()
        };
        let picture = if webp.get(12..16) == Some(b"VP8X") { &webp[30..] } else { &webp[12..] };
        let body =
            [&chunk(b"VP8X", &[8 | 4, 0, 0, 0, 32, 0, 0, 16, 0, 0])[..], picture, &chunk(b"EXIF", b"PLACE"), &chunk(b"XMP ", b"NAME")].concat();
        let full = [&b"RIFF"[..], &(body.len() as u32 + 4).to_le_bytes(), b"WEBP", &body].concat();
        let clean = web_picture_only(&full, "image/webp");
        assert!(!holds(&clean, b"PLACE") && !holds(&clean, b"NAME"));
        assert_eq!(pixels(&clean), pixels(&webp));
    }

    #[test]
    fn what_cannot_be_walked_is_left_alone() {
        for broken in [
            &b""[..],
            b"\xFF\xD8",
            b"\xFF\xD8\xFF\xE1\0",
            b"\xFF\xD8\xFF\xE1\xFF\xFFshort",
            b"RIFF\0\0\0\0WEBPVP8 \xFF\0\0\0",
            b"\x89PNG\r\n\x1a\n\0\0",
        ] {
            assert_eq!(jpeg_picture_only(broken), None, "{broken:?}");
            for mime in ["image/jpeg", "image/png", "image/webp", "image/gif"] {
                assert_eq!(&*web_picture_only(broken, mime), broken);
            }
        }
    }
}
