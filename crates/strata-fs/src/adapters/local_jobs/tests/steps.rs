// SPDX-License-Identifier: MIT

use super::*;
use crate::model::action::examples::ACTION_EXAMPLES;
use crate::services::{JobRequest, JobService, JobStatus};

/// Copies each file into a new one with `suffix` added, and reports it.
fn copier(suffix: &str) -> String {
    format!(
        "while IFS= read -r -d '' path; do\n\
             cat -- \"$path\" > \"$path{suffix}\"\n\
             printf '{suffix}' >> \"$path{suffix}\"\n\
             printf '{{\"event\":\"output\",\"path\":\"%s\"}}\\n' \"$path{suffix}\" >> \"$STRATA_ACTION_PROGRESS\"\n\
         done < \"$STRATA_ACTION_PATHS\"\n"
    )
}

fn bash(fixture: &Fixture, id: &str, source: &str, mode: ExecutionMode) {
    fixture.action(id, &script(ActionRuntime::Bash, "run.sh", source), mode);
}

fn save(fixture: &Fixture, definition: ActionDefinition) {
    fixture
        .store
        .write(&ActionWriteRequest {
            definition,
            script: None,
        })
        .expect("definition writes");
}

fn load(fixture: &Fixture, id: &str) -> Rc<ActionHandle> {
    let stored = fixture.store.locate(fixture.store.load());
    Rc::new(stored.get(id).expect("loads").clone())
}

fn chain(fixture: &Fixture, steps: &[&str]) -> Rc<ActionHandle> {
    let definition = ActionDefinition::parse(&format!(
        "schema_version = 1\nid = \"chain\"\nname = \"Chain\"\n[when]\n[run]\nruntime = \"steps\"\nsteps = {steps:?}\n"
    ))
    .expect("macro parses");
    fixture
        .store
        .create(&ActionWriteRequest {
            definition,
            script: None,
        })
        .expect("macro writes");
    load(fixture, "chain")
}

fn files(fixture: &Fixture) -> [PathBuf; 2] {
    ["a", "b"].map(|name| {
        let path = fixture.path().join(name);
        fs::write(&path, name).expect("input");
        path
    })
}

#[test]
fn each_step_works_on_what_the_step_before_it_made() {
    let fixture = Fixture::new();
    bash(&fixture, "one", &copier(".1"), ExecutionMode::PerItem);
    // Reports nothing, so the files it was given go on to the next step.
    bash(
        &fixture,
        "look",
        "echo looked\n",
        ExecutionMode::WholeSelection,
    );
    bash(
        &fixture,
        "two",
        &copier(".2"),
        ExecutionMode::WholeSelection,
    );
    let inputs = files(&fixture);
    let action = chain(&fixture, &["one", "look", "two"]);
    let outcome = run(&fixture.runner, request(action, &inputs, fixture.path()));
    let (code, _, log) = outcome.ended();
    assert_eq!(code, Some(0), "{log}");
    assert!(log.contains("looked"), "{log}");
    let made = ["a.1.2", "b.1.2"].map(|name| fixture.path().join(name));
    assert_eq!(outcome.created(), made);
    assert_eq!(fs::read(&made[0]).expect("made"), b"a.1.2");
    assert_eq!(fs::read(&inputs[0]).expect("original"), b"a");
    assert!(
        fs::read_dir(fixture.path().join("runtime/actions"))
            .expect("scratch")
            .next()
            .is_none(),
        "every step's private folder is removed"
    );
}

#[test]
fn files_a_rename_leaves_as_they_are_reach_the_next_step_too() {
    let fixture = Fixture::new();
    let lowercase = ACTION_EXAMPLES
        .iter()
        .find(|example| example.name == "Lowercase file names")
        .expect("lowercase recipe")
        .script();
    fixture.action(
        "lowercase",
        &script(ActionRuntime::Python, "main.py", &lowercase),
        ExecutionMode::WholeSelection,
    );
    bash(&fixture, "copy", &copier(".1"), ExecutionMode::PerItem);
    let inputs = ["Photo.TXT", "already.txt"].map(|name| fixture.path().join(name));
    for input in &inputs {
        fs::write(input, "text").expect("input");
    }

    let action = chain(&fixture, &["lowercase", "copy"]);
    let outcome = run(&fixture.runner, request(action, &inputs, fixture.path()));

    let (code, _, log) = outcome.ended();
    assert_eq!(code, Some(0), "{log}");
    let made = ["photo.txt.1", "already.txt.1"].map(|name| fixture.path().join(name));
    assert_eq!(outcome.created(), made);

    // On its own the rename does not count them as made.
    let inputs = ["Song.OGG", "already.txt"].map(|name| fixture.path().join(name));
    fs::write(&inputs[0], "sound").expect("input");
    let action = load(&fixture, "lowercase");
    let outcome = run(&fixture.runner, request(action, &inputs, fixture.path()));
    assert_eq!(outcome.created(), [fixture.path().join("song.ogg")]);
}

#[test]
fn a_macro_stops_at_a_failed_step_or_files_the_next_step_refuses() {
    for (second, reason) in [
        ("echo broken; exit 3\n", "failed"),
        ("true\n", "does not work with the files"),
    ] {
        let fixture = Fixture::new();
        bash(&fixture, "one", &copier(".1"), ExecutionMode::PerItem);
        bash(&fixture, "two", second, ExecutionMode::WholeSelection);
        bash(&fixture, "three", &copier(".3"), ExecutionMode::PerItem);
        if second == "true\n" {
            let mut definition = load(&fixture, "two").definition.clone();
            definition.when.extensions = vec!["png".to_owned()];
            save(&fixture, definition);
        }
        let action = chain(&fixture, &["one", "two", "three"]);
        let service = JobService::new(fixture.runner.clone());
        let id = service
            .enqueue(JobRequest {
                action,
                inputs: files(&fixture).to_vec(),
                parent: fixture.path().to_owned(),
                source: InvocationSource::Selection,
            })
            .expect("queued");
        let deadline = Instant::now() + EVENT_TIMEOUT;
        while service.finished_count() < 1 && Instant::now() < deadline {
            service.pump();
            thread::sleep(Duration::from_millis(10));
        }
        let job = service.snapshot_of(id).expect("job");
        assert_eq!(job.status, JobStatus::Failed);
        let message = job.message.expect("reason");
        assert!(message.contains(reason), "{message}");
        assert!(job.log.contains("Step 1 of 3"), "{}", job.log);
        assert_eq!(
            job.log.contains("broken"),
            reason == "failed",
            "{}",
            job.log
        );
        assert_eq!(job.created.len(), 2, "what step one made is still reported");
        assert!(!fixture.path().join("a.1.3").exists());
    }
}

#[test]
fn a_cancelled_macro_does_not_start_its_next_step() {
    let fixture = Fixture::new();
    bash(
        &fixture,
        "slow",
        "echo started; sleep 30\n",
        ExecutionMode::WholeSelection,
    );
    bash(&fixture, "two", &copier(".2"), ExecutionMode::PerItem);
    let action = chain(&fixture, &["slow", "two"]);
    let (sink, receiver) = channel_sink();
    let cancel = fixture
        .runner
        .run(&request(action, &files(&fixture), fixture.path()), sink);
    let started = receiver.recv_timeout(EVENT_TIMEOUT).expect("first step");
    assert!(matches!(started, ActionRunEvent::Progress(_)));
    thread::sleep(Duration::from_millis(300));
    cancel();
    let (code, _, _) = collect_until_end(receiver).ended();
    assert_eq!(code, None);
    assert!(!fixture.path().join("a.2").exists());
}

#[test]
fn a_macro_is_unavailable_while_a_step_is_missing_off_or_a_macro() {
    let fixture = Fixture::new();
    for id in ["one", "two"] {
        bash(&fixture, id, "true\n", ExecutionMode::WholeSelection);
    }
    let action = chain(&fixture, &["one", "two"]);
    assert_eq!(action.steps().len(), 2);
    assert!(!action.asks_first());

    let mut asks = load(&fixture, "two").definition.clone();
    asks.run.confirm = true;
    save(&fixture, asks.clone());
    assert!(load(&fixture, "chain").asks_first());

    asks.enabled = false;
    save(&fixture, asks);
    let reason = |id: &str| load(&fixture, id).unavailable_reason().map(str::to_owned);
    assert!(reason("chain").is_some_and(|reason| reason.contains("turned off")));

    fixture.store.delete("two").expect("deleted");
    assert!(reason("chain").is_some_and(|reason| reason.contains("no longer exists")));

    let mut outer = action.definition.clone();
    outer.id = "outer".to_owned();
    outer.run.steps = vec!["one".to_owned(), "chain".to_owned()];
    fixture
        .store
        .create(&ActionWriteRequest {
            definition: outer,
            script: None,
        })
        .expect("outer writes");
    assert!(reason("outer").is_some_and(|reason| reason.contains("cannot run another")));
}
