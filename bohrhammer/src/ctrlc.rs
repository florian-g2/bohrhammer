use std::sync::{Arc, LazyLock};
use tokio_util::sync::CancellationToken;

pub static CANCELLATION_TOKEN: LazyLock<Arc<CancellationToken>> = LazyLock::new(|| {
    Arc::new(CancellationToken::new())
});
//
// static KILL_NEXT: AtomicBool = AtomicBool::new(false);
//
// pub fn setup_ctrlc_handler() -> Result<(), ctrlc::Error> {
//     ctrlc::set_handler(move || {
//         if KILL_NEXT.load(Ordering::Relaxed) {
//             println!("Received Ctrl-C again, killing the process...");
//             std::process::exit(1);
//         }
//
//         if CANCELLATION_TOKEN.is_cancelled() {
//             println!("Send Ctrl-C again to kill the process.");
//             KILL_NEXT.store(true, Ordering::Relaxed);
//             return;
//         }
//
//         println!("Received Ctrl-C, closing...");
//         CANCELLATION_TOKEN.cancel();
//     })
// }