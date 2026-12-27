# RAR fixtures

These files are byte-identical to `data/` in the `unrar` 0.5.8 crate
(<https://crates.io/crates/unrar/0.5.8>), redistributed under its MIT option;
see [LICENSE-MIT](LICENSE-MIT).

| Local file | Upstream file | Password |
| --- | --- | --- |
| `version.rar` | `version.rar` | none |
| `unicode.rar` | `unicode.rar` | none |
| `encrypted.rar` | `crypted.rar` | `unrar` |
| `comment-hpw-password.rar` | `comment-hpw-password.rar` | `password` |

SFE refuses the two with a password; they check that it says why.
