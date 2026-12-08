// SPDX-License-Identifier: MIT

use super::*;

fn arguments(job: &TextJob<'_>) -> (Vec<String>, String) {
    let command = text_command(Path::new("/usr/bin/bwrap"), Path::new("/tmp/strata"), job);
    let arguments: Vec<_> = command
        .get_args()
        .map(|argument| argument.to_string_lossy().into_owned())
        .collect();
    let joined = arguments.join(" ");
    (arguments, joined)
}

#[test]
fn the_text_reader_sees_only_the_models_and_the_picture_read_only_on_one_thread() {
    let job = TextJob {
        operation: "read-text",
        models: Some(Path::new("/home/alice/.local/share/sfe/text-recognition")),
        input: Path::new("/home/alice/Pictures/card.png"),
        max_bytes: MAX_PICTURE_TEXT_BYTES,
    };
    let (arguments, joined) = arguments(&job);
    assert!(joined.contains("--unshare-all"));
    assert!(joined.contains("--ro-bind /tmp/strata /app/strata"));
    assert!(joined.contains("--ro-bind /home/alice/.local/share/sfe/text-recognition /models"));
    assert!(joined.contains("--ro-bind /home/alice/Pictures/card.png /input.png"));
    assert!(joined.contains("--setenv RTEN_NUM_THREADS 1"));
    assert!(!joined.contains("--bind "));
    let prlimit = super::runtime::current().prlimit.as_str();
    assert!(arguments.windows(2).any(|pair| pair == ["--", prlimit]));
    assert!(joined.contains("--fsize=0"));
    assert!(joined.contains(&format!("--cpu={CPU_TIME_LIMIT_SECS}")));
    assert!(joined.ends_with("/app/strata --preview-helper read-text /models /input.png"));
}

#[test]
fn the_pdf_reader_sees_only_the_document_and_no_models() {
    let job = TextJob {
        operation: "pdf-text",
        models: None,
        input: Path::new("/home/alice/Documents/lease.pdf"),
        max_bytes: MAX_DOCUMENT_TEXT_BYTES,
    };
    let (_, joined) = arguments(&job);
    assert!(joined.contains("--unshare-all"));
    assert!(joined.contains("--ro-bind /home/alice/Documents/lease.pdf /input.pdf"));
    assert!(!joined.contains(SANDBOX_MODELS));
    assert!(!joined.contains("--bind "));
    assert!(joined.contains("--fsize=0"));
    assert!(joined.ends_with("/app/strata --preview-helper pdf-text /input.pdf"));
}
