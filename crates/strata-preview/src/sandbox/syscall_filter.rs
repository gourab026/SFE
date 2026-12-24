// SPDX-License-Identifier: MIT
//! System call filters that sandboxed helpers put on themselves and their decoders.

use std::collections::BTreeMap;

use seccompiler::{
    BackendError, BpfProgram, SeccompAction, SeccompCmpArgLen, SeccompCmpOp, SeccompCondition,
    SeccompFilter, SeccompRule, sock_filter,
};

/// System calls that fail; one with rules fails only when a rule matches its arguments.
pub(super) type Denied = BTreeMap<libc::c_long, Vec<SeccompRule>>;

const NAMESPACE_FLAGS: [libc::c_int; 7] = [
    libc::CLONE_NEWUSER,
    libc::CLONE_NEWNS,
    libc::CLONE_NEWPID,
    libc::CLONE_NEWNET,
    libc::CLONE_NEWIPC,
    libc::CLONE_NEWUTS,
    libc::CLONE_NEWCGROUP,
];

/// Blocks kernel interfaces that no media decoder needs, for this thread and everything
/// it starts from now on. Device controls stay available to hardware decoders.
pub(crate) fn restrict_media() -> Result<(), String> {
    let calls = [
        libc::SYS_ptrace,
        libc::SYS_process_vm_readv,
        libc::SYS_process_vm_writev,
        libc::SYS_pidfd_getfd,
        libc::SYS_unshare,
        libc::SYS_setns,
        // Its flags are behind a pointer; the C library falls back to `clone`.
        libc::SYS_clone3,
        libc::SYS_mount,
        libc::SYS_umount2,
        libc::SYS_pivot_root,
        libc::SYS_chroot,
        libc::SYS_open_tree,
        libc::SYS_move_mount,
        libc::SYS_fsopen,
        libc::SYS_fsconfig,
        libc::SYS_fsmount,
        libc::SYS_fspick,
        libc::SYS_mount_setattr,
        libc::SYS_open_by_handle_at,
        libc::SYS_bpf,
        libc::SYS_perf_event_open,
        libc::SYS_userfaultfd,
        libc::SYS_add_key,
        libc::SYS_request_key,
        libc::SYS_keyctl,
        libc::SYS_io_uring_setup,
        libc::SYS_io_uring_enter,
        libc::SYS_io_uring_register,
        libc::SYS_kexec_load,
        libc::SYS_init_module,
        libc::SYS_finit_module,
        libc::SYS_delete_module,
    ];
    let mut denied: Denied = calls.into_iter().map(|call| (call, Vec::new())).collect();
    let namespaces = NAMESPACE_FLAGS
        .into_iter()
        .map(|flag| {
            let flag = flag as u64;
            matching(0, SeccompCmpOp::MaskedEq(flag), flag)
        })
        .collect::<Result<_, _>>()?;
    denied.insert(libc::SYS_clone, namespaces);
    denied.insert(
        libc::SYS_ioctl,
        vec![matching(1, SeccompCmpOp::Eq, libc::TIOCSTI)?],
    );
    deny(denied)
}

fn matching(argument: u8, operator: SeccompCmpOp, value: u64) -> Result<SeccompRule, String> {
    SeccompCondition::new(argument, SeccompCmpArgLen::Dword, operator, value)
        .and_then(|condition| SeccompRule::new(vec![condition]))
        .map_err(|error| error.to_string())
}

pub(super) fn deny(denied: Denied) -> Result<(), String> {
    let filter: BpfProgram = SeccompFilter::new(
        denied,
        SeccompAction::Allow,
        SeccompAction::Errno(libc::ENOSYS as u32),
        std::env::consts::ARCH
            .try_into()
            .map_err(|e| format!("{e}"))?,
    )
    .map_err(|e| e.to_string())?
    .try_into()
    .map_err(|e: BackendError| e.to_string())?;
    // seccomp_data.nr is at byte zero. Reject numbers newer than Linux 6.6
    // (including x32) before the compiler's architecture/argument checks. This
    // avoids hundreds of redundant allow rules on every decoder syscall.
    let mut guarded = vec![
        sock_filter {
            code: (libc::BPF_LD | libc::BPF_W | libc::BPF_ABS) as u16,
            jt: 0,
            jf: 0,
            k: 0,
        },
        sock_filter {
            code: (libc::BPF_JMP | libc::BPF_JGE | libc::BPF_K) as u16,
            jt: 0,
            jf: 1,
            k: 453,
        },
        sock_filter {
            code: (libc::BPF_RET | libc::BPF_K) as u16,
            jt: 0,
            jf: 0,
            k: libc::SECCOMP_RET_ERRNO | libc::ENOSYS as u32,
        },
    ];
    guarded.extend(filter);
    seccompiler::apply_filter(&guarded).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests;
