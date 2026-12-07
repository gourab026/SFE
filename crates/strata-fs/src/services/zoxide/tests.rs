// SPDX-License-Identifier: MIT

use super::*;

#[test]
fn parses_scores_and_paths_and_skips_anything_else() {
    let listed = parse(
        "  48.0 /home/user/projects/sfe\n\
         \x20  2.5 /srv/my files/notes\n\
         not a line\n\
         12 relative/path\n\
         \x20 -1.0 /negative\n\
         \x20  NaN /nan\n",
    );
    assert_eq!(
        listed,
        vec![
            (PathBuf::from("/home/user/projects/sfe"), 48.0),
            (PathBuf::from("/srv/my files/notes"), 2.5),
        ]
    );
}
