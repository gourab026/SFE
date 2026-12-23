# Shelf

The shelf collects files and folders from different places so you can copy or move them together.

- Add items with **Ctrl+Alt+B**, with right-click → More → **Add to Shelf**, or by dragging them
  onto the shelf bar once it shows. The bar appears at the bottom of every SFE window while the
  shelf holds something.
- Open the folder the items should go to and choose **Copy Here** or **Move Here**. Copied items
  stay on the shelf; moved ones leave it when their move is done.
- Click the count to see the items and take single ones off. Drag the count to drop everything
  somewhere else, also into another application. The X clears the shelf.

The shelf only remembers where items are. It never changes them, it is not saved, and it is empty
again when SFE closes. Items in the Trash cannot go on it; restore them instead. The code is
`src/ui/shelf.rs`.
