# SPDX-License-Identifier: MIT

from pathlib import Path
import subprocess
import tempfile

from strata_actions import context, require_tool

# "screen" is smaller with blurry pictures, "printer" is larger and sharper.
QUALITY = "ebook"

ctx = context()
ghostscript = require_tool("gs")
for index, path in enumerate(ctx.paths, start=1):
    source = Path(path)
    if not source.is_file():
        raise ValueError(f"Not a file: {source}")
    folder = Path(tempfile.mkdtemp(prefix="strata-smaller-", dir=source.parent))
    output = folder / "smaller.pdf"
    # Ghostscript reads the PDF from standard input and gives "%" in names a meaning,
    # so it never sees the original name.
    with source.open("rb") as input_file, output.open("xb") as output_file:
        subprocess.run(
            [ghostscript, "-q", "-dSAFER", "-dBATCH", "-dNOPAUSE",
             "-sDEVICE=pdfwrite", f"-dPDFSETTINGS=/{QUALITY}",
             "-sstdout=%stderr", "-sOutputFile=-", "-"],
            stdin=input_file, stdout=output_file, check=True,
        )
    before, after = source.stat().st_size, output.stat().st_size
    if after >= before:
        output.unlink()
        folder.rmdir()
        ctx.log(f"{source.name} is already as small as this makes it")
    else:
        ctx.output(str(output))
        ctx.log(f"Created {output}, {100 - after * 100 // before}% smaller")
    ctx.progress(index, ctx.count, "Making PDF files smaller")
