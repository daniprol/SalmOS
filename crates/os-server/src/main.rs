//! `salmos-server`: the server on this computer. For the one on Cloudflare, see `server/cloudflare`.

#[cfg(not(target_family = "wasm"))]
fn main() -> Result<(), String> {
    use clap::Parser;

    /// The small server of SalmOS: the list of apps, the cards of people, and sealed letters.
    #[derive(Parser)]
    #[command(name = "salmos-server", version)]
    struct Options {
        /// Where it listens. For others, put it behind a server with https.
        #[arg(long, default_value = "127.0.0.1:8787")]
        address: std::net::SocketAddr,
        /// The file with everything that it keeps.
        #[arg(long, default_value = "salmos-server.db")]
        data: std::path::PathBuf,
    }

    let options = Options::parse();
    let outside = os_server::local::outside(Some(&options.data))?;
    os_server::local::serve(options.address, outside, |address| println!("http://{address}"))
}

/// Cloudflare has a way in of its own.
#[cfg(target_family = "wasm")]
fn main() {}
