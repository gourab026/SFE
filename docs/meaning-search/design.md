# Search by meaning

> **Status:** Implemented. On 2026-12-08 the owner chose: match file names everywhere search looks plus the text inside documents in folders the user picks, with a warning first; an English-only small model downloaded on request; results in the search window as a short "Related" section under the name matches.

## 1. Requirements: what and why

Search matches the characters of a name. A user who types "tax bill" does not find `invoice_2024.pdf`, and a document about a lease is not found by "rental contract" unless its name says so. Search by meaning finds files whose name or content is about what the user typed, even when no word matches.

It needs a language model (about 23 MB) and reads document contents, so it follows the rules SFE already has for heavy features: off by default, model downloaded only when the user asks and checked against a pinned fingerprint, a warning before it starts reading, and user control over what is read (folders, pause, off deletes everything stored).

Out of scope: languages other than English (other languages still match by name as before), office formats (docx, odt), text in pictures (already searchable by its own feature), and the folder filter.

## 2. User experience

**Turning it on.** Settings → General → Optional features gains one **Search by meaning** row, like **Text in pictures**. Under its description a model line shows what it needs ("23 MB. all-MiniLM-L6-v2 by sentence-transformers; Apache 2.0. Works best in English.") with Download, then Installed and a delete button. The switch is unavailable until the model is downloaded. Turning it on shows a confirmation under the row: SFE will read the names of files search can find and the documents in the chosen folders, and keep a description of what they are about in a file on this computer; anyone who can read the user's files could learn from it what the documents are about; turning the feature off deletes the file. **Cancel** leaves it off; **Turn on** starts reading.

**Folders.** While on, the row lists the document folders, starting with the user's Documents folder, with remove buttons and **Add folder…**. Removing a folder forgets its documents at once. Names are read wherever the search window looks (Home and mounted local drives), with the same hidden-file and exclusion rules.

**Progress.** A status line reads "Reading: 1,200 of 48,000", then "Items read: 48,000". **Pause** and **Resume** work as for text in pictures. The first reading of a large home folder can take a quarter of an hour at low priority.

**Searching.** In the search window, once a query has at least 3 characters, up to 10 files about the query appear under a **Related** heading, after the name matches and the text-in-pictures matches. They appear a moment after the name results, never delaying them. A file already shown above is not repeated. Weak matches are left out, so an unrelated query shows no Related section rather than noise. Excluded locations and files a chooser would not accept are left out, as for every result.

**Turning it off** stops reading and deletes the stored file at once. **Deleting the model** leaves the setting as it is: reading stops with "Download the meaning model first.", and no Related section appears until the model is back.

**Failures.** A document that cannot be read is recorded as empty and skipped until it changes. A missing or damaged index starts over. If the model is missing or fails to load, nothing is shown under Related and the status says the model is needed.

## 3. Technical design and choices

**Model and runtime.** `all-MiniLM-L6-v2` (sentence-transformers, Apache-2.0), the 8-bit ONNX export `onnx/model_qint8_arm64.onnx` (23,026,053 bytes, sha256 `4278337f…1902474`) and `tokenizer.json` (466,247 bytes, sha256 `be50c362…1572037`), both fetched from revision `1110a243fdf4706b3f48f1d95db1a4f5529b4d41`, never `main`, through `services::pinned_download` into `user_data_dir()/sfe/models/minilm/`. It runs on `rten` 0.28, already in the tree for text recognition, with `rten-text` 0.28 (MIT or Apache-2.0) for the WordPiece tokenizer. rten-text 0.28 panics mapping offsets through its own normalizer for any word split into pieces (found 2026-12-08), so SFE loads `tokenizer.json` with the normalizer removed and does the same work itself (lowercase, NFD, drop combining marks); any tokenizer panic left is caught and that one text is skipped. A spike on 2026-12-08 measured, in a release build on one thread: load 40 ms, a query 11 ms, a file name about 5 ms, a 256-token chunk about 120 ms; "tax bill" scored 0.61 against "invoice for 2024 taxes", 0.40 against `invoice_2024.pdf`, and below 0.09 against unrelated text. A vector is the attention-masked mean of the last hidden state, L2-normalized (384 numbers). Rejected: a multilingual model, several times larger (owner's choice); onnxruntime, a large C++ dependency.

**Trust split.** No document is parsed in SFE's process. PDFs go to the existing sandboxed preview helper (`--preview-helper pdf-text`, bubblewrap, no network, read-only input, the same `prlimit` caps as reading pictures, nice 19), which returns the text of the first 3 pages, at most 64 KiB. Plain text and code files (a fixed extension list) are read in process as bytes, at most 64 KiB, and skipped if they contain a NUL byte; this is no more parsing than the tokenizer does on a typed query. The model runs in process, on the reader thread at nice 19, with its own one-thread `rten::ThreadPool` passed through `RunOptions`, never the global pool. The model files are pinned, so they are trusted input.

**Cost and limits.** Names: at most 200,000 (the search window's own cap), about 17 minutes once on one core, then only new names. A name is embedded with `_`, `-` and `.` turned into spaces. Documents: at most 20,000 files of up to 50 MB, at most 3 chunks of 256 tokens each from the start. Vectors are stored as 8-bit integers with one scale each (388 bytes), so the worst case is about 110 MB on disk and in memory; a typical home folder is a fraction of that. At a cap, reading stops adding and the status says so.

**Index.** `services::meaning` in `strata-fs`, beside `picture_text` and built the same way: process-wide store, `glib::user_cache_dir()/sfe/meaning/index.bin` in a 0700 folder, written with `atomic_write` (0600), `reading.lock` for one reader at a time, deleted when turned off. The file is binary and versioned: a header with the format version and model revision, then per entry the path, kind (name or document), size, modification time and its vectors. A different version or revision reads as empty. Only vectors are stored, never document text.

**Worker.** Same control as text in pictures (`Starting`, `Reading`, `Done`, `Paused`, `NeedsModels`, `Unavailable`), started 5 s after the first window and every 30 minutes. A pass walks the search roots for names (no symlinks, hidden entries and generated folders skipped, exclusions applied) and the chosen folders for documents, embeds what is new or changed in batches of 64 names or one document, drops what is gone, and saves every 500 names or 10 documents. Embedding is injected from the main program, like the picture reader, so `strata-fs` gains no model dependency.

**Search.** The search worker publishes name and text matches first. Then, if the feature is on and the newest query has at least 3 characters, it embeds the query, scores every stored vector (dot product), keeps per path its best score, drops scores below 0.35 and paths already shown or outside the session's scope, and publishes again with the top 10 marked `SearchItem::related`. The scope check `admits_picture` becomes `admits_path`. The results list draws the Related heading with a list-box header before the first related row; related rows carry "Related" in their accessible description.

**Preferences.** `meaning_search: bool` (default false), `meaning_search_folders: Vec<String>` (default: the XDG Documents folder). Both features share one Settings reader row (`settings/background_reader.rs`) holding a model line (`settings/model_row.rs`), each driven by a spec; `ui/background_readers.rs` holds one reader slot per feature.

## 4. Acceptance and proof

| ID | Done when | How to check |
|---|---|---|
| AC-1 | Off by default; switch unavailable without the model; turning on asks first and Cancel leaves it off | Settings tests |
| AC-2 | Names come only from the search roots and documents only from the chosen folders; unchanged items are not embedded again; removed files and folders drop out | `meaning` unit tests with a fake embedder |
| AC-3 | The index is 0600 in a 0700 folder, survives a restart, holds no document text, and is deleted when turned off | `meaning` unit tests |
| AC-4 | Related shows at most 10 items above the cutoff, after name and text matches, without duplicates, inside the scope | Search session tests with a fake embedder |
| AC-5 | With the real model, "tax bill" ranks an invoice above unrelated files | Test gated on `SFE_MEANING_MODEL_DIR`; Xvfb run on :93 |
| AC-6 | PDFs are read only by the sandboxed helper; the model runs on one thread at nice 19 | Helper argument test; `ps -o ni,nlwp` during a pass |
| AC-7 | Strings exist in all 13 locales; new crates pass `deny.toml` licences | `i18n::` tests; licence check of `Cargo.lock` |

INV-1: Nothing is read or stored while the feature is off (AC-1, AC-3). INV-2: No document outside the chosen folders is read (AC-2). INV-3: No PDF is parsed in SFE's process (AC-6). INV-4: The only network use is the pinned model download the user starts (AC-1).

## 5. Open questions

None blocking. The 0.35 cutoff is set from the gated real-model test and may be tuned.
