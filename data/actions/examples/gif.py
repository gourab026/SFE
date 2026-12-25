# SPDX-License-Identifier: MIT

from pathlib import Path
import subprocess
import tempfile

from strata_actions import context, require_tool

SECONDS = 15
WIDTH = 640
FRAMES_PER_SECOND = 12

ctx = context()
ffmpeg = require_tool("ffmpeg")
for index, path in enumerate(ctx.paths, start=1):
    source = Path(path)
    if not source.is_file():
        raise ValueError(f"Not a file: {source}")
    folder = Path(tempfile.mkdtemp(prefix="strata-gif-", dir=source.parent))
    output = folder / "animation.gif"
    # A palette made from the video itself keeps its colors.
    subprocess.run(
        [ffmpeg, "-nostdin", "-hide_banner", "-loglevel", "error", "-n",
         "-protocol_whitelist", "file,pipe", "-t", str(SECONDS), "-i", str(source),
         "-filter_complex",
         f"[0:v:0]fps={FRAMES_PER_SECOND},scale='min({WIDTH},iw)':-1:flags=lanczos,"
         "split[a][b];[a]palettegen[p];[b][p]paletteuse",
         "-loop", "0", str(output)],
        check=True,
    )
    ctx.output(str(output))
    ctx.log(f"Created {output}")
    ctx.progress(index, ctx.count, "Making GIFs")
