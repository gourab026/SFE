// SPDX-License-Identifier: MIT

use super::*;

#[test]
fn the_row_tells_who_opens_folders() {
    let sfe = sfe_desktop_id();
    assert_eq!(
        classify(Some((&sfe, "SFE".into())), true, true),
        FolderDefault::Sfe
    );
    assert_eq!(
        classify(Some((&sfe, "SFE".into())), true, false),
        FolderDefault::Partly
    );
    assert_eq!(
        classify(
            Some(("org.gnome.Nautilus.desktop", "Files".into())),
            true,
            true
        ),
        FolderDefault::Other(Some("Files".into()))
    );
    assert_eq!(classify(None, true, false), FolderDefault::Other(None));
    assert_eq!(
        classify(
            Some(("org.gnome.Nautilus.desktop", "Files".into())),
            false,
            false
        ),
        FolderDefault::NotInstalled
    );
}

#[test]
fn each_state_offers_the_one_useful_action() {
    assert_eq!(wording(&FolderDefault::Sfe).1, "Undo");
    assert_eq!(wording(&FolderDefault::Partly).1, "Make SFE the default");
    let (text, action) = wording(&FolderDefault::Other(Some("Files".into())));
    assert_eq!(text, "Folders open in Files.");
    assert_eq!(action, "Make SFE the default");
    assert_eq!(
        wording(&FolderDefault::NotInstalled).0,
        "Install the SFE package to make it your default."
    );
}

#[test]
fn sfe_is_named_by_its_launcher() {
    assert_eq!(sfe_desktop_id(), "app.sfe.Sfe.desktop");
}
