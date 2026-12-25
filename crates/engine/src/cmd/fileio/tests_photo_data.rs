//! What a placed photo's camera wrote (the place, a name, a small picture) isn't in the files made
//! for others: neither in the picture they draw nor in the editable copy they carry.

use serde_json::{Value, json};

use super::*;

const PLANTED: [&str; 3] = ["PLACE 47.37 N", "NAME Ada Beispiel", "SMALL PICTURE"];

/// A real JPEG with the segments a phone writes, their planted words in them.
fn phone_photo() -> Vec<u8> {
    let mut plain = vec![];
    let pixels = image::RgbImage::from_fn(48, 32, |x, y| image::Rgb([x as u8 * 5, y as u8 * 7, 90]));
    image::DynamicImage::ImageRgb8(pixels).write_to(&mut std::io::Cursor::new(&mut plain), image::ImageFormat::Jpeg).unwrap();
    let segment = |marker: u8, data: &[u8]| [&[0xFF, marker][..], &((data.len() + 2) as u16).to_be_bytes(), data].concat();
    let exif = [b"Exif\0\0MM\0*\0\0\0\x08\0\0\0\0\0\0".as_slice(), PLANTED[0].as_bytes()].concat();
    let name = [b"http://ns.adobe.com/xap/1.0/\0".as_slice(), PLANTED[1].as_bytes()].concat();
    [&plain[..2], &segment(0xE1, &exif), &segment(0xE1, &name), &plain[2..], PLANTED[2].as_bytes()].concat()
}

/// The planted words in `bytes`.
fn planted(bytes: &[u8]) -> Vec<&'static str> {
    PLANTED.into_iter().filter(|word| bytes.windows(word.len()).any(|w| w == word.as_bytes())).collect()
}

/// The planted words in the one picture of the open document, which decodes to 48 × 32 pixels.
fn in_the_document(s: &Session) -> Vec<&'static str> {
    let doc = &s.doc().unwrap().doc;
    assert_eq!(doc.images.len(), 1, "one picture");
    let blob = doc.images.values().next().unwrap();
    assert_eq!(blob.pixel_size(), Some((48, 32)));
    planted(&blob.bytes)
}

#[test]
fn the_editable_copy_in_a_file_for_others_has_the_photo_without_its_data() {
    let photo = phone_photo();
    let base64 = vectorcraft_format::base64_encode(&photo);
    for (format, options) in [
        ("pdf", json!({"preserveEditing": true})),
        ("pdf", json!({})),
        ("ai", json!({})),
        ("ai", json!({"pdfCompatible": false})),
        ("ai", json!({"includeLinked": true})),
        ("eps", json!({})),
        ("svg", json!({"preserveEditing": true})),
        ("svgz", json!({"preserveEditing": true})),
    ] {
        let mut s = Session::new();
        s.execute("file.new", &json!({"width": 200, "height": 100})).unwrap();
        s.execute("file.place", &json!({"name": "photo.jpg", "dataBase64": base64, "at": [50, 40]})).unwrap();
        assert_eq!(in_the_document(&s), PLANTED, "the document keeps its photo as it is");
        let mut options = options;
        options["format"] = json!(format);
        let made = s.execute("document.export", &options).unwrap();
        let bytes = vectorcraft_format::base64_decode(made["dataBase64"].as_str().unwrap()).unwrap();
        assert_eq!(planted(&bytes), Vec::<&str>::new(), "{format} {options}");
        assert_eq!(in_the_document(&s), PLANTED, "{format}: the document still has its photo");
        let name = format!("a.{format}");
        let opened: Value = s.execute("document.open", &json!({"name": name, "dataBase64": vectorcraft_format::base64_encode(&bytes)})).unwrap();
        assert_eq!(opened["restored"], true, "{format} {options}: opens as it was: {opened}");
        assert_eq!(in_the_document(&s), Vec::<&str>::new(), "{format} {options}");
    }
}

#[test]
fn a_project_file_keeps_the_photo_as_it_is() {
    let mut s = Session::new();
    s.execute("file.new", &json!({"width": 200, "height": 100})).unwrap();
    s.execute("file.place", &json!({"name": "photo.jpg", "dataBase64": vectorcraft_format::base64_encode(&phone_photo()), "at": [50, 40]})).unwrap();
    let saved = vectorcraft_format::save(&s.doc().unwrap().doc, false);
    let back = vectorcraft_format::load(&saved).unwrap();
    assert_eq!(planted(&back.images.values().next().unwrap().bytes), PLANTED);
}
