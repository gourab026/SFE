# Project home

Approved on 2026-12-26 from mockups. A project's page answers two questions first: where did
I stop, and does anything need me. It serves any kind of project, so nothing on it assumes
code.

## Decisions

- **Three tabs.** Home is for picking up work, Files for everything the project holds, and
  Automations for what runs. Later parts (terminal, AI, sandboxes) get a tab of their own
  instead of another section on Home.
- **Advice by fixed rules.** `services::projects::advice` turns known facts into at most three
  suggestions. No AI and no network. Dismissed advice returns only when its reason changes.
- **Daily counts are kept.** A file's date tells only its last change, so the number of files
  changed on each day is saved for 35 days: numbers, never names. A day keeps its highest
  count.
- **No comparison with last week** until there is a week of saved counts to compare with.
- **A number without data is hidden**, not shown as zero.
- **Projects** (`projects:///`) lists them all and is the parent of each project's page.

## Later

- Next: kinds of project with their own starting stages and panel, finished and paused
  projects, a board and parts panel for electronics.
- After that: Terminal, AI and OpenShell tabs.

## Where it is

| Part | Place |
|---|---|
| Counts by day, rules, stages | `crates/strata-fs/src/services/projects/` |
| Latest commits | `services::git::latest_commits` |
| A project's page | `src/ui/projects/page.rs` and `page/` |
| All projects | `src/ui/projects/list_page.rs` |
| Work of each day, bars | `src/ui/projects/chart.rs` |
| Activity calendar | `src/ui/projects/calendar.rs`, `page/changes.rs`, `page/day.rs` |
| Lists of at most eight rows | `src/ui/paged.rs` |
