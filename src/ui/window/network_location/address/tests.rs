// SPDX-License-Identifier: MIT

use super::*;

fn form<'a>(kind: ServerKind, server: &'a str) -> ServerForm<'a> {
    ServerForm {
        kind,
        encrypted: true,
        server,
        port: "",
        folder: "",
        user: "",
    }
}

#[test]
fn each_kind_builds_its_address() {
    let cases = [
        (ServerKind::Windows, "smb://nas/"),
        (ServerKind::Ssh, "sftp://nas/"),
        (ServerKind::Ftp, "ftps://nas/"),
        (ServerKind::WebDav, "davs://nas/"),
    ];
    for (kind, expected) in cases {
        assert_eq!(build(&form(kind, " nas ")).as_deref(), Ok(expected));
    }
    let plain = ServerForm {
        encrypted: false,
        ..form(ServerKind::WebDav, "cloud.example.org")
    };
    assert_eq!(build(&plain).as_deref(), Ok("dav://cloud.example.org/"));
}

#[test]
fn folder_user_and_port_are_added_and_escaped() {
    let ssh = ServerForm {
        port: "2222",
        folder: "/home/me/My Files/",
        user: "me@work",
        ..form(ServerKind::Ssh, "box.lan")
    };
    assert_eq!(
        build(&ssh).as_deref(),
        Ok("sftp://me%40work@box.lan:2222/home/me/My%20Files")
    );
    let default_port = ServerForm {
        port: "22",
        ..form(ServerKind::Ssh, "box.lan")
    };
    assert_eq!(build(&default_port).as_deref(), Ok("sftp://box.lan/"));
    let office = ServerForm {
        user: "OFFICE\\anna",
        folder: "Shared",
        ..form(ServerKind::Windows, "fileserver")
    };
    assert_eq!(
        build(&office).as_deref(),
        Ok("smb://OFFICE;anna@fileserver/Shared")
    );
}

#[test]
fn what_people_paste_into_the_server_field_still_works() {
    for full in ["smb://nas/share", "/home/me", "~/Documents"] {
        assert_eq!(build(&form(ServerKind::Ssh, full)).as_deref(), Ok(full));
    }
    assert_eq!(
        build(&form(ServerKind::Ssh, "\\\\nas\\photos\\2024")).as_deref(),
        Ok("smb://nas/photos/2024")
    );
    assert_eq!(
        build(&form(ServerKind::Ssh, "pi@raspberrypi.local:2200")).as_deref(),
        Ok("sftp://pi@raspberrypi.local:2200/")
    );
    assert_eq!(
        build(&form(ServerKind::Ssh, "fe80::1")).as_deref(),
        Ok("sftp://[fe80::1]/")
    );
    assert_eq!(
        build(&form(ServerKind::Ssh, "[fe80::1]:2222")).as_deref(),
        Ok("sftp://[fe80::1]:2222/")
    );
}

#[test]
fn mistakes_get_a_plain_reason() {
    let cases = [
        (form(ServerKind::Ssh, "  "), AddressError::NoServer),
        (form(ServerKind::Ssh, "my server"), AddressError::BadServer),
        (
            form(ServerKind::Ssh, "-oProxyCommand=x"),
            AddressError::BadServer,
        ),
        (form(ServerKind::Ssh, "host/path"), AddressError::BadServer),
        (form(ServerKind::Nfs, "nas"), AddressError::NoFolder),
        (
            ServerForm {
                port: "99999",
                ..form(ServerKind::Ftp, "nas")
            },
            AddressError::BadPort,
        ),
        (
            ServerForm {
                port: "0",
                ..form(ServerKind::Ftp, "nas")
            },
            AddressError::BadPort,
        ),
    ];
    for (form, error) in cases {
        assert_eq!(build(&form), Err(error), "{}", form.server);
    }
    let nfs = ServerForm {
        folder: "/srv/share",
        ..form(ServerKind::Nfs, "nas")
    };
    assert_eq!(build(&nfs).as_deref(), Ok("nfs://nas/srv/share"));
}

#[test]
fn ssh_config_offers_plain_host_names_only() {
    let config = "\
# work
Host work-box gitlab
  HostName 10.0.0.4
host=pi
Host *.internal !bastion web?
Host -oProxyCommand=evil
Match host foo
Host work-box
";
    assert_eq!(ssh_hosts(config), ["work-box", "gitlab", "pi"]);
    let many: String = (0..20).map(|n| format!("Host h{n}\n")).collect();
    assert_eq!(ssh_hosts(&many).len(), MAX_SSH_HOSTS);
}
