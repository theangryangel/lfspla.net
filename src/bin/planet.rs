//! lfspla.net API, replay validator, and operator CLI.

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    lfsplanet::init_logging();
    lfsplanet::run_cli().await
}
