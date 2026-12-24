// SPDX-License-Identifier: MIT

use std::{path::Path, process::Command, time::Instant};

use gtk::prelude::*;

use super::*;
use crate::{
    model::Location,
    services::{
        git::GitHubRepository,
        projects::{Item, Project},
        sentrint::{Code, Id, Problems, Refusal, SavedAccount},
    },
    test_support::{
        capture_logs, gtk_test,
        scan_server::{self as fake, Reply, ScanServer},
        secret_service::{Answer, SecretService, Vault},
    },
    ui::browser::PeekBehavior,
};

const PROJECT: &str = "shop";

/// The parts repeat one letter each, so that any piece of the key is easy to find.
fn key() -> String {
    format!("snt_{}_{}", "P".repeat(16), "K".repeat(43))
}

fn shows_key(text: &str) -> bool {
    text.contains("PPPPPPPP") || text.contains("KKKKKKKK")
}

/// The keyring and the service that a test runs against.
pub(super) struct Desk {
    pub(super) keyring: SecretService,
    pub(super) server: ScanServer,
}

impl Desk {
    /// With scans turned on and an account that has 12 left.
    pub(super) fn connected() -> Self {
        let desk = Self::new();
        desk.keep_key(false);
        turn_on(account());
        desk
    }

    pub(super) fn new() -> Self {
        let vault = Vault {
            has_default_collection: true,
            ..Vault::default()
        };
        let desk = Self {
            keyring: SecretService::start(vault),
            server: ScanServer::start(12),
        };
        account::use_fakes(desk.keyring.address(), desk.server.address());
        hub(|hub| hub.first_pause.set(Duration::from_millis(20)));
        desk
    }

    fn keep_key(&self, locked: bool) {
        let attributes = [
            ("application", strata_core::product::APPLICATION_ID),
            ("service", "sentrint"),
        ];
        self.keyring.vault().add(&attributes, &key(), locked);
    }
}

pub(super) fn account() -> Saved {
    let mut saved = Saved::default();
    saved.account = Some(SavedAccount { scans_left: 12 });
    saved
}

/// Turns scans on as a start of SFE with this state on disk would.
pub(super) fn turn_on(saved: Saved) {
    service::save(&saved);
    setting_changed(true);
    wait_until("the saved state", || era().is_some());
}

pub(super) fn wait_until(what: &str, condition: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(15);
    while !condition() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        glib::MainContext::default().iteration(false);
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// Long enough for several rounds of questions, had there been any.
fn let_time_pass() {
    let end = Instant::now() + Duration::from_millis(300);
    while Instant::now() < end {
        glib::MainContext::default().iteration(false);
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn wait_for<T>(answer: impl Future<Output = T>) -> T {
    glib::MainContext::default().block_on(answer)
}

pub(super) fn repository() -> GitHubRepository {
    GitHubRepository::from_remote(fake::REPOSITORY).expect("on GitHub")
}

pub(super) fn pushed(number: u32) -> Pushed {
    Pushed {
        top: "/srv/shop-api".into(),
        repository: repository(),
        remote: "origin".to_owned(),
        branch: "main".to_owned(),
        commit: fake::commit(number),
    }
}

pub(super) fn id(number: u32) -> Id {
    Id::parse(&fake::id(number)).expect("identifier")
}

pub(super) fn scanned(number: u32) -> ScannedCommit {
    let workspace = Id::parse(fake::WORKSPACE).expect("identifier");
    ScannedCommit::new(pushed(number), workspace, id(number)).expect("local folder")
}

pub(super) fn finished(number: u32, problems: Problems) -> FinishedScan {
    FinishedScan {
        of: scanned(number),
        finished: 1_798_110_000,
        problems,
    }
}

pub(super) fn problems(critical: u32, low: u32) -> Problems {
    Problems {
        critical,
        low,
        ..Problems::default()
    }
}

pub(super) fn with_scans(project: &str, change: impl FnOnce(&mut service::ProjectScans)) -> Saved {
    let mut saved = account();
    change(saved.projects.entry(project.to_owned()).or_default());
    saved
}

fn running(number: u32) -> Saved {
    with_scans(PROJECT, |scans| scans.running = Some(scanned(number)))
}

pub(super) fn refused(code: Code, status: u16) -> Trouble {
    Trouble::Refused(Refusal {
        code,
        status,
        retry_after: None,
    })
}

pub(super) fn view() -> BrowserView {
    BrowserView::new(
        Rc::new(crate::adapters::LocalFileSource),
        PeekBehavior::default(),
    )
}

/// Saves a project named "Shop" that holds `folder`.
pub(super) fn add_project(id: &str, folder: &Path) {
    let mut project = Project {
        id: id.to_owned(),
        name: "Shop".to_owned(),
        ..Project::default()
    };
    project.add(Item::for_location(&Location::local(folder), true).expect("folder"));
    projects::load();
    let saving = projects::change(move |projects| projects.push(project));
    wait_for(saving).expect("saved project");
}

/// A repository whose only commit is on GitHub's branch `main`, as far as Git knows.
pub(super) fn published_repository(top: &Path) -> String {
    let git = |arguments: &[&str]| {
        let output = Command::new("git")
            .args([
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.invalid",
            ])
            .args(["-c", "commit.gpgsign=false", "-C"])
            .arg(top)
            .args(arguments)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .output()
            .expect("git");
        assert!(output.status.success(), "git {arguments:?}: {output:?}");
        String::from_utf8(output.stdout).expect("text")
    };
    git(&["init", "-q", "-b", "main"]);
    std::fs::write(top.join("settings.py"), "KEY = 1\n").expect("file");
    git(&["add", "-A"]);
    git(&["commit", "-q", "-m", "First version"]);
    git(&["remote", "add", "origin", fake::REPOSITORY]);
    git(&["update-ref", "refs/remotes/origin/main", "HEAD"]);
    git(&["branch", "-q", "--set-upstream-to", "origin/main"]);
    git(&["rev-parse", "HEAD"]).trim().to_owned()
}

pub(super) fn descendants(widget: &gtk::Widget) -> Vec<gtk::Widget> {
    let mut widgets = vec![widget.clone()];
    let children = std::iter::successors(widget.first_child(), WidgetExt::next_sibling);
    widgets.extend(children.flat_map(|child| descendants(&child)));
    widgets
}

/// The texts that are set to show.
pub(super) fn texts(widget: &gtk::Widget) -> Vec<String> {
    if !widget.get_visible() {
        return Vec::new();
    }
    if let Some(label) = widget.downcast_ref::<gtk::Label>() {
        return vec![label.text().into()];
    }
    std::iter::successors(widget.first_child(), WidgetExt::next_sibling)
        .flat_map(|child| texts(&child))
        .collect()
}

pub(super) fn shows(widget: &gtk::Widget, text: &str) -> bool {
    texts(widget).iter().any(|shown| shown == text)
}

pub(super) fn button(widget: &gtk::Widget, label: &str) -> gtk::Button {
    descendants(widget)
        .into_iter()
        .filter(|widget| widget.get_visible())
        .filter_map(|widget| widget.downcast::<gtk::Button>().ok())
        .find(|button| shows(button.upcast_ref(), label))
        .unwrap_or_else(|| panic!("button {label}: {:?}", texts(widget)))
}

fn last(project: &str) -> Option<FinishedScan> {
    standing(project)?.last
}

fn trouble() -> Option<Trouble> {
    standing(PROJECT)?.trouble
}

fn step() -> Option<Step> {
    standing(PROJECT)?.step
}

#[test]
fn nothing_is_read_or_asked_while_scans_are_off() {
    gtk_test(
        "ui::security_scan::tests::nothing_is_read_or_asked_while_scans_are_off",
        || {
            // Without fakes any contact with a keyring or the service panics.
            service::save(&running(1));
            let _watch = connect_changed(|| {});
            setting_changed(false);
            let _row = account_row(None);
            let _chip = Chip::new(
                &view(),
                &crate::ui::preferences::PreferenceManager::shared(),
            );
            watch::start(PROJECT, pushed(1), false);
            watch::try_again(PROJECT);
            watch::resume();
            let_time_pass();
            assert_eq!(standing(PROJECT), None);
            assert!(hub(|hub| hub.timer.borrow().is_none()));
            assert_eq!(hub(|hub| hub.saved.borrow().clone()), Saved::default());
        },
    );
}

#[test]
fn the_account_in_settings_is_shown_without_asking_anyone() {
    gtk_test(
        "ui::security_scan::tests::the_account_in_settings_is_shown_without_asking_anyone",
        || {
            let desk = Desk::connected();
            let row = account_row(None);
            assert!(shows(row.upcast_ref(), "Connected, 12 scans left"));
            let_time_pass();
            assert_eq!(desk.server.requests().len(), 0);
            assert!(desk.keyring.vault().sessions.is_empty());
        },
    );
}

#[test]
fn a_key_is_kept_in_the_keyring_and_nowhere_else() {
    gtk_test(
        "ui::security_scan::tests::a_key_is_kept_in_the_keyring_and_nowhere_else",
        || {
            let desk = Desk::new();
            turn_on(Saved::default());
            let logs = capture_logs(|| {
                wait_for(async { account::connect(&format!(" {}\n", key())).await })
                    .expect("connected");
            });
            assert!(!shows_key(&logs), "{logs}");
            assert!(is_connected());
            assert_eq!(scans_left(), Some(12));
            {
                let vault = desk.keyring.vault();
                let secrets: Vec<_> = vault.items.values().map(|item| &item.secret).collect();
                assert_eq!(secrets, [&key()]);
                assert!(vault.items.values().all(|item| !shows_key(&item.label)));
            }
            for request in desk.server.requests() {
                assert_eq!(request.authorization, format!("Bearer {}", key()));
                assert!(!shows_key(
                    &(request.route + &request.query + &request.body)
                ));
            }
            let saved = wait_for(service::load()).expect("saved state");
            assert!(saved.account.is_some());
            assert!(!shows_key(&serde_json::to_string(&saved).expect("text")));

            change_saved(|saved| {
                saved.projects = running(1).projects;
            });
            wait_for(account::disconnect()).expect("disconnected");
            assert!(desk.keyring.vault().items.is_empty());
            assert!(!is_connected());
            let saved = wait_for(service::load()).expect("saved state");
            assert!(saved.account.is_none() && saved.projects.is_empty());
        },
    );
}

#[test]
fn a_key_the_service_refuses_is_not_kept() {
    gtk_test(
        "ui::security_scan::tests::a_key_the_service_refuses_is_not_kept",
        || {
            let desk = Desk::new();
            turn_on(Saved::default());
            let connect = |text: String| wait_for(async move { account::connect(&text).await });
            assert_eq!(connect("my key".to_owned()), Err(Trouble::NotAKey));
            assert_eq!(desk.server.requests().len(), 0);

            let refuse = vec![Reply::Refuse(401, "invalid_api_key")];
            desk.server.replies("GET /account", refuse);
            assert_eq!(connect(key()), Err(Trouble::KeyStopped));
            assert!(desk.keyring.vault().items.is_empty());
            assert!(!is_connected());
        },
    );
}

#[test]
fn a_scan_is_sent_once_and_followed_to_its_result() {
    gtk_test(
        "ui::security_scan::tests::a_scan_is_sent_once_and_followed_to_its_result",
        || {
            let desk = Desk::connected();
            let _watch = connect_changed(|| {});
            let post = fake::scans_route("POST");
            desk.server.reply(&post, fake::submitted(1));
            desk.server.reply("GET /account", fake::account(11));
            let route = format!("GET /scans/{}", fake::id(1));
            let states = ["pending", "running", "a new word", "completed"];
            let states = states.map(|status| Reply::Body(fake::scan(1, status)));
            desk.server.replies(&route, states.into());
            desk.server
                .reply(&format!("{route}/report"), fake::report(1, 3));

            watch::start(PROJECT, pushed(1), false);
            watch::start(PROJECT, pushed(1), false);
            assert_eq!(step(), Some(Step::Sending));
            wait_until("the result", || last(PROJECT).is_some());

            let last = last(PROJECT).expect("result");
            assert_eq!((last.of, last.problems), (scanned(1), problems(1, 3)));
            assert_eq!(step(), None);
            assert_eq!(scans_left(), Some(11));
            assert_eq!(desk.server.count(&post), 1);
            let requests = desk.server.requests();
            let sent = requests.iter().find(|request| request.route == post);
            let body = &sent.expect("request").body;
            let body: serde_json::Value = serde_json::from_str(body).expect("JSON");
            assert_eq!(body["repo_url"], fake::REPOSITORY);
            assert_eq!(body["commit_sha"], fake::commit(1));
            assert_eq!(body["force"], false);
        },
    );
}

#[test]
fn a_scan_goes_on_after_a_restart_once_a_window_is_open() {
    gtk_test(
        "ui::security_scan::tests::a_scan_goes_on_after_a_restart_once_a_window_is_open",
        || {
            let desk = Desk::new();
            desk.keep_key(false);
            let route = format!("GET /scans/{}", fake::id(1));
            desk.server.reply(&route, fake::scan(1, "done"));
            desk.server
                .reply(&format!("{route}/report"), fake::report(0, 0));
            turn_on(running(1));
            assert_eq!(step(), Some(Step::Checking));
            let_time_pass();
            assert_eq!(desk.server.requests().len(), 0, "nobody is watching");

            let _watch = connect_changed(|| {});
            setting_changed(true);
            wait_until("the result", || last(PROJECT).is_some());
            assert_eq!(desk.keyring.vault().prompts_shown, 0);
        },
    );
}

#[test]
fn nobody_waits_for_a_scan_after_stop_waiting() {
    gtk_test(
        "ui::security_scan::tests::nobody_waits_for_a_scan_after_stop_waiting",
        || {
            let desk = Desk::connected();
            let _watch = connect_changed(|| {});
            let post = fake::scans_route("POST");
            desk.server.reply(&post, fake::submitted(1));
            let route = format!("GET /scans/{}", fake::id(1));
            desk.server.reply(&route, fake::scan(1, "running"));
            watch::start(PROJECT, pushed(1), false);
            wait_until("the first question", || desk.server.count(&route) > 0);
            watch::stop(PROJECT);
            let_time_pass();
            let asked = desk.server.count(&route);
            let_time_pass();
            assert_eq!(desk.server.count(&route), asked);
            assert_eq!((step(), last(PROJECT)), (None, None));

            // Stopped before the service answered, the scan is not taken up either.
            watch::start(PROJECT, pushed(1), false);
            watch::stop(PROJECT);
            wait_until("the second request", || desk.server.count(&post) == 2);
            let_time_pass();
            assert_eq!(step(), None);
        },
    );
}

#[test]
fn trying_again_never_uses_up_a_second_scan() {
    gtk_test(
        "ui::security_scan::tests::trying_again_never_uses_up_a_second_scan",
        || {
            let desk = Desk::connected();
            let _watch = connect_changed(|| {});
            let post = fake::scans_route("POST");
            desk.server.replies(&post, vec![Reply::HangUp]);
            for (force, requests) in [(false, 2), (true, 1)] {
                let before = desk.server.count(&post);
                watch::start(PROJECT, pushed(1), force);
                wait_until("the trouble", || trouble() == Some(Trouble::Unreachable));
                watch::try_again(PROJECT);
                let_time_pass();
                wait_until("the answer", || step().is_none());
                assert_eq!(desk.server.count(&post) - before, requests, "{force}");
            }
        },
    );
}

#[test]
fn a_scan_the_service_cannot_finish_ends_and_a_missing_answer_does_not_end_it() {
    gtk_test(
        "ui::security_scan::tests::a_scan_the_service_cannot_finish_ends_and_a_missing_answer_does_not_end_it",
        || {
            let desk = Desk::connected();
            let _watch = connect_changed(|| {});
            let route = format!("GET /scans/{}", fake::id(1));
            for (reply, trouble, is_over) in [
                (Reply::HangUp, Trouble::Unreachable, false),
                (
                    Reply::Refuse(500, "internal_error"),
                    refused(Code::Other, 500),
                    false,
                ),
                (
                    Reply::Body(fake::scan(1, "failed")),
                    Trouble::DidNotFinish,
                    true,
                ),
                (
                    Reply::Refuse(404, "scan_not_found"),
                    Trouble::DidNotFinish,
                    true,
                ),
            ] {
                desk.server.replies(&route, vec![reply.clone()]);
                watch::stop(PROJECT);
                let workspace = Id::parse(fake::WORKSPACE).expect("identifier");
                watch::adopt(PROJECT, pushed(1), workspace, id(1));
                wait_until("the trouble", || self::trouble() == Some(trouble));
                assert_eq!(step().is_none(), is_over, "{reply:?}");
            }
        },
    );
}

#[test]
fn a_key_that_stopped_working_waits_for_the_user() {
    gtk_test(
        "ui::security_scan::tests::a_key_that_stopped_working_waits_for_the_user",
        || {
            let desk = Desk::new();
            desk.keep_key(false);
            let _watch = connect_changed(|| {});
            let route = format!("GET /scans/{}", fake::id(1));
            let refuse = vec![Reply::Refuse(401, "invalid_api_key")];
            desk.server.replies(&route, refuse);
            turn_on(running(1));
            wait_until("the trouble", || trouble() == Some(Trouble::KeyStopped));
            let_time_pass();
            assert_eq!(desk.server.count(&route), 1);
            assert_eq!(step(), Some(Step::Checking), "the scan is not lost");

            desk.server.reply(&route, fake::scan(1, "running"));
            wait_for(async { account::connect(&key()).await }).expect("connected");
            wait_until("the next question", || desk.server.count(&route) > 1);
            assert_eq!(trouble(), None);
        },
    );
}

#[test]
fn only_a_click_lets_the_keyring_ask() {
    gtk_test(
        "ui::security_scan::tests::only_a_click_lets_the_keyring_ask",
        || {
            let desk = Desk::new();
            desk.keep_key(true);
            desk.keyring.vault().prompts = Some(Answer::Agree);
            let _watch = connect_changed(|| {});
            let route = format!("GET /scans/{}", fake::id(1));
            desk.server.reply(&route, fake::scan(1, "running"));
            turn_on(running(1));
            wait_until("the trouble", || trouble() == Some(Trouble::KeyringLocked));
            assert_eq!(desk.keyring.vault().prompts_shown, 0);
            assert_eq!(desk.server.requests().len(), 0);

            watch::try_again(PROJECT);
            wait_until("the question", || desk.server.count(&route) > 0);
            assert_eq!(desk.keyring.vault().prompts_shown, 1);
            assert_eq!(trouble(), None);
        },
    );
}

#[test]
fn turning_scans_off_drops_an_answer_and_keeps_what_was_known() {
    gtk_test(
        "ui::security_scan::tests::turning_scans_off_drops_an_answer_and_keeps_what_was_known",
        || {
            let desk = Desk::new();
            desk.keep_key(false);
            let kept = with_scans(PROJECT, |scans| {
                scans.last = Some(finished(1, problems(2, 0)));
            });
            turn_on(kept.clone());
            let _watch = connect_changed(|| {});
            let post = fake::scans_route("POST");
            desk.server.reply(&post, fake::submitted(2));
            watch::start(PROJECT, pushed(2), false);
            wait_until("the request", || desk.server.count(&post) == 1);
            setting_changed(false);
            let_time_pass();
            assert_eq!(standing(PROJECT), None);
            assert_eq!(worst_problems(PROJECT), None);

            setting_changed(true);
            wait_until("the saved state", || era().is_some());
            assert_eq!(
                worst_problems(PROJECT).as_deref(),
                Some("2 critical problems")
            );
            let standing = standing(PROJECT).expect("scans are on");
            assert_eq!(
                (standing.step, standing.last),
                (None, kept.projects[PROJECT].last.clone())
            );
        },
    );
}

#[test]
fn a_deleted_project_takes_its_scans_along() {
    gtk_test(
        "ui::security_scan::tests::a_deleted_project_takes_its_scans_along",
        || {
            let _desk = Desk::new();
            add_project("a1", Path::new("/srv/shop-api"));
            add_project("b2", Path::new("/srv/other"));
            let mut saved = with_scans("a1", |scans| {
                scans.last = Some(finished(1, problems(1, 0)));
            });
            let scans = saved.projects["a1"].clone();
            saved.projects.insert("b2".to_owned(), scans);
            turn_on(saved);
            let delete = projects::change(|projects| projects.retain(|project| project.id == "b2"));
            wait_for(delete).expect("deleted");
            assert_eq!(last("a1"), None);
            assert!(last("b2").is_some());
        },
    );
}

#[test]
fn every_refusal_is_explained_in_sfes_own_words() {
    let title = |code, status| refused(code, status).explanation().title;
    for (code, status, expected) in [
        (Code::InvalidApiKey, 401, "Your key has stopped working"),
        (
            Code::InsufficientScope,
            403,
            "This key is not allowed to do that",
        ),
        (Code::TermsRequired, 403, "Sentrint has new terms"),
        (
            Code::WorkspaceReadOnly,
            402,
            "Your Sentrint workspace can’t start scans",
        ),
        (
            Code::WorkspaceNotFound,
            404,
            "Your Sentrint workspace can’t start scans",
        ),
        (
            Code::WorkspaceConflict,
            409,
            "Another scan is still running",
        ),
        (
            Code::RepositoryTooLarge,
            413,
            "This repository is too large to scan",
        ),
        (
            Code::RepositoryUnavailable,
            404,
            "Sentrint can’t open this repository",
        ),
        (
            Code::RepositoryUnavailable,
            400,
            "Sentrint can’t use this branch name",
        ),
        (
            Code::RepositoryUnavailable,
            422,
            "This branch is not on GitHub yet",
        ),
        (Code::RepositoryUnavailable, 503, "Sentrint is busy"),
        (
            Code::CommitNotOnBranch,
            422,
            "This commit is no longer on the branch",
        ),
        (
            Code::ScanRequiresForce,
            409,
            "This commit was already scanned",
        ),
        (
            Code::RulesVersionChanged,
            409,
            "This commit was already scanned",
        ),
        (Code::QuotaExhausted, 429, "No scans left"),
        (Code::ScanSetupBusy, 503, "Sentrint is busy"),
        (Code::RateLimitExceeded, 429, "Sentrint is busy"),
        (Code::RateLimitUnavailable, 503, "Sentrint is busy"),
        (Code::ScanNotFound, 404, "The scan did not finish"),
        (Code::ReportNotReady, 409, "The scan did not finish"),
        (
            Code::FindingNotFound,
            404,
            "SFE does not understand Sentrint’s answer",
        ),
        (
            Code::Other,
            418,
            "SFE does not understand Sentrint’s answer",
        ),
    ] {
        assert_eq!(title(code, status), expected, "{code:?} {status}");
    }
}
