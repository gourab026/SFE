# Share on Network

Share on Network lets other computers and phones on your network open a folder
of yours, with [Samba](https://www.samba.org/), which Windows, macOS, Linux and
most phone file managers understand.

## Turning it on

It is off by default. Turn it on under **Settings → Files → Sharing → Share on
network** and choose a password there. SFE asks for an administrator the first
time and whenever you change the password. If Samba is missing, Settings shows
the command that installs it; SFE installs nothing itself.

Then right-click a folder and choose **More → Share on Network…**. The row is
only there while the setting is on.

## Sharing a folder

- **Name on the network**: what others see. It starts as the folder's name.
- **Who can open it**: people with the password, or anyone on the network.
- **Can change files**: off unless you turn it on.

The window then shows the address for Windows (`\\192.168.1.7\Photos`) and for
everything else (`smb://192.168.1.7/Photos`). People sign in with your user name
on this computer and the password from Settings, which is separate from your
login password.

A shared folder stays shared after a restart. **Stop Sharing** in the same
window, or in the list in Settings, ends it. Turning the setting off ends every
share SFE made and leaves the shares of other programs alone.

## Limits, on purpose

- **Only folders you own**, never your whole home folder or a folder above it.
- **Anyone** works only for folders that every account on this computer can
  open. Home folders are often private; then the choice is off and says so.
- SFE never changes a folder's permissions and never opens a firewall. If one is
  on, the window shows the command that lets Samba through.
- On systems with SELinux, such as Fedora, sharing is allowed for folders in
  your home folder. Folders elsewhere may need a label of their own.

## What the administrator step does

It runs [one script](../crates/strata-desktop/src/services/network_share/set-up.sh) that:

1. lets your account add shares: up to 100 `usershare` entries, through the
   group that owns Samba's share folder (`sambashare`);
2. sets the share password of your account in Samba;
3. hides Samba's `[homes]` share, unless you were already using Samba, so the
   password does not open your whole home folder;
4. lets visitors in without a password for shares set to **Anyone**, unless
   Samba was already running, whose settings then stay;
5. starts Samba now and at every start.

The settings file as it was is kept as `/etc/samba/smb.conf.before-sfe`.
Turning the setting off does not undo these steps; `sudo systemctl disable
--now smbd` (`smb` on Fedora and Arch) stops Samba itself.
