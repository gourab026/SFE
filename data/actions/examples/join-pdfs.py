# SPDX-License-Identifier: MIT

from pathlib import Path
import subprocess
import tempfile

from strata_actions import context, require_tool

ctx = context()
pdfunite = require_tool("pdfunite")
sources = [Path(path) for path in ctx.paths]
if len(sources) < 2:
    raise ValueError("Select at least two PDF files")
for source in sources:
    if not source.is_file():
        raise ValueError(f"Not a file: {source}")
folder = Path(tempfile.mkdtemp(prefix="strata-joined-", dir=sources[0].parent))
output = folder / "joined.pdf"
ctx.log("Joining in this order:")
for source in sources:
    ctx.log(f"  {source.name}")
subprocess.run([pdfunite, *map(str, sources), str(output)], check=True)
ctx.output(str(output))
ctx.log(f"Created {output}")
ctx.progress(ctx.count, ctx.count, "Joining PDF files")
