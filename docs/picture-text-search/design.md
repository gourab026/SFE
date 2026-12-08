# Search text in pictures

> **Status:** Implemented. On 2026-12-08 the owner chose two things: read only folders the user chooses, and read in the background at low priority. The owner also chose to build on SFE's own text recognition rather than adopt an outside search tool.

## 1. Requirements: what and why

Search matches file names only. A user who searched for a name printed on a scanned card found nothing, because the name is inside the picture. SFE can already read text in one picture on request (Recognize Text, with models downloaded from Settings → General → Optional features). This feature reads the pictures in chosen folders ahead of time and lets search match their text.

The stored text can include personal documents such as ID cards, so the feature is off by default, warns before it turns on, and stays under the user's control: they choose the folders, can pause reading, and turning it off deletes the stored text.

Out of scope: text in PDFs and documents, the folder filter (type-to-search in a listing), meaning search.

## 2. User experience

**Turning it on.** Settings → General → Optional features gains **Search text in pictures**, below Recognize text in pictures. Its switch is unavailable until the text recognition models are downloaded, and its description says so. Turning it on shows a confirmation under the row, as Settings does for integrations: SFE will read text in pictures in the chosen folders and keep it in a file on this computer; pictures of ID cards, bank cards or other personal documents can end up in that file, and anyone who can read the user's files can read it; turning the feature off deletes the file. **Cancel** leaves it off; **Turn on** starts reading.

**Folders.** While on, the row lists the folders to read, starting with the user's Pictures folder. Each folder has a remove button, and **Add folder…** opens a folder chooser. Removing a folder deletes its stored text at once. Nothing outside the listed folders is read.

**Progress.** A status line reads "Reading pictures: 120 of 340", then "340 pictures read". **Pause** stops reading until **Resume** or the next start of SFE.

**Searching.** In the search window, once a query has at least 3 characters, pictures whose text contains it appear after the name matches, at most 20, each with the matching line ("Text: …SHRIKANAN…") under its path. Matches ignore case, like name search. A picture that also matches by name appears once. Pictures in excluded locations, and pictures a file chooser would not accept, are left out as they are for name results.

**Turning it off** stops reading and deletes the stored text at once.

**Failures.** A picture that cannot be decoded or read is recorded with no text and skipped until it changes. If the stored file is missing or unreadable, reading starts over. If the models are removed, reading stops and the status says the models are needed.

## 3. Technical design and choices

**Reading happens in a sandboxed helper.** Pictures come from anywhere and image decoders have had memory bugs, and text recognition is heavy. So SFE does not read pictures in its own process. For each picture it starts the existing preview helper, `strata --preview-helper read-text /models /input`, under bubblewrap, as the RAR extraction helper already runs: no network, the picture and the models directory bound read-only, nothing else of the home folder visible, and `prlimit` caps of 2 GiB address space, 60 s of CPU time and no file writes. The helper sets its own nice value to 19, and `RTEN_NUM_THREADS=1` keeps recognition on one core. It writes the text to standard output; SFE reads at most 256 KiB and stops the helper when the reading is cancelled or stalls for 30 s. Starting a process per picture costs tens of milliseconds next to seconds of recognition, and a crash or runaway decode ends with that picture alone. Recognize Text keeps running in process for now; moving it into the helper is a follow-up. Cost: bubblewrap is required, as it already is for previews; without it, reading stops and the status says why.

The recognizer itself stays where it is (`strata_desktop::services::text_recognition::recognize`), and the main program installs it into the helper with `sandbox_helper::install_text_reader`, as it does for the archive lister. `strata_preview::sandbox::picture_text::read_text` starts the helper for one picture.

**Index.** `services::picture_text` in `strata-fs`, beside search so text matches get the same scope and exclusions, keeps entries `{path, size, modified, text, folded}` in memory behind a process-wide `RwLock`, where `folded` is the text folded with `fold_for_search` once, when the picture is read. On disk it lives at `glib::user_cache_dir()/sfe/picture-text/index.json`, in a folder of its own kept at 0700, written with `strata_core::storage::atomic_write`, which creates the file owner-only (0600). The cache directory fits: the text can be rebuilt, and system cleaners may delete it. JSON with `serde_json` adds no dependency, and a few thousand pictures stay within a few megabytes; only `text` is stored, `folded` is rebuilt on load. Rejected: SQLite, a new dependency for a file this small.

**Worker.** One background thread per pass, started when the feature is on: at SFE start, when the folder list changes, on Resume, and every 30 minutes while SFE runs. It walks the chosen folders (no symlinks, depth at most 16, hidden folders skipped), keeps files with extensions png, jpg, jpeg, webp, bmp or gif up to 20 MB, and reads each one whose size or modification time changed. It drops entries for missing files, saves after every 10 pictures and at the end, and waits 200 ms between pictures. A stop flag, checked between pictures and passed to the helper's reader, serves Pause and turning off. A pass holds `reading.lock` in the index folder, so a second SFE process skips reading while the first one reads. The reader starts 5 seconds after the first window opens; with the feature off it only makes sure no stored text is left. Removing a folder drops its entries and saves at once, from the settings change, not from the worker.

**Search.** The search window's worker thread asks `picture_text::search(query, roots)` for matches under its search roots when the feature is on and the query has at least 3 characters, and appends them to the name results in `SearchEvent::Results` as `SearchItem`s that carry the matching line (`SearchItem::text_match`). Only a tree search, the kind the search window runs, gets them: a match must lie under one of its roots (directly under one for a single-folder search), outside its exclusions, and outside hidden folders unless hidden files are shown. The query is folded the same way as the stored text; a match yields the first matching line, cut to 80 characters around the match. The file chooser passes them through `eligible_results` like the name results. Rows show the snippet as a third line; a row is rebuilt when its snippet changes.

**Preferences.** `picture_text_search: bool` (default false) and `picture_text_folders: Vec<PathBuf>` (default: the XDG Pictures folder, or none if it is not set).

**Strings.** New strings are added to all 13 locales.

## 4. Acceptance and proof

| ID | Done when | How to check |
|---|---|---|
| AC-1 | Off by default; the switch is unavailable without models; turning on asks first and Cancel leaves it off | Settings tests in `src/ui/settings/tests` |
| AC-2 | Only pictures under the chosen folders are read; unchanged pictures are not read again; removed files and folders drop out | `picture_text` unit tests with a fake reader |
| AC-3 | The index file is 0600 in a 0700 directory and survives a restart; turning off deletes it | `picture_text` unit tests |
| AC-4 | Search finds a picture by its text, ignoring case, with the matching line, at most 20, no duplicates of name matches | `picture_text::search` unit tests, the new-index scope test, and a manual check in a private X display with the real models |
| AC-5 | Reading runs in the sandboxed helper at nice 19 on one thread, and stops between pictures on Pause | Unit test of the stop flag and of the helper command's arguments; manual check with `ps -o ni,nlwp` |
| AC-7 | Excluded locations and pictures a chooser would not accept never appear as text matches | Search service scope test with an exclusion; chooser results pass through the existing `eligible_results` filter |
| AC-6 | Strings exist in all 13 locales | `./scripts/test-headless.py i18n::` |

INV-1: Nothing is read or stored while the feature is off. INV-2: No picture outside the chosen folders is read. INV-3: No picture is decoded or read in SFE's own process for this feature. INV-1 and INV-2 map to AC-1 and AC-2, INV-3 to AC-5.

## 5. Open questions

None blocking.
