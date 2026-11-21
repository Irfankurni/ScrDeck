use clap::Parser;

#[derive(Parser, Debug, Clone)]
#[command(
    name = "scrdeck",
    about = "ScrDeck Desktop Host - Low-latency Second Display, Touchpad, & Universal Clipboard",
    version
)]
pub struct Cli {
    /// Run in headless background mode without desktop GUI
    #[arg(long, default_value_t = false)]
    pub headless: bool,

    /// UDP port for the QUIC dual-channel transport server
    #[arg(short, long, default_value_t = 7878)]
    pub port: u16,

    /// Custom host device name advertised via mDNS on the LAN
    #[arg(short, long)]
    pub name: Option<String>,

    /// Milliseconds between local OS clipboard polling checks
    #[arg(long, default_value_t = 200)]
    pub clipboard_poll_ms: u64,
}
