//! The derive macros: variant names and specs, folder segments, labels, and rules.

mod common;

use cabinet::{Fit, Folders, Format, Kind, Variants};
use common::{ContactFolder, SharedFolder, Variant};

#[test]
fn variants_have_names_and_specs() {
    assert_eq!(Variant::all(), [Variant::Thumb, Variant::Card, Variant::Large]);
    assert_eq!(Variant::Thumb.name(), "thumb");
    assert_eq!(Variant::Large.name(), "wide");
    assert_eq!(Variant::from_name("card"), Some(Variant::Card));
    assert_eq!(Variant::from_name("large"), None);

    let thumb = Variant::Thumb.spec();
    assert_eq!(
        (thumb.width, thumb.height, thumb.fit, thumb.format),
        (Some(64), Some(64), Fit::Cover, Some(Format::Webp))
    );
    let card = Variant::Card.spec();
    assert_eq!(
        (card.fit, card.format, card.quality),
        (Fit::Contain, Some(Format::Jpeg), Some(70))
    );
    assert_eq!(Variant::Large.spec().height, None);
}

#[test]
fn folders_have_segments_labels_and_rules() {
    assert_eq!(ContactFolder::all().len(), 4);
    assert_eq!(ContactFolder::Images.segment(), "images");
    assert_eq!(ContactFolder::Images.label(), "Images");
    assert_eq!(ContactFolder::Documents.label(), "Contracts & letters");
    assert_eq!(SharedFolder::Templates.segment(), "templates");

    let images = ContactFolder::Images.rules();
    assert_eq!(images.accepts, [Kind::Image]);
    assert_eq!(images.variants, ["thumb", "card"]);
    assert_eq!(ContactFolder::Documents.rules().max_bytes, Some(1024 * 1024));
    assert_eq!(ContactFolder::Videos.rules().sources, ["youtube"]);
    assert!(ContactFolder::Avatar.rules().single);
    assert_eq!(SharedFolder::Templates.rules(), cabinet::Rules::new());
}
