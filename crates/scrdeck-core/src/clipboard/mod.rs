pub mod backend;
pub mod manager;

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub use backend::ArboardClipboard;
pub use backend::{ClipboardBackend, MockClipboard};
pub use manager::{compute_clipboard_hash, ClipboardManager};
