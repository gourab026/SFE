# Compressed TAR fixtures

The same TAR, made with GNU tar and compressed with `xz`, `bzip2` and `zstd`:

| Member | Kind |
| --- | --- |
| `docs/` | folder |
| `docs/readme.txt` | file, mode 640, 2024-03-05 06:07:08 UTC |
| `docs/latest` | symbolic link to `readme.txt` |
| `docs/same.txt` | hard link to `docs/readme.txt` |
