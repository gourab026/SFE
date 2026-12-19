// SPDX-License-Identifier: MIT

use super::*;
use crate::services::projects::Item;

#[test]
fn a_project_opens_its_saved_tabs_else_its_folders_else_its_page() {
    let mut project = Project::new("Site".to_owned(), String::new(), String::new());
    let page = project.location().expect("project page");
    let tabs = |project: &Project| session_for(project).expect("session").tabs;
    assert_eq!(tabs(&project), [page]);

    let folder = Location::local("/srv/site");
    project.add(Item::for_location(&folder, true).expect("folder"));
    assert_eq!(tabs(&project), [folder]);

    let saved = [Location::local("/srv/a"), Location::local("/srv/b")];
    project.tabs = tabs_session::session_contents(&saved, 1, None).ok();
    let session = session_for(&project).expect("session");
    assert_eq!(session.tabs, saved);
    assert_eq!(session.active, 1);

    project.tabs = Some("damaged".to_owned());
    assert_eq!(tabs(&project), [Location::local("/srv/site")]);
}
