mod config;
mod endpoint;
mod http;
mod latency;
mod render;
mod runner;
mod transfer;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

#[tokio::main]
async fn main() {
    let cfg = match config::load() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("  [✗] {}", e);
            std::process::exit(1);
        }
    };

    http::init_tls();

    let is_tty = render::is_tty();
    let renderer = Arc::new(render::Renderer::new(is_tty));

    // Cancellation channel
    let (cancel_tx, cancel_rx) = tokio::sync::watch::channel(false);

    // Handle Ctrl+C: first press sets cancel flag, second press force-exits
    static FIRST_CTRL_C: AtomicBool = AtomicBool::new(false);
    let cancel_tx_clone = cancel_tx.clone();
    ctrlc::set_handler(move || {
        if FIRST_CTRL_C.swap(true, Ordering::SeqCst) {
            // Second Ctrl+C: force exit immediately
            std::process::exit(130);
        }
        let _ = cancel_tx_clone.send(true);
    })
    .expect("Error setting Ctrl-C handler");

    let exit_code = runner::run(&cfg, &renderer, is_tty, &cancel_rx).await;
    std::process::exit(exit_code);
}
