# SPDX-License-Identifier: MIT

from pathlib import Path
import subprocess
import tempfile

from strata_actions import context, require_tool

ctx = context()
pdftotext = require_tool("pdftotext")
for index, path in enumerate(ctx.paths, start=1):
    source = Path(path)
    if not source.is_file():
        raise ValueError(f"Not a file: {source}")
    folder = Path(tempfile.mkdtemp(prefix="strata-text-", dir=source.parent))
    output = folder / "text.txt"
    subprocess.run([pdftotext, "-layout", str(source), str(output)], check=True)
    ctx.output(str(output))
    ctx.log(f"Created {output}")
    if not output.read_bytes().strip():
        ctx.log("No text was found. The pages may be scanned pictures.")
    ctx.progress(index, ctx.count, "Saving the text of PDF files")
