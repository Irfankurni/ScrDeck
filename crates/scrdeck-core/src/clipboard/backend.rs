#[allow(unused_imports)]
use crate::error::Error;
use crate::error::Result;
use std::sync::{Arc, Mutex};

/// Trait abstracting OS clipboard operations
pub trait ClipboardBackend: Send + Sync {
    fn get_text(&mut self) -> Result<String>;
    fn set_text(&mut self, text: &str) -> Result<()>;
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
/// Real OS Clipboard backend using `arboard`
pub struct ArboardClipboard {
    inner: Option<arboard::Clipboard>,
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
impl ArboardClipboard {
    /// Creates a new ArboardClipboard, attempting to connect to OS clipboard
    pub fn new() -> Self {
        match arboard::Clipboard::new() {
            Ok(cb) => Self { inner: Some(cb) },
            Err(e) => {
                tracing::warn!("Could not initialize OS clipboard (headless/no display?): {e}");
                Self { inner: None }
            }
        }
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
impl Default for ArboardClipboard {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
impl ClipboardBackend for ArboardClipboard {
    fn get_text(&mut self) -> Result<String> {
        let cb = self
            .inner
            .as_mut()
            .ok_or_else(|| Error::Io(std::io::Error::new(std::io::ErrorKind::NotFound, "No OS clipboard available")))?;
        cb.get_text().map_err(|e| Error::Protocol(format!("Clipboard get error: {e}")))
    }

    fn set_text(&mut self, text: &str) -> Result<()> {
        let cb = self
            .inner
            .as_mut()
            .ok_or_else(|| Error::Io(std::io::Error::new(std::io::ErrorKind::NotFound, "No OS clipboard available")))?;
        cb.set_text(text).map_err(|e| Error::Protocol(format!("Clipboard set error: {e}")))
    }
}

/// In-memory Mock Clipboard backend for tests and headless verification
#[derive(Debug, Default, Clone)]
pub struct MockClipboard {
    text: Arc<Mutex<String>>,
}

impl MockClipboard {
    pub fn new() -> Self {
        Self {
            text: Arc::new(Mutex::new(String::new())),
        }
    }

    pub fn with_initial_text(text: &str) -> Self {
        Self {
            text: Arc::new(Mutex::new(text.to_string())),
        }
    }
}

impl ClipboardBackend for MockClipboard {
    fn get_text(&mut self) -> Result<String> {
        let guard = self.text.lock().unwrap();
        Ok(guard.clone())
    }

    fn set_text(&mut self, text: &str) -> Result<()> {
        let mut guard = self.text.lock().unwrap();
        *guard = text.to_string();
        Ok(())
    }
}
