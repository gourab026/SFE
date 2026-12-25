# SPDX-License-Identifier: MIT

from pathlib import Path
import subprocess
import tempfile

from strata_actions import context, find_tool, require_tool

ctx = context()
office = find_tool("soffice") or require_tool("libreoffice")
# A profile of its own, so an open LibreOffice window does not take the job over.
profile = (Path(ctx.run_directory) / "office").as_uri()
for index, path in enumerate(ctx.paths, start=1):
    source = Path(path)
    if not source.is_file():
        raise ValueError(f"Not a file: {source}")
    folder = Path(tempfile.mkdtemp(prefix="strata-pdf-", dir=source.parent))
    subprocess.run(
        [office, f"-env:UserInstallation={profile}", "--headless",
         "--convert-to", "pdf", "--outdir", str(folder), str(source)],
        check=True,
    )
    # LibreOffice reports success even when it could not read the document.
    outputs = list(folder.iterdir())
    if not outputs:
        folder.rmdir()
        raise RuntimeError(f"LibreOffice could not convert {source}")
    ctx.output(str(outputs[0]))
    ctx.log(f"Created {outputs[0]}")
    ctx.progress(index, ctx.count, "Converting documents to PDF")
