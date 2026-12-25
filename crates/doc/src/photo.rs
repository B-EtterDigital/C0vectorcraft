//! What of a placed photo goes into an exported file: its picture and its colour profile.
//!
//! A photo's file also holds what the camera and other programs wrote: the place, the camera's
//! number, the photographer's name, and a small picture of the whole photo as it was taken.

use std::borrow::Cow;
use std::sync::Arc;

use crate::{Document, ImageBlob};

const PNG: &str = "image/png";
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
        // As decoders do: what stands between two segments (fill bytes, or anything else) is skipped.
        let marker = loop {
            match *jpeg.get(at..at + 2)? {
                [0xFF, marker @ (1..=0xFE)] => break marker,
                _ => at += 1,
            }
        };
        // Markers without data.
        if matches!(marker, 1 | 0xD0..=0xD8) {
            at += 2;
            continue;
        }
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

impl ImageBlob {
    /// This picture for a file others get, without what its camera and other programs wrote beside
    /// it: a JPEG as [`jpeg_picture_only`] with its EXIF orientation, a PNG and a WebP without their
    /// metadata chunks, a CMYK TIFF with its inks and profile alone. One that can't be walked is
    /// written anew from its pixels, as a PNG; `None` when those can't be read either. A GIF, and
    /// what isn't pixels (an SVG), stay as they are.
    pub fn without_data(&self) -> Option<Cow<'_, Self>> {
        use craft_image_codecs::Format;
        let bytes = self.bytes.as_slice();
        let (mime, clean) = match craft_image_codecs::detect(bytes) {
            None | Some(Format::Gif) => return Some(Cow::Borrowed(self)),
            Some(Format::Jpeg) => ("image/jpeg", jpeg_for_viewers(bytes)),
            Some(Format::Png) => (PNG, png_picture_only(bytes)),
            Some(Format::WebP) => ("image/webp", webp_picture_only(bytes)),
            Some(Format::Tiff) => ("image/tiff", cmyk_tiff_anew(bytes)),
            Some(_) => (PNG, None),
        };
        let (mime, clean) = match clean {
            Some(same) if same == bytes => return Some(Cow::Borrowed(self)),
            Some(clean) => (mime, clean),
            None => (PNG, drawn_anew(bytes)?),
        };
        let clean = Arc::new(clean);
        // A blob whose file wasn't read holds its preview as its bytes, too.
        let proxy = if self.is_proxy() { Some(clean.clone()) } else { self.proxy.clone() };
        Some(Cow::Owned(Self { mime: mime.into(), bytes: clean, proxy }))
    }
}

/// `doc` as a file others get carries it, to be edited again: its pictures without the data beside
/// them ([`ImageBlob::without_data`]), and a crossed-out tile for one that can't be read.
pub fn with_pictures_only(doc: Cow<'_, Document>) -> Cow<'_, Document> {
    let clean: Vec<(String, ImageBlob)> = (doc.images.iter())
        .filter_map(|(key, blob)| match blob.without_data() {
            Some(Cow::Borrowed(_)) => None,
            Some(Cow::Owned(clean)) => Some((key.clone(), clean)),
            None => Some((key.clone(), ImageBlob::png(crate::links::missing_placeholder().unwrap_or_default()))),
        })
        .collect();
    if clean.is_empty() {
        return doc;
    }
    let mut kept = doc.into_owned();
    kept.images.extend(clean);
    Cow::Owned(kept)
}

/// CMYK TIFF `bytes` written again with their inks, resolution and CMYK ICC profile and nothing
/// else the file holds; `None` for others, as [`crate::cmyk::turned_cmyk`].
fn cmyk_tiff_anew(bytes: &[u8]) -> Option<Vec<u8>> {
    crate::cmyk::turned_cmyk(bytes, image::metadata::Orientation::NoTransforms, crate::ppi::resolution(bytes)).map(|(tiff, _)| tiff)
}

/// The pixels of image `bytes` as a PNG with their resolution and colour profile, and nothing else
/// the file holds; `None` when they can't be read.
fn drawn_anew(bytes: &[u8]) -> Option<Vec<u8>> {
    use image::{DynamicImage as D, ImageEncoder as _};
    let (img, icc) = crate::decode::decode_within(bytes, crate::MAX_RASTER_ALLOC).ok()??;
    let img = match img {
        D::ImageRgb32F(_) | D::ImageRgba32F(_) => D::ImageRgba8(img.into_rgba8()),
        whole => whole,
    };
    let mut png = Vec::new();
    let mut encoder = image::codecs::png::PngEncoder::new(&mut png);
    let space = if img.color().has_color() { *b"RGB " } else { *b"GRAY" };
    if let Some(icc) = icc.filter(|icc| crate::cmyk::icc_color_space(icc) == Some(space)) {
        // A profile the encoder doesn't take leaves the image without one.
        let _ = encoder.set_icc_profile(icc);
    }
    img.write_with_encoder(encoder).ok()?;
    Some(match crate::ppi::resolution(bytes) {
        Some(ppi) => crate::ppi::with_png_resolution(&png, ppi),
        None => png,
    })
}

/// [`jpeg_picture_only`] for a web page or an SVG, which turn a JPEG as its EXIF orientation says:
/// with that orientation.
fn jpeg_for_viewers(bytes: &[u8]) -> Option<Vec<u8>> {
    let jpeg = jpeg_picture_only(bytes)?;
    Some(match jpeg_orientation(bytes) {
        Some(turn @ 2..=8) => with_orientation(&jpeg, turn),
        _ => jpeg,
    })
}

/// `png` with only the chunks its picture needs. A file that is cut off keeps what there is of its
/// last chunk, as a viewer shows the picture as far as it goes; `None` without any.
fn png_picture_only(png: &[u8]) -> Option<Vec<u8>> {
    let mut rest = png.strip_prefix(PNG_SIGNATURE)?;
    let mut out = PNG_SIGNATURE.to_vec();
    while let (Some(length), Some(kind)) = (rest.first_chunk().copied(), rest.get(4..8)) {
        let end = usize::try_from(u32::from_be_bytes(length)).ok()?.checked_add(12)?;
        let (chunk, after) = rest.split_at_checked(end).unwrap_or((rest, &[]));
        if PNG_CHUNKS.iter().any(|keep| *keep == kind) {
            out.extend(chunk);
        }
        if kind == b"IEND" {
            break;
        }
        rest = after;
    }
    (out.len() > PNG_SIGNATURE.len()).then_some(out)
}

/// [`png_picture_only`] for a WebP.
fn webp_picture_only(webp: &[u8]) -> Option<Vec<u8>> {
    let mut rest = webp.strip_prefix(b"RIFF")?.get(4..)?.strip_prefix(b"WEBP")?;
    let mut chunks = Vec::new();
    while let (Some(kind), Some(length)) = (rest.get(..4), rest.get(4..8)) {
        let length = usize::try_from(u32::from_le_bytes(length.try_into().ok()?)).ok()?;
        let end = length.checked_add(8)?;
        let chunk = rest.get(..end).unwrap_or(rest);
        if kind == b"VP8X" {
            // Its flags say which chunks follow: no EXIF (8) and no XMP (4) any more.
            let mut header = chunk.to_vec();
            if let Some(flags) = header.get_mut(8) {
                *flags &= !(8 | 4);
            }
            chunks.extend(header);
        } else if kind != b"EXIF" && kind != b"XMP " {
            chunks.extend(chunk);
            if length % 2 == 1 {
                chunks.push(0);
            }
        }
        rest = rest.get(end + length % 2..).unwrap_or_default();
    }
    if chunks.is_empty() {
        return None;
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

    fn without_data(bytes: &[u8], mime: &str) -> Vec<u8> {
        ImageBlob::new(mime, bytes.to_vec()).without_data().unwrap().bytes.to_vec()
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
        let web = without_data(&photo, "image/jpeg");
        for gone in PRIVATE {
            assert!(holds(&photo, gone.as_bytes()) && !holds(&clean, gone.as_bytes()) && !holds(&web, gone.as_bytes()), "{gone}");
        }
        assert!(holds(&clean, b"ICC_PROFILE\0\x01\x01profile") && !holds(&clean, b"Exif"));
        assert_eq!(jpeg_picture_only(&clean).as_deref(), Some(&clean[..]), "done once");
        // An SVG viewer turns the picture: it still knows how.
        assert_eq!((jpeg_orientation(&photo), jpeg_orientation(&web)), (Some(6), Some(6)));
        assert!(matches!(ImageBlob::new("image/jpg", web).without_data(), Some(Cow::Borrowed(_))), "done once");
        let plain = encoded(craft_image_codecs::Format::Jpeg);
        assert_eq!(pixels(&jpeg_picture_only(&plain).unwrap()), pixels(&plain));
        assert_eq!(jpeg_orientation(&without_data(&plain, "image/jpeg")), None);
    }

    #[test]
    fn a_png_and_a_webp_lose_their_metadata_and_keep_their_pixels() {
        let png = encoded(craft_image_codecs::Format::Png);
        let chunk = |kind: &[u8; 4], data: &[u8]| [&(data.len() as u32).to_be_bytes()[..], kind, data, &[0; 4]].concat();
        let end = png.len() - 12;
        let full =
            [&png[..33], &chunk(b"eXIf", b"PLACE"), &chunk(b"iTXt", b"NAME"), &png[33..end], &chunk(b"tIME", b"CITY"), &png[end..], b"TRAILER"]
                .concat();
        let clean = without_data(&full, "image/png");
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
        let clean = without_data(&full, "image/webp");
        assert!(!holds(&clean, b"PLACE") && !holds(&clean, b"NAME"));
        assert_eq!(pixels(&clean), pixels(&webp));
    }

    #[test]
    fn a_photo_that_cannot_be_walked_is_drawn_anew_or_left_out() {
        // Bytes between two segments and a marker without data, which decoders skip.
        let photo = phone_photo();
        let odd = [&photo[..2], &[0xFF, 0x01], b"PLACE", &photo[2..]].concat();
        assert_eq!(jpeg_picture_only(&odd), jpeg_picture_only(&photo));
        // Any other picture is written anew from its pixels.
        let bmp = encoded(craft_image_codecs::Format::Bmp);
        let blob = ImageBlob::new("image/bmp", [&bmp[..], b"PLACE"].concat());
        let clean = blob.without_data().unwrap();
        assert_eq!((clean.mime.as_str(), pixels(&clean.bytes)), ("image/png", pixels(&bmp)));
        assert!(!holds(&clean.bytes, b"PLACE"));
        // A file that is cut off keeps what there is of its picture, and nothing of its data.
        let png = encoded(craft_image_codecs::Format::Png);
        let cut = &png[..png.len() - 20];
        assert_eq!(without_data(cut, "image/png"), cut);
        let webp = encoded(craft_image_codecs::Format::WebP);
        for (picture, mime, data) in
            [(&png[..png.len() - 12], "image/png", &b"\0\0\xFF\xFFeXIfPLACE"[..]), (&webp[..], "image/webp", b"EXIF\xFF\0\0\0PLACE")]
        {
            assert!(!holds(&without_data(&[picture, data].concat(), mime), b"PLACE"), "{mime}");
        }

        // Its header says JPEG, PNG, WebP or TIFF and no pixels can be read: nothing of it is given on.
        for broken in [&b"\xFF\xD8\xFF\xE1\0"[..], b"\xFF\xD8\xFF\xE1\xFF\xFFPLACE", b"RIFF\0\0\0\0WEBP", b"\x89PNG\r\n\x1a\n\0\0", b"II*\0PLACE"] {
            assert!(ImageBlob::new("image/jpeg", broken.to_vec()).without_data().is_none(), "{broken:?}");
        }
        // Not pixels: an SVG, and nothing at all.
        for (mime, whole) in [("image/svg+xml", &b"<svg/>"[..]), ("image/png", b"")] {
            assert!(matches!(ImageBlob::new(mime, whole.to_vec()).without_data(), Some(Cow::Borrowed(_))));
        }
    }

    #[test]
    fn a_cmyk_tiff_keeps_its_inks_and_nothing_else() {
        let inks: Vec<u8> = (0..4 * 3 * 4).map(|i| (i * 5) as u8).collect();
        let inks = crate::cmyk::Inks { width: 4, height: 3, data: inks };
        let tiff = ImageBlob::cmyk_tiff(&inks).unwrap();
        let named = ImageBlob::new("image/tiff", [&tiff.bytes[..], b"NAME Ada"].concat());
        let clean = named.without_data().unwrap();
        assert!(clean.mime == "image/tiff" && !holds(&clean.bytes, b"NAME"));
        assert_eq!(clean.cmyk().unwrap().data, inks.data);
    }

    #[test]
    fn the_copy_for_others_has_clean_pictures_and_the_document_its_own() {
        let mut doc = Document::new(10.0, 10.0);
        assert!(matches!(with_pictures_only(Cow::Borrowed(&doc)), Cow::Borrowed(_)));
        doc.images.insert("photo".into(), ImageBlob::new("image/jpeg", phone_photo()));
        doc.images.insert("broken".into(), ImageBlob::new("image/jpeg", b"\xFF\xD8\xFF\xE1\xFF\xFFPLACE".to_vec()));
        let copy = with_pictures_only(Cow::Borrowed(&doc));
        assert!(copy.images.values().all(|b| !PRIVATE.iter().any(|gone| holds(&b.bytes, gone.as_bytes()))));
        assert_eq!(copy.images["broken"].pixel_size(), Some((crate::links::MISSING_SIDE, crate::links::MISSING_SIDE)));
        assert!(holds(&doc.images["photo"].bytes, b"PLACE"));
    }
}
