# Text recognition

SFE can read the text in a picture and let you correct and copy it. It is off until you
download its models.

## Turning it on and off

**Settings → Search → Optional features → Recognize text in pictures** has a
**Download** button. It fetches the two [Ocrs](https://github.com/robertknight/ocrs)
models (about 12 MB in all) over HTTPS from the Ocrs project's model storage, and keeps
them only if each file matches its pinned size and SHA-256, the way downloaded fonts are
checked. They are saved in `~/.local/share/sfe/models/ocrs/`. The trash button deletes
them again, which also takes Recognize Text out of the menu. Nothing is downloaded at
install time, and the package never asks.

The models are not part of SFE. They are the Ocrs models
(<https://github.com/robertknight/ocrs-models>), trained on the HierText dataset by
Google Research, and licensed under CC BY-SA 4.0. The download row shows this
attribution. The pinned files are at the top of
`crates/strata-desktop/src/services/text_recognition.rs`; Ocrs does not promise that
their URLs stay stable, so a release may need new pins.

## Using it

Right-click a local PNG, JPEG, WebP, BMP or GIF picture and choose **More → Recognize Text…**.
Recognition runs on this computer, off the interface thread, and nothing leaves it.
Pictures larger than 4096 pixels on their longest side are scaled down first, and
decoding is limited to 512 MB, so a crafted picture cannot exhaust memory. The text
appears in an editable box: check it, because recognition can misread characters, then
choose **Copy Text**.

The models read Latin-script text. Other scripts come out as nonsense or not at all.

## Names from the text in pictures

Select pictures, press F2 and tick **Name pictures by the text in them**. It needs the
models. Check the names in the preview, because recognition can misread characters. Nothing
is renamed before you press Rename, and Undo takes it back. Pictures without readable text
keep their name.

## Tests

`./scripts/test-headless.py text_recognition` covers the pins, the installed check,
removal, the Settings row and the dialog's failure messages. Recognition with the real
models is an ignored test:

```bash
STRATA_OCR_MODELS=~/.local/share/sfe/models/ocrs STRATA_OCR_PICTURE=<picture showing "Strata"> \
  ./scripts/test-headless.py text_recognition -- --ignored
```
