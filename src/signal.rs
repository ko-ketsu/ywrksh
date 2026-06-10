use std::sync::atomic::{AtomicBool, Ordering};

static INTERRUPTED: AtomicBool = AtomicBool::new(false);

extern "C" fn on_sigint(_sig: libc::c_int) {
    INTERRUPTED.store(true, Ordering::SeqCst);
}

// SIGINT はフラグを立てるだけ。SA_RESTART を付けないことで、
// ブロック中の read が EINTR で返り、プロンプトに戻れる(features/13)。
// 子プロセスは exec でハンドラが既定に戻るため、Ctrl-C で普通に止まる。
pub fn install() {
    unsafe {
        let mut sa: libc::sigaction = std::mem::zeroed();
        let handler = on_sigint as extern "C" fn(libc::c_int);
        sa.sa_sigaction = handler as libc::sighandler_t;
        libc::sigemptyset(&mut sa.sa_mask);
        sa.sa_flags = 0;
        libc::sigaction(libc::SIGINT, &sa, std::ptr::null_mut());
    }
}

pub fn take_interrupted() -> bool {
    INTERRUPTED.swap(false, Ordering::SeqCst)
}
