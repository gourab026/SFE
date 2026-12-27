#!/bin/sh
# Lets the account that asked share folders with Samba. pkexec runs this as root and sets
# PKEXEC_UID; the share password is the first line of the input.
# Prints `homes` when Samba was in use already and also shares whole home folders.
set -eu
PATH=/usr/sbin:/usr/bin:/sbin:/bin
export PATH
umask 022

NO_SAMBA=10 WRONG_ACCOUNT=11 SETTINGS=12 PASSWORD=13 SERVICE=14
CONFIG=/etc/samba/smb.conf

setting() {
    testparm -s --parameter-name="$1" 2>/dev/null
}

for tool in smbd net smbpasswd pdbedit testparm; do
    command -v "$tool" >/dev/null || exit $NO_SAMBA
done

user=$(id -nu -- "${PKEXEC_UID:-0}") || exit $WRONG_ACCOUNT
[ "$(id -u -- "$user")" -ge 1000 ] || exit $WRONG_ACCOUNT
IFS= read -r password || exit $PASSWORD
[ -n "$password" ] || exit $PASSWORD

service=
for unit in smbd smb; do
    if systemctl cat "$unit.service" >/dev/null 2>&1; then
        service=$unit.service
        break
    fi
done
[ -n "$service" ] || exit $SERVICE

# Samba counts as in use only when people could already sign in with this account.
used_before=no
in_use=no
if systemctl is-active --quiet "$service"; then
    in_use=yes
    if pdbedit -L -u "$user" >/dev/null 2>&1; then
        used_before=yes
    fi
fi

# Arch has no settings file until someone writes one.
if [ ! -e "$CONFIG" ]; then
    mkdir -p /etc/samba
    printf '[global]\n' >"$CONFIG"
fi

shares_homes() {
    testparm -s --section-name=homes 2>/dev/null | grep -q '^\[homes\]' &&
        [ "$(testparm -s --section-name=homes --parameter-name=available 2>/dev/null)" != No ]
}

max_shares=
case $(setting 'usershare max shares') in
'' | 0) max_shares=100 ;;
esac
# Who may connect without a password stays as it is where Samba is in use.
guests=no
if [ "$in_use" = no ] &&
    { [ "$(setting 'usershare allow guests')" != Yes ] || [ "$(setting 'map to guest')" != 'Bad User' ]; }; then
    guests=yes
fi
hide_homes=no
if [ "$used_before" = no ] && shares_homes; then
    hide_homes=yes
fi

if [ -n "$max_shares" ] || [ "$guests" = yes ] || [ "$hide_homes" = yes ]; then
    # A link stays a link, and its file keeps its owner and permissions.
    config=$(readlink -f "$CONFIG")
    changed=$(mktemp "$config.XXXXXX") || exit $SETTINGS
    trap 'rm -f "$changed"' EXIT
    cp -p "$config" "$changed"
    awk -v max_shares="$max_shares" -v guests="$guests" -v hide_homes="$hide_homes" '
        BEGIN {
            if (max_shares != "") {
                ours["usersharemaxshares"] = "usershare max shares = " max_shares
            }
            if (guests == "yes") {
                ours["usershareallowguests"] = "usershare allow guests = yes"
                ours["maptoguest"] = "map to guest = Bad User"
            }
        }
        /^[ \t]*\[/ {
            section = tolower($0)
            gsub(/[ \t]/, "", section)
            sub(/\].*/, "]", section)
            print
            if (section == "[global]" && !global) {
                global = 1
                for (name in ours) {
                    if (!said) {
                        print "   # Added by SFE, to share folders without an administrator."
                        said = 1
                    }
                    print "   " ours[name]
                }
            }
            if (section == "[homes]" && !homes && hide_homes == "yes") {
                homes = 1
                print "   # Added by SFE: the share password must not open the whole home folder."
                print "   available = no"
            }
            next
        }
        {
            name = tolower($0)
            sub(/=.*/, "", name)
            gsub(/[ \t]/, "", name)
            # The last of two equal settings wins, so the earlier value steps aside.
            if ((section == "[global]" && name in ours) ||
                (section == "[homes]" && hide_homes == "yes" && name == "available")) {
                print "   # Before SFE: " $0
                next
            }
            print
        }
    ' "$config" >"$changed"
    testparm -s "$changed" >/dev/null 2>&1 || exit $SETTINGS
    [ -e "$config.before-sfe" ] || cp -p "$config" "$config.before-sfe"
    mv "$changed" "$config"
    trap - EXIT
    [ "$(setting 'usershare max shares')" != 0 ] || exit $SETTINGS
    if [ "$hide_homes" = yes ] && shares_homes; then
        exit $SETTINGS
    fi
fi

folder=$(setting 'usershare path')
[ -n "$folder" ] || exit $SETTINGS
if [ ! -d "$folder" ]; then
    mkdir -p "$folder"
    chown root:root "$folder"
fi
group=$(stat -c %G "$folder")
if [ "$group" = root ] || [ "$group" = UNKNOWN ]; then
    group=sambashare
    getent group "$group" >/dev/null || groupadd --system "$group"
    chgrp "$group" "$folder"
fi
chmod 1770 "$folder"
usermod -a -G "$group" "$user" || exit $SETTINGS

printf '%s\n%s\n' "$password" "$password" | smbpasswd -s -a "$user" >/dev/null 2>&1 ||
    exit $PASSWORD
smbpasswd -e "$user" >/dev/null 2>&1 || exit $PASSWORD

# SELinux keeps Samba out of home folders until this is on.
if command -v getenforce >/dev/null && [ "$(getenforce)" = Enforcing ]; then
    restorecon -R "$folder" >/dev/null 2>&1 || true
    setsebool -P samba_enable_home_dirs on >/dev/null 2>&1 || exit $SETTINGS
fi

systemctl enable --now "$service" >/dev/null 2>&1 || exit $SERVICE
smbcontrol smbd reload-config >/dev/null 2>&1 || true

if shares_homes; then
    echo homes
fi
