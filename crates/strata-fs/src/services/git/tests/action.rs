// SPDX-License-Identifier: MIT

use super::*;

struct Work {
    repository: Repository,
    changer: Changer,
}

impl Work {
    /// Two commits, of which a server has the first and offers another.
    fn new() -> Self {
        let repository = change::repository();
        for (name, text) in [("a", "1\n"), ("b", "1\n")] {
            repository.write(name, text);
            repository.commit();
        }
        repository.git(&["switch", "-q", "-c", "theirs", "HEAD~1"]);
        repository.write("c", "from the server\n");
        repository.commit();
        repository.git(&["remote", "add", "origin", "/nowhere"]);
        repository.git(&["update-ref", "refs/remotes/origin/main", "theirs"]);
        repository.git(&["switch", "-q", "main"]);
        repository.git(&["branch", "-q", "--set-upstream-to=origin/main"]);
        let changer = Changer::open(&repository.top, None).expect("open");
        Self {
            repository,
            changer,
        }
    }

    fn id(&self, name: &str) -> String {
        self.repository.git(&["rev-parse", name])
    }

    /// The files by name, and the ids of the commits.
    fn preview(&self, action: &Action) -> (Vec<(Change, String)>, Vec<String>) {
        let Preview { files, commits } = self.changer.preview(action).expect("preview");
        let files = files.into_iter();
        let name = |path: PathBuf| path.to_string_lossy().into_owned();
        (
            files.map(|(change, path)| (change, name(path))).collect(),
            commits.into_iter().map(|commit| commit.id).collect(),
        )
    }
}

#[test]
fn a_preview_names_the_changes_the_next_commit_or_a_discard_would_take() {
    let work = Work::new();
    work.repository.write("a", "2\n");
    work.repository.write("new", "1\n");
    work.repository.git(&["add", "a"]);
    let modified = vec![(Change::Modified, "a".to_owned())];
    let added = vec![(Change::New, "new".to_owned())];
    let paths = || vec![PathBuf::from("a"), PathBuf::from("new")];
    for (action, files) in [
        (Action::Commit, &modified),
        (Action::Untick(paths()), &modified),
        (Action::Tick(paths()), &added),
        (Action::Discard(vec!["new".into()]), &added),
    ] {
        assert_eq!(work.preview(&action), (files.clone(), vec![]), "{action:?}");
    }
    let state = work.repository.git(&["status", "--porcelain"]);
    assert_eq!(state, "M  a\n?? new", "a preview changes nothing");
}

#[test]
fn a_preview_names_the_commits_that_would_be_sent_brought_or_lost() {
    let work = Work::new();
    let (mine, theirs) = (work.id("main"), work.id("theirs"));
    let brought = vec![(Change::New, "c".to_owned())];
    for (action, files, commits) in [
        (Action::Push, vec![], vec![&mine]),
        (Action::UndoCommit, vec![], vec![&mine]),
        (Action::Pull, brought.clone(), vec![&theirs]),
        (Action::MergeUpstream, brought, vec![&theirs]),
        (Action::Fetch, vec![], vec![]),
        // The server has the same commit.
        (Action::DeleteBranch("theirs".into()), vec![], vec![]),
        (Action::DeleteBranch("main".into()), vec![], vec![&mine]),
        (
            Action::Revert(mine.clone()),
            vec![(Change::New, "b".to_owned())],
            vec![&mine],
        ),
    ] {
        let commits: Vec<String> = commits.into_iter().cloned().collect();
        assert_eq!(work.preview(&action), (files, commits), "{action:?}");
    }
    let switch = work.preview(&Action::Switch("theirs".into())).0;
    let names: Vec<_> = switch.iter().map(|(_, name)| name.as_str()).collect();
    assert_eq!(names, ["b", "c"]);
}
