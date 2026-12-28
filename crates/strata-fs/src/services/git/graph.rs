// SPDX-License-Identifier: MIT

//! Lays out the lines that join commits in a history, newest first.

/// One commit's row. Lanes are counted from the left.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct GraphRow {
    pub lane: usize,
    /// Lines from the row's upper edge to its middle, as lanes there and here.
    pub above: Vec<(usize, usize)>,
    /// Lines from its middle to the lower edge.
    pub below: Vec<(usize, usize)>,
}

/// `commits` are the id and the parents of each commit, children before parents.
pub fn graph<'a>(commits: impl IntoIterator<Item = (&'a str, &'a [String])>) -> Vec<GraphRow> {
    // Which commit each lane leads to next. Several can lead to the same one.
    let mut lanes: Vec<Option<&str>> = Vec::new();
    let mut rows = Vec::new();
    for (id, parents) in commits {
        let waiting = lanes.iter().position(|next| *next == Some(id));
        let lane = waiting.unwrap_or_else(|| free_lane(&mut lanes, None));
        let mut row = GraphRow {
            lane,
            ..GraphRow::default()
        };
        for (number, next) in lanes.iter_mut().enumerate() {
            if *next == Some(id) {
                row.above.push((number, lane));
                *next = None;
            } else if next.is_some() {
                row.above.push((number, number));
                row.below.push((number, number));
            }
        }
        for (index, parent) in parents.iter().enumerate() {
            let parent = parent.as_str();
            let to = if index == 0 {
                lane
            } else {
                let known = lanes.iter().position(|next| *next == Some(parent));
                known.unwrap_or_else(|| free_lane(&mut lanes, Some(lane)))
            };
            lanes[to] = Some(parent);
            row.below.push((lane, to));
        }
        rows.push(row);
    }
    rows
}

fn free_lane(lanes: &mut Vec<Option<&str>>, except: Option<usize>) -> usize {
    let is_free = |lane: &usize| lanes[*lane].is_none() && Some(*lane) != except;
    (0..lanes.len()).find(is_free).unwrap_or_else(|| {
        lanes.push(None);
        lanes.len() - 1
    })
}
