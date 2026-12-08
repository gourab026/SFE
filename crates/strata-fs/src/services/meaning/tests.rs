// SPDX-License-Identifier: MIT

use std::{
    os::unix::fs::PermissionsExt,
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};

use super::{pass::MeaningPass, *};
use crate::services::background_index::IndexPass;

/// Vectors by topic: money, holidays, code, anything else.
struct TopicEmbedder {
    calls: AtomicUsize,
    texts: Mutex<Vec<String>>,
    model: &'static str,
}

impl TopicEmbedder {
    fn new() -> Arc<Self> {
        Self::for_model("topics-1")
    }

    fn for_model(model: &'static str) -> Arc<Self> {
        Arc::new(Self {
            calls: AtomicUsize::new(0),
            texts: Mutex::new(Vec::new()),
            model,
        })
    }

    fn vector(text: &str) -> Vec<f32> {
        let text = text.to_lowercase();
        let has =
            |words: &[&str]| f32::from(u8::from(words.iter().any(|word| text.contains(word))));
        let mut vector = [
            has(&["tax", "invoice", "bill"]),
            has(&["beach", "holiday"]),
            has(&["rust", "compiler"]),
            0.0,
        ];
        if vector.iter().all(|value| *value == 0.0) {
            vector[3] = 1.0;
        }
        let norm = vector.iter().map(|value| value * value).sum::<f32>().sqrt();
        vector.iter().map(|value| value / norm).collect()
    }
}

impl Embedder for TopicEmbedder {
    fn embed(&self, texts: &[&str]) -> Result<Vec<Vec<f32>>, String> {
        if texts.iter().any(|text| text.contains("unreadable")) {
            return Err("cannot read".to_owned());
        }
        self.calls.fetch_add(texts.len(), Ordering::Relaxed);
        let mut seen = self.texts.lock().expect("texts");
        seen.extend(texts.iter().map(|text| (*text).to_owned()));
        Ok(texts.iter().map(|text| Self::vector(text)).collect())
    }

    fn embed_chunks(&self, text: &str, max_chunks: usize) -> Result<Vec<Vec<f32>>, String> {
        assert!(max_chunks >= 1);
        self.embed(&[text])
    }

    fn model_id(&self) -> &str {
        self.model
    }
}

struct Fixture {
    _home: tempfile::TempDir,
    root: PathBuf,
    documents: PathBuf,
    store: &'static MeaningStore,
}

fn fixture() -> Fixture {
    let home = tempfile::tempdir().expect("home");
    let root = home.path().join("home");
    let documents = root.join("Documents");
    for folder in [
        "Documents/Taxes",
        "Photos",
        ".hidden",
        "code/node_modules/pkg",
    ] {
        fs::create_dir_all(root.join(folder)).expect("folder");
    }
    fs::write(
        documents.join("Taxes/letter.txt"),
        "Your invoice is attached",
    )
    .expect("letter");
    fs::write(documents.join("notes.md"), "Ideas for the beach holiday").expect("notes");
    fs::write(documents.join("blob.txt"), b"binary\0data").expect("blob");
    fs::write(documents.join("picture.png"), b"png").expect("not a document");
    fs::write(root.join("Photos/beach_day.jpg"), b"jpg").expect("photo");
    fs::write(root.join(".hidden/secret_invoice.txt"), "x").expect("hidden");
    fs::write(root.join("code/node_modules/pkg/index.js"), "x").expect("generated");
    let store = Box::leak(Box::new(MeaningStore::new(
        home.path().join("cache/meaning/index.bin"),
    )));
    store.set_name_scope(NameScope {
        roots: vec![root.clone()],
        exclusions: Vec::new(),
    });
    Fixture {
        _home: home,
        root,
        documents,
        store,
    }
}

fn pass(store: &'static MeaningStore, embedder: Arc<TopicEmbedder>) -> MeaningPass {
    MeaningPass {
        store,
        models: Models {
            directory: PathBuf::from("/models"),
            installed: |_| true,
        },
        embedder,
    }
}

fn run(pass: &MeaningPass, folders: &[PathBuf]) -> PassEnd {
    let stop = AtomicBool::new(false);
    pass.enable();
    pass.run(folders, &stop, &mut |_| {}, &mut None)
}

fn query(text: &str) -> Vec<f32> {
    TopicEmbedder::vector(text)
}

#[test]
fn file_names_become_words() {
    assert_eq!(
        name_text("Invoice_2024-final.pdf"),
        "invoice 2024 final pdf"
    );
    assert_eq!(name_text("TaxReturn2024.PDF"), "tax return2024 pdf");
    assert_eq!(name_text("  report (copy).txt"), "report copy txt");
    assert_eq!(name_text("..."), "");
}

#[test]
fn eight_bit_vectors_keep_the_similarity() {
    let left = TopicEmbedder::vector("tax invoice and beach");
    let vector = Vector::quantize(&left);
    let exact: f32 = left.iter().map(|value| value * value).sum();
    assert!((vector.similarity(&left) - exact).abs() < 0.02);
    assert_eq!(
        vector.similarity(&[1.0]),
        f32::MIN,
        "a different length never matches"
    );
}

#[test]
fn names_come_from_the_search_roots_and_documents_from_the_chosen_folders() {
    let fixture = fixture();
    let embedder = TopicEmbedder::new();
    let pass = pass(fixture.store, embedder.clone());

    assert_eq!(
        run(&pass, std::slice::from_ref(&fixture.documents)),
        PassEnd::Finished
    );

    let seen = embedder.texts.lock().expect("texts").clone();
    assert!(seen.contains(&"beach day jpg".to_owned()));
    assert!(seen.contains(&"Your invoice is attached".to_owned()));
    assert!(seen.iter().all(|text| !text.contains("secret")), "hidden");
    assert!(
        seen.iter().all(|text| text != "index js"),
        "generated folder"
    );
    assert!(seen.iter().all(|text| !text.contains("binary")), "not text");

    let scores = fixture.store.score(&query("tax bill"));
    let documents: Vec<_> = scores
        .documents
        .iter()
        .map(|(path, _)| path.clone())
        .collect();
    assert_eq!(documents, [fixture.documents.join("Taxes/letter.txt")]);
    assert_eq!(
        scores.names.keys().collect::<Vec<_>>(),
        ["taxes"],
        "the Taxes folder's name"
    );
    let holiday = fixture.store.score(&query("holiday"));
    assert!(holiday.names.contains_key("beach day jpg"));
    assert!(
        fixture.store.score(&query("rust compiler")).is_empty(),
        "unrelated queries find nothing"
    );
}

#[test]
fn a_name_or_document_the_model_cannot_read_is_skipped_not_fatal() {
    let fixture = fixture();
    fs::write(fixture.root.join("Photos/unreadable_scan.jpg"), b"jpg").expect("name");
    fs::write(fixture.documents.join("broken.txt"), "unreadable words").expect("document");
    let pass = pass(fixture.store, TopicEmbedder::new());

    assert_eq!(
        run(&pass, std::slice::from_ref(&fixture.documents)),
        PassEnd::Finished
    );
    let holiday = fixture.store.score(&query("holiday"));
    assert!(
        holiday.names.contains_key("beach day jpg"),
        "its batch was read"
    );
    assert!(!fixture.store.score(&query("tax")).documents.is_empty());
}

#[test]
fn unchanged_items_are_not_read_again_and_removed_ones_are_forgotten() {
    let fixture = fixture();
    let embedder = TopicEmbedder::new();
    let pass = pass(fixture.store, embedder.clone());
    run(&pass, std::slice::from_ref(&fixture.documents));
    let first = embedder.calls.load(Ordering::Relaxed);

    run(&pass, std::slice::from_ref(&fixture.documents));
    assert_eq!(embedder.calls.load(Ordering::Relaxed), first);

    fs::remove_file(fixture.documents.join("Taxes/letter.txt")).expect("remove");
    run(&pass, std::slice::from_ref(&fixture.documents));
    assert!(fixture.store.score(&query("invoice")).documents.is_empty());

    fixture
        .store
        .retain_folders(&[fixture.root.join("Elsewhere")])
        .expect("retain");
    assert!(fixture.store.score(&query("holiday")).documents.is_empty());
}

#[test]
fn the_index_is_private_holds_no_text_and_is_deleted_when_turned_off() {
    let fixture = fixture();
    let pass = pass(fixture.store, TopicEmbedder::new());
    run(&pass, std::slice::from_ref(&fixture.documents));
    let file = fixture.store.index.path().to_owned();
    let mode = |path: &Path| fs::metadata(path).expect("metadata").permissions().mode() & 0o777;
    assert_eq!(mode(&file), 0o600);
    assert_eq!(mode(file.parent().expect("folder")), 0o700);
    let bytes = fs::read(&file).expect("index");
    let needle = b"attached";
    assert!(!bytes.windows(needle.len()).any(|window| window == needle));

    let restarted = Box::leak(Box::new(MeaningStore::new(file.clone())));
    restarted.enable("topics-1");
    assert_eq!(restarted.count(), fixture.store.count());
    restarted.enable("topics-2");
    assert_eq!(restarted.count(), 0, "another model starts over");

    pass.disable_and_clear().expect("off");
    assert!(!file.exists());
    assert!(!file.parent().expect("folder").exists());
    assert!(fixture.store.score(&query("holiday")).is_empty());
}

#[test]
fn nothing_is_kept_when_turned_off_during_a_pass() {
    let fixture = fixture();
    let pass = pass(fixture.store, TopicEmbedder::new());
    pass.enable();
    let (names, documents) = fixture
        .store
        .plan(collect_names_for(&fixture), Vec::new())
        .expect("planned");
    assert!(documents.is_empty());
    pass.disable_and_clear().expect("off");
    assert!(!fixture.store.record_names(&names, &[vec![1.0]]));
    assert_eq!(fixture.store.count(), 0);
}

fn collect_names_for(fixture: &Fixture) -> HashSet<String> {
    pass::collect_names(&fixture.store.name_scope(), &AtomicBool::new(false))
}

#[test]
fn a_damaged_or_foreign_index_reads_as_empty() {
    let names = HashMap::from([("beach".to_owned(), Vector::quantize(&[0.0, 1.0]))]);
    let encoded = file::encode("m", &names, &HashMap::new());
    assert!(file::decode(&encoded, "m").is_some());
    assert!(file::decode(&encoded, "other").is_none());
    assert!(file::decode(&encoded[..encoded.len() - 1], "m").is_none());
    let mut longer = encoded.clone();
    longer.push(0);
    assert!(file::decode(&longer, "m").is_none());
    assert!(file::decode(b"not an index", "m").is_none());
}

#[test]
fn plain_text_is_read_only_from_regular_text_files() {
    let home = tempfile::tempdir().expect("home");
    let text = home.path().join("a.txt");
    fs::write(&text, "hello").expect("text");
    assert_eq!(pass::read_plain_text(&text).expect("read"), "hello");
    let link = home.path().join("link.txt");
    std::os::unix::fs::symlink(&text, &link).expect("link");
    assert!(
        pass::read_plain_text(&link).is_err(),
        "links are not followed"
    );
}
