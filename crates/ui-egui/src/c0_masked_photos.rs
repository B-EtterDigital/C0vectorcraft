//! A photo behind a mask goes into a PDF, AI or SVG file whole: the mask is drawn over it, and
//! whoever opens the file can take it away. The windows that write those files say so when the
//! drawing has such a photo, with a button that turns what shows of it into a picture of its own.

use std::sync::Arc;

use serde_json::json;
use vectorcraft_doc::{Document, Node, NodeId, NodeKind};

use crate::theme::Tokens;
use crate::{VectorcraftApp, widgets};

/// Pixels per inch of a flattened photo: print quality, and undo brings the photo back.
const FLATTENED_PPI: u32 = 300;

/// What of the drawing hides part of a photo.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Masked {
    /// The outermost clip groups and objects with an opacity mask that hold a photo.
    objects: Vec<NodeId>,
    /// A layer that clips its art holds a photo: a layer can't be flattened into a picture.
    layers: bool,
}

impl Masked {
    fn is_empty(&self) -> bool {
        self.objects.is_empty() && !self.layers
    }
}

pub(crate) fn masked(doc: &Document) -> Masked {
    let mut found = Masked::default();
    for layer in &doc.layers {
        look(layer, &mut found);
    }
    found
}

fn look(n: &Node, found: &mut Masked) {
    let hides = matches!(n.kind, NodeKind::Group { clip: true, .. } | NodeKind::Layer { clip: true, .. }) || n.extras().mask.is_some();
    if hides && holds_photo(n) {
        if !matches!(n.kind, NodeKind::Layer { .. }) {
            found.objects.push(n.id);
            return;
        }
        found.layers = true;
    }
    for c in children(n) {
        look(c, found);
    }
}

fn holds_photo(n: &Node) -> bool {
    matches!(n.kind, NodeKind::Image(_)) || children(n).any(|c| holds_photo(c))
}

fn children(n: &Node) -> impl Iterator<Item = &Arc<Node>> {
    n.children().into_iter().flatten()
}

/// The line, when it applies, with its button for the photos that can be flattened.
pub(crate) fn note(app: &mut VectorcraftApp, ui: &mut egui::Ui) {
    let Some(found) = app.session.active().map(|st| masked(&st.doc)).filter(|found| !found.is_empty()) else { return };
    let t = Tokens::get(ui.ctx());
    let line = tl!("A photo behind a mask goes into the file whole. Flatten it first if the hidden part is private.");
    ui.label(egui::RichText::new(line).color(t.text));
    if !found.objects.is_empty() {
        ui.add_space(4.0);
        if widgets::secondary_button(ui, tl!("Flatten the photo")).clicked()
            && let Err(e) = flatten(app, &found.objects)
        {
            app.status(e);
        }
    }
    ui.add_space(8.0);
}

/// Each of `objects` as a picture of what shows of it (Object › Rasterize), one undo step each.
fn flatten(app: &mut VectorcraftApp, objects: &[NodeId]) -> Result<(), String> {
    for id in objects {
        app.run("select.set", json!({ "ids": [id.0] }))?;
        app.run("object.rasterize", json!({ "ppi": FLATTENED_PPI, "background": "transparent" }))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use vectorcraft_doc::{Appearance, ImageBlob, ImageObject};
    use vectorcraft_engine::Session;
    use vectorcraft_geom::{Affine, PathData, Rect};

    fn photo(id: u64) -> Arc<Node> {
        let image =
            ImageObject { key: "p".into(), width: 8, height: 8, xf: Affine::scale(10.0), link: None, placement: Default::default(), pixels: None };
        Arc::new(Node::new(NodeId(id), NodeKind::Image(Box::new(image))))
    }

    fn window(id: u64) -> Arc<Node> {
        Arc::new(Node::path(
            NodeId(id),
            PathData::from_bezpath(&vectorcraft_geom::Shape::to_path(&Rect::new(0.0, 0.0, 20.0, 20.0), 0.1)),
            Appearance::default(),
        ))
    }

    fn group(id: u64, clip: bool, children: Vec<Arc<Node>>) -> Arc<Node> {
        Arc::new(Node::new(NodeId(id), NodeKind::Group { children, clip }))
    }

    fn drawing(art: Vec<Arc<Node>>) -> Document {
        let mut doc = Document::new(100.0, 100.0);
        let mut png = Vec::new();
        image::RgbImage::from_pixel(8, 8, image::Rgb([200, 30, 30])).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        doc.images.insert("p".into(), ImageBlob::png(png));
        let layer = doc.layers.first_mut().unwrap();
        *Arc::make_mut(layer).children_mut().unwrap() = art;
        doc
    }

    #[test]
    fn only_a_photo_that_a_mask_hides_is_named() {
        assert!(masked(&drawing(vec![photo(10), group(11, false, vec![photo(12)]), group(13, true, vec![window(14), window(15)])])).is_empty());
        // The outermost mask is the one to flatten.
        let nested = group(20, true, vec![window(21), group(22, true, vec![window(23), photo(24)])]);
        let found = masked(&drawing(vec![group(19, false, vec![nested]), photo(25)]));
        assert_eq!(found, Masked { objects: vec![NodeId(20)], layers: false });
        // A layer that clips is said, and the masks inside it can still be flattened.
        let mut doc = drawing(vec![window(30), photo(31), group(32, true, vec![window(33), photo(34)])]);
        if let NodeKind::Layer { clip, .. } = &mut Arc::make_mut(doc.layers.first_mut().unwrap()).kind {
            *clip = true;
        }
        assert_eq!(masked(&doc), Masked { objects: vec![NodeId(32)], layers: true });
    }

    #[test]
    fn flattening_leaves_a_picture_of_what_shows() {
        let mut app = VectorcraftApp::new(Session::new(), Default::default());
        let doc = drawing(vec![group(40, true, vec![window(41), photo(42)])]);
        app.session.add_document(doc, None);
        let found = app.session.active().map(|st| masked(&st.doc)).unwrap();
        assert_eq!(found.objects, vec![NodeId(40)]);
        flatten(&mut app, &found.objects).unwrap();
        let st = app.session.active().unwrap();
        assert!(masked(&st.doc).is_empty());
        let shown = children(&st.doc.layers[0]).find(|n| matches!(n.kind, NodeKind::Image(_))).unwrap();
        let NodeKind::Image(image) = &shown.kind else { panic!("a picture") };
        // 20 × 20 points of the 80 × 80 the photo covers, at 300 ppi.
        assert_eq!((image.width, image.height), (84, 84));
    }
}
