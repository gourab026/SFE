// SPDX-License-Identifier: MIT

use super::*;
use crate::services::git::graph as git_graph;

fn rows(commits: &[(&str, &[&str])]) -> Vec<GraphRow> {
    let commits: Vec<(&str, Vec<String>)> = commits
        .iter()
        .map(|(id, parents)| (*id, parents.iter().map(|id| (*id).to_owned()).collect()))
        .collect();
    let commits = commits.iter();
    git_graph(commits.map(|(id, parents)| (*id, parents.as_slice())))
}

#[test]
fn a_side_branch_leaves_and_joins_the_first_lane() {
    let rows = rows(&[
        ("merge", &["main", "side"]),
        ("side", &["start"]),
        ("main", &["start"]),
        ("start", &[]),
    ]);
    let lanes: Vec<usize> = rows.iter().map(|row| row.lane).collect();
    assert_eq!(lanes, [0, 1, 0, 0]);
    assert!(rows[0].above.is_empty());
    assert_eq!(rows[0].below, [(0, 0), (0, 1)]);
    assert_eq!(rows[1].above, [(0, 0), (1, 1)]);
    assert_eq!(rows[2].below, [(1, 1), (0, 0)]);
    assert_eq!(rows[3].above, [(0, 0), (1, 0)]);
    assert!(rows[3].below.is_empty());
}

#[test]
fn a_lane_is_used_again_once_its_branch_ended() {
    let rows = rows(&[
        ("m2", &["a", "x"]),
        ("x", &["a"]),
        ("a", &["m1"]),
        ("m1", &["b", "y"]),
        ("y", &["b"]),
        ("b", &[]),
    ]);
    assert!(rows.iter().all(|row| row.lane < 2), "{rows:?}");
}
