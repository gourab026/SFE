# Compare files

Select exactly two files, right-click either and choose **Compare Files**.

- Files with the same bytes are reported as identical, whatever their size or type.
- Two UTF-8 text files of up to 2 MB each are shown as a unified diff with three lines of context,
  coloured by the current theme, with a count of the lines added and removed. Long comparisons
  show their first 20,000 lines, and the diff gives up refining after two seconds rather than hang.
- Otherwise the dialog says the files differ, and why there are no lines to show: one is not text
  (binary, or not UTF-8), or one is larger than 2 MB.
- Only local files take part; folders and items reached through network addresses do not offer
  the row.

The comparison is `strata_fs::services::compare`, using the `similar` crate (Apache-2.0). Its tests
and `src/ui/browser/compare/view/tests.rs` cover each outcome.
