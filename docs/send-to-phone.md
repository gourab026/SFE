# Send to phone

Send to phone moves files from this computer to a phone on the same Wi-Fi or
wired network, without a cable, an account or an app on the phone.

## Turning it on

It is off by default. Turn it on under **Settings → Files → Sharing → Send to
phone**. Then select files, right-click, and choose **Send to → Phone (Wi-Fi)…**.

## What happens

1. SFE opens a small web page on this computer's private network address, at a
   link that contains a new random secret (128 bits) for each share.
2. The dialog shows the link as a QR code and as text you can copy.
3. The phone's camera opens the link; the page lists the files with a download
   link for each. Nothing has to be installed on the phone.
4. The dialog shows when a file has been downloaded and how long the link has left.

The link stops working when you press **Stop sharing**, close the dialog or the
window, quit SFE, or after 10 minutes, whichever comes first.

## Limits, on purpose

- **Same network only.** SFE answers only on a private address (10.x, 172.16–31.x,
  192.168.x or 169.254.x) of a Wi-Fi or wired connection, and only to devices
  with a private address. VPN, container and virtual machine interfaces are
  never used. It does not reach the internet.
- **Send only.** The phone can download the chosen files. It cannot upload,
  browse folders, or ask for any other file.
- **Folders arrive as one zip.** A chosen folder is packed, subfolders and
  all, into `<folder name>.zip` before the code appears. Open it in the
  phone's Files app. Links, pipes and devices inside the folder are left out,
  and so are files SFE cannot read. A folder over 3 GB or 10,000 items is
  refused: send a smaller one, or some of its files. The zip is an unnamed
  file in `~/.cache/sfe/phone-share`; nothing else can open it, and it is gone
  when sharing ends. Packing needs that much free space plus 256 MB.
- **What you chose, as it was.** Each file is opened, and each folder packed,
  when the share starts. Renaming or replacing things afterwards does not
  change what the phone receives.
- **Room for other devices.** One device can hold 4 connections at a time and
  all devices together 16, and a request must arrive within 10 seconds, so a
  slow or hostile device cannot keep your phone out by itself.
- **Not encrypted.** The transfer uses plain HTTP. Anyone on the same network
  who learns the link can download the files until the share ends. The dialog
  says this every time.

## If the phone cannot open the link

- Check that the phone is on the same Wi-Fi, not mobile data or a guest network.
  Guest networks often keep devices apart.
- A firewall on this computer (for example `ufw`) may block incoming
  connections. Allow the port shown in the link, or turn the firewall's LAN
  rules on, for the length of the share.
