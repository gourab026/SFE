# Fixtures for the other archive types

Made for SFE; the disc images are gzipped, because most of an image is padding.

| File | Made with | Holds |
| --- | --- | --- |
| `joliet.iso.gz` | `genisoimage -no-pad -J` | `readme.txt` and `Sub/A long name with ünï.txt`, both read-only, named the way Windows discs name them |
| `bridge.iso.gz` | `genisoimage -no-pad -udf -J -R` | the same files, reachable through ISO 9660 and UDF |
| `note.iso.gz` | `genisoimage -no-pad -udf -J` | UDF, with one `README.TXT` like the one on Windows installation discs |
| `sample.cab` | a script, stored without compression | `hello.txt` and `sub\more.txt`, 2024-03-05 06:07:08 local time |
| `sample.deb` | `dpkg-deb -b` | a package with one file |
