// SPDX-License-Identifier: MIT

use super::*;
use crate::services::git::Refusal;

fn refused(message: &str, output: &str) -> Denied {
    Denied::Failed(Failure::Refused(Refusal {
        code: Some(128),
        message: message.to_owned(),
        output: output.as_bytes().to_vec(),
    }))
}

#[test]
fn what_git_said_is_kept_and_an_empty_answer_leads_to_a_terminal() {
    let (message, remedy) = explain(&refused("fatal: bad object\nmore\n", ""));
    assert_eq!(message.text, "fatal: bad object");
    let words = "fatal: bad object\nmore".to_owned();
    assert_eq!(remedy, Some(Remedy::Details(words)));

    let (message, remedy) = explain(&refused("", "hook says no\n"));
    assert_eq!(message.text, "hook says no");
    assert_eq!(remedy, Some(Remedy::Details("hook says no".to_owned())));

    assert_eq!(explain(&refused("", "")).1, Some(Remedy::Terminal));
}

#[test]
fn files_in_the_way_are_named_and_the_rest_is_counted() {
    let files = |count: usize| (1..=count).map(|n| PathBuf::from(format!("{n}.txt")));
    let text = |count| {
        explain(&Denied::WouldOverwrite(files(count).collect()))
            .0
            .text
    };
    assert_eq!(text(2), "1.txt, 2.txt");
    assert_eq!(text(5), "1.txt, 2.txt, 3.txt, … and 2 more items");
}

#[test]
fn only_an_unreachable_server_is_worth_the_same_try_again() {
    let remedy = |trouble| explain(&Denied::Server(trouble)).1;
    assert_eq!(remedy(Trouble::Offline), Some(Remedy::Retry));
    assert_eq!(remedy(Trouble::SignIn), Some(Remedy::Terminal));
    assert_eq!(remedy(Trouble::UnknownServer), Some(Remedy::Terminal));
    assert_eq!(remedy(Trouble::NoSuchRepository), None);
    assert_eq!(explain(&Denied::ServerAhead).1, Some(Remedy::Merge));
}
