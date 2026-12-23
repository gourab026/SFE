// SPDX-License-Identifier: MIT

use rustix::{io::Errno, thread::UnshareFlags};

#[test]
fn media_filter_blocks_namespaces_but_still_starts_decoders() {
    // The filter covers the thread that asks for it, so the other tests are unaffected.
    std::thread::spawn(|| {
        super::restrict_media().expect("media filter");
        #[expect(unsafe_code, reason = "rustix marks every unshare call unsafe")]
        // SAFETY: the filter refuses the call, so no shared state is separated.
        let unshared = unsafe { rustix::thread::unshare_unsafe(UnshareFlags::NEWUSER) };
        assert_eq!(unshared, Err(Errno::NOSYS));
        for flag in super::NAMESPACE_FLAGS {
            #[expect(unsafe_code, reason = "No safe wrapper exposes clone directly")]
            // SAFETY: the filter refuses the call before a child exists.
            let child = unsafe { libc::syscall(libc::SYS_clone, flag | libc::SIGCHLD, 0, 0, 0, 0) };
            if child == 0 {
                std::process::abort();
            }
            assert_eq!(child, -1);
            assert_eq!(
                std::io::Error::last_os_error().raw_os_error(),
                Some(libc::ENOSYS)
            );
        }
        let output = std::process::Command::new("sh")
            .args(["-c", "printf decoded"])
            .output()
            .expect("a decoder starts under the filter");
        assert_eq!(output.stdout, b"decoded");
    })
    .join()
    .expect("filtered thread");
}
