#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub mod enigo_backend;
pub mod injector;
pub mod mock;

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub use enigo_backend::EnigoInputInjector;
pub use injector::InputInjector;
pub use mock::MockInputInjector;
