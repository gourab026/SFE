// SPDX-License-Identifier: MIT

//! Folder outlines on a 96 × 96 grid. Details may use `{shade}` and `{shine}` for a darker
//! and a lighter tone of the folder's own color.

use crate::model::FolderShape;

pub(super) struct ShapeArt {
    /// Drawn behind the front in a darker tone.
    pub(super) back: &'static str,
    /// SVG between the back and the front, such as paper.
    pub(super) inside: &'static str,
    /// The panel that takes the color, texture, finish and cover picture.
    pub(super) front: &'static str,
    /// SVG over the front, such as a clasp or rings.
    pub(super) details: &'static str,
    /// Left, top, width and height of `front`.
    pub(super) front_box: (f64, f64, f64, f64),
    /// Where the symbol sits: its center and size.
    pub(super) face: (f64, f64, f64),
}

const PLAIN: ShapeArt = ShapeArt {
    back: "",
    inside: "",
    front: "",
    details: "",
    front_box: (8.0, 8.0, 80.0, 80.0),
    face: (48.0, 48.0, 36.0),
};

const CLASSIC: ShapeArt = ShapeArt {
    front: "M80 80a8 8 0 0 0 8-8V32a8 8 0 0 0-8-8H48.4a8 8 0 0 1-6.76-3.6L38.4 15.6A8 8 0 0 0 31.72 12H16a8 8 0 0 0-8 8v52a8 8 0 0 0 8 8Z",
    front_box: (8.0, 12.0, 80.0, 68.0),
    face: (48.0, 53.0, 52.0),
    ..PLAIN
};

const SOLID: ShapeArt = ShapeArt {
    back: "M8 26a8 8 0 0 1 8-8h18a8 8 0 0 1 5.6 2.3L45.5 26H80a8 8 0 0 1 8 8v37a8 8 0 0 1-8 8H16a8 8 0 0 1-8-8Z",
    inside: r##"<rect x="14" y="29" width="68" height="16" rx="3" fill="#fff" fill-opacity=".85"/>"##,
    front: "M8 42a7 7 0 0 1 7-7h66a7 7 0 0 1 7 7v29a8 8 0 0 1-8 8H16a8 8 0 0 1-8-8Z",
    front_box: (8.0, 35.0, 80.0, 44.0),
    face: (48.0, 57.0, 36.0),
    ..PLAIN
};

const SOFT: ShapeArt = ShapeArt {
    back: "M6 32a14 14 0 0 1 14-14h12a12 12 0 0 1 8.5 3.5L45 26h31a14 14 0 0 1 14 14v26a14 14 0 0 1-14 14H20A14 14 0 0 1 6 66Z",
    front: "M6 48a13 13 0 0 1 13-13h58a13 13 0 0 1 13 13v18a14 14 0 0 1-14 14H20A14 14 0 0 1 6 66Z",
    front_box: (6.0, 35.0, 84.0, 45.0),
    face: (48.0, 57.5, 36.0),
    ..PLAIN
};

const SHARP: ShapeArt = ShapeArt {
    back: "M8 18h28l8 9h44v52H8Z",
    front: "M8 36h71l9 9v34H17l-9-9Z",
    front_box: (8.0, 36.0, 80.0, 43.0),
    face: (48.0, 57.5, 36.0),
    ..PLAIN
};

const SLIM: ShapeArt = ShapeArt {
    front: "M8 28a5 5 0 0 1 5-5h22l7 8h41a5 5 0 0 1 5 5v36a5 5 0 0 1-5 5H13a5 5 0 0 1-5-5Z",
    details: r#"<path d="M8 40h80" stroke="{shade}" stroke-width="2"/>"#,
    front_box: (8.0, 23.0, 80.0, 54.0),
    face: (48.0, 59.0, 32.0),
    ..PLAIN
};

const OPEN: ShapeArt = ShapeArt {
    back: "M10 26a7 7 0 0 1 7-7h17l8 8h33a7 7 0 0 1 7 7v38H10Z",
    inside: r##"<rect x="18" y="32" width="56" height="26" rx="3" fill="#fff" fill-opacity=".85"/>"##,
    front: "M20.5 46a7 7 0 0 1 6.6-4.8H86a5 5 0 0 1 4.8 6.5L82.5 74.2A7 7 0 0 1 75.8 79H14a5 5 0 0 1-4.8-6.5Z",
    front_box: (9.0, 41.0, 82.0, 38.0),
    face: (50.0, 60.0, 32.0),
    ..PLAIN
};

const BINDER: ShapeArt = ShapeArt {
    back: "M12 16a6 6 0 0 1 6-6h18v76H18a6 6 0 0 1-6-6Z",
    front: "M30 10h46a6 6 0 0 1 6 6v64a6 6 0 0 1-6 6H30Z",
    details: r#"<path d="M30 10v76" stroke="{shade}" stroke-width="2"/><circle cx="21" cy="72" r="4" fill="none" stroke="{shine}" stroke-width="2.5"/><rect x="17" y="20" width="8" height="26" rx="2" fill="{shine}"/>"#,
    front_box: (30.0, 10.0, 52.0, 76.0),
    face: (56.0, 46.0, 36.0),
    ..PLAIN
};

const ENVELOPE: ShapeArt = ShapeArt {
    front: "M8 28a6 6 0 0 1 6-6h68a6 6 0 0 1 6 6v42a6 6 0 0 1-6 6H14a6 6 0 0 1-6-6Z",
    details: r#"<path d="M10 25l34 21a8 8 0 0 0 8 0l34-21" fill="none" stroke="{shade}" stroke-width="3" stroke-linecap="round" stroke-linejoin="round"/>"#,
    front_box: (8.0, 22.0, 80.0, 54.0),
    face: (48.0, 61.0, 25.0),
    ..PLAIN
};

const NOTEBOOK: ShapeArt = ShapeArt {
    front: "M20 14a6 6 0 0 1 6-6h48a6 6 0 0 1 6 6v68a6 6 0 0 1-6 6H26a6 6 0 0 1-6-6Z",
    details: r#"<path d="M14 20h12M14 34h12M14 48h12M14 62h12M14 76h12" stroke="{shade}" stroke-width="7" stroke-linecap="round"/><path d="M14 20h12M14 34h12M14 48h12M14 62h12M14 76h12" stroke="{shine}" stroke-width="4" stroke-linecap="round"/>"#,
    front_box: (20.0, 8.0, 60.0, 80.0),
    face: (54.0, 48.0, 38.0),
    ..PLAIN
};

const BOOK: ShapeArt = ShapeArt {
    back: "M16 18a10 10 0 0 1 10-10h54v80H26a10 10 0 0 1-10-10Z",
    inside: r##"<path d="M24 73h56v10H26a5 5 0 0 1-2-10Z" fill="#fff" fill-opacity=".9"/>"##,
    front: "M16 18a10 10 0 0 1 10-10h51a3 3 0 0 1 3 3v62H26a10 10 0 0 0-10 5Z",
    details: r#"<path d="M27 8v65" stroke="{shade}" stroke-width="2"/>"#,
    front_box: (16.0, 8.0, 64.0, 70.0),
    face: (53.5, 40.0, 36.0),
};

const PARCEL: ShapeArt = ShapeArt {
    back: "M8 34 20 17a4 4 0 0 1 3.3-1.7h49.4A4 4 0 0 1 76 17l12 17Z",
    front: "M8 34h80v42a6 6 0 0 1-6 6H14a6 6 0 0 1-6-6Z",
    details: r#"<path d="M42 15.3h12V46l-6-4-6 4Z" fill="{shine}"/>"#,
    front_box: (8.0, 34.0, 80.0, 48.0),
    face: (48.0, 63.0, 28.0),
    ..PLAIN
};

const BRIEFCASE: ShapeArt = ShapeArt {
    back: "M33 26v-7a7 7 0 0 1 7-7h16a7 7 0 0 1 7 7v7h-7v-7H40v7Z",
    front: "M8 32a7 7 0 0 1 7-7h66a7 7 0 0 1 7 7v42a7 7 0 0 1-7 7H15a7 7 0 0 1-7-7Z",
    details: r#"<path d="M8 41h80" stroke="{shade}" stroke-width="2"/><rect x="23" y="36" width="8" height="10" rx="2" fill="{shine}"/><rect x="65" y="36" width="8" height="10" rx="2" fill="{shine}"/>"#,
    front_box: (8.0, 25.0, 80.0, 56.0),
    face: (48.0, 62.0, 30.0),
    ..PLAIN
};

const VAULT: ShapeArt = ShapeArt {
    back: "M20 78h13v10H20ZM63 78h13v10H63ZM7 26h10v12H7ZM7 54h10v12H7Z",
    front: "M12 18a8 8 0 0 1 8-8h56a8 8 0 0 1 8 8v56a8 8 0 0 1-8 8H20a8 8 0 0 1-8-8Z",
    details: r#"<circle cx="48" cy="46" r="26" fill="none" stroke="{shade}" stroke-width="3"/><path d="M48 14v6M48 72v6M16 46h6M74 46h6" stroke="{shine}" stroke-width="4" stroke-linecap="round"/>"#,
    front_box: (12.0, 10.0, 72.0, 72.0),
    face: (48.0, 46.0, 30.0),
    ..PLAIN
};

const CLOUD: ShapeArt = ShapeArt {
    front: "M28 76a19 19 0 0 1-2.6-37.8A24 24 0 0 1 72 36.5 20 20 0 0 1 70 76Z",
    front_box: (9.0, 16.0, 82.0, 60.0),
    face: (48.0, 55.0, 32.0),
    ..PLAIN
};

const VINYL: ShapeArt = ShapeArt {
    back: "M58 16a32 32 0 1 1 0 64a32 32 0 1 1 0-64Z",
    inside: r#"<circle cx="58" cy="48" r="26" fill="none" stroke="{shine}" stroke-width="1.5"/><circle cx="58" cy="48" r="20" fill="none" stroke="{shine}" stroke-width="1.5"/>"#,
    front: "M8 18a4 4 0 0 1 4-4h54a4 4 0 0 1 4 4v60a4 4 0 0 1-4 4H12a4 4 0 0 1-4-4Z",
    front_box: (8.0, 14.0, 62.0, 68.0),
    face: (39.0, 48.0, 40.0),
    ..PLAIN
};

const PHOTO: ShapeArt = ShapeArt {
    back: "M13 11a4 4 0 0 1 4-4h62a4 4 0 0 1 4 4v74a4 4 0 0 1-4 4H17a4 4 0 0 1-4-4Z",
    inside: r##"<rect x="15" y="9" width="66" height="78" rx="3" fill="#f8fafc"/>"##,
    front: "M20 16a2 2 0 0 1 2-2h52a2 2 0 0 1 2 2v50a2 2 0 0 1-2 2H22a2 2 0 0 1-2-2Z",
    front_box: (20.0, 14.0, 56.0, 54.0),
    face: (48.0, 41.0, 36.0),
    ..PLAIN
};

pub(super) fn art(shape: FolderShape) -> &'static ShapeArt {
    match shape {
        FolderShape::Classic => &CLASSIC,
        FolderShape::Solid => &SOLID,
        FolderShape::Soft => &SOFT,
        FolderShape::Sharp => &SHARP,
        FolderShape::Slim => &SLIM,
        FolderShape::Open => &OPEN,
        FolderShape::Binder => &BINDER,
        FolderShape::Envelope => &ENVELOPE,
        FolderShape::Notebook => &NOTEBOOK,
        FolderShape::Book => &BOOK,
        FolderShape::Parcel => &PARCEL,
        FolderShape::Briefcase => &BRIEFCASE,
        FolderShape::Vault => &VAULT,
        FolderShape::Cloud => &CLOUD,
        FolderShape::Vinyl => &VINYL,
        FolderShape::Photo => &PHOTO,
    }
}
