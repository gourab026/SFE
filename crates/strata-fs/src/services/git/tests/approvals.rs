// SPDX-License-Identifier: MIT

use super::*;

#[test]
fn allowed_commands_are_remembered_until_they_change() {
    let repository = change::repository();
    let trap = repository.trap();
    repository.git(&["config", "filter.x.clean", &trap]);
    let file = repository.directory.path().join("state/allowed");
    let approvals = Approvals::at(file.clone());
    let ask = |approvals: &Approvals| match approvals.open(&repository.top) {
        Err(Denied::Ask(programs)) => Some(programs),
        Err(denied) => panic!("{denied:?}"),
        Ok(_) => None,
    };
    let programs = ask(&approvals).expect("asks first");
    approvals.allow(&programs).expect("saved");
    assert_eq!(ask(&Approvals::at(file)), None, "also after a restart");
    repository.git(&["config", "filter.x.clean", "other"]);
    assert!(ask(&approvals).is_some());
}
