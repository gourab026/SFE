# Connect to server

Click the **+** at the end of the **Network** row in the sidebar, or right-click **Network** and choose **Connect to server…**.

1. **Connect to**: pick what you are opening.

   | Choice | Use it for | Address SFE opens |
   |---|---|---|
   | Windows or NAS share (SMB) | A shared folder on a Windows PC, a NAS or a router | `smb://` |
   | SSH server (SFTP) | A Linux server, a Raspberry Pi, a VPS | `sftp://` |
   | FTP server | Older file servers and hosting | `ftps://`, or `ftp://` with encryption off |
   | WebDAV or Nextcloud | Nextcloud, ownCloud and other WebDAV services | `davs://`, or `dav://` with encryption off |
   | NFS share | A Unix network share | `nfs://` |

2. **Server**: a name such as `nas.local` or an address such as `192.168.1.20`.
3. **Folder or share**, **Port** and **User name** are optional (NFS needs the folder).
4. Press **Connect**. If the server asks, SFE asks for your password and can remember it in your
   keyring. Tick **Pin to sidebar** to keep the server one click away.

The line under the form shows the address SFE will open.

Shortcuts for people who already know the address:

- Paste a full address (`sftp://me@host:2222/srv`) or a folder path into **Server**; it is used as
  it is.
- A Windows path such as `\\nas\photos` becomes `smb://nas/photos`.
- `user@host:port` in **Server** fills in the user and port.
- For SSH, hosts from `~/.ssh/config` show as buttons. Patterns such as `*.internal` are left out.

FTP and WebDAV are encrypted unless you turn **Encrypted connection** off; without it, others on the
network can read your password, and the form says so.

SFE opens servers through GVfs (the `gvfs-backends` package), as GNOME Files does, so a server
connected in one shows in the other. Google Drive and OneDrive need GNOME Online Accounts and are
not offered here.

The address rules and their tests are in `src/ui/window/network_location/address.rs`.
