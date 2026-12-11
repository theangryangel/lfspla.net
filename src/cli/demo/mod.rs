mod generate;
mod persist;
mod zinc;
mod zinc_events;

use crate::{cli::Args, settings::Settings};
use anyhow::ensure;
use clap::Args as ClapArgs;
use lfsplanet_core::db;
#[derive(Clone, Debug, Eq, PartialEq, ClapArgs)]
pub(crate) struct DemoArgs {
    /// Confirm database writes.
    #[arg(long, required = true)]
    pub yes: bool,
    /// Number of synthetic player profiles to generate this run.
    #[arg(long, default_value_t = 100, value_parser = clap::value_parser!(u32).range(1..=100_000))]
    pub players: u32,
    /// Percent of demo combinations to include.
    #[arg(long, default_value_t = 90, value_parser = clap::value_parser!(u8).range(1..=100))]
    pub coverage: u8,
    /// ZINC races to generate between the demo players; 0 skips them.
    #[arg(long, default_value_t = 60, value_parser = clap::value_parser!(u32).range(0..=10_000))]
    pub zinc_races: u32,
    /// Only race the demo players already in the database: no new players or hotlaps.
    #[arg(long)]
    pub zinc_only: bool,
    /// Only add example Zinc events: no new players, hotlaps or races.
    #[arg(long, conflicts_with = "zinc_only")]
    pub zinc_events_only: bool,
    /// Seed for repeatable generation; randomly chosen when omitted.
    #[arg(long)]
    pub seed: Option<u64>,
}

pub(crate) async fn run(args: &Args, options: &DemoArgs) -> anyhow::Result<()> {
    ensure!(options.yes, "generating demo data requires --yes");
    let settings = Settings::load(&args.config)?;
    eprintln!("Connecting to the database for demo generation...");
    let database = db::connect(&settings.database, 2).await?;
    let now = time::OffsetDateTime::now_utc();
    let server_id = settings
        .zinc
        .as_ref()
        .map_or("default", |zinc| zinc.server_id.as_str());
    let events = zinc_events::populate(&database, server_id, now).await?;
    println!("Inserted {events} demo Zinc events (existing events preserved).");
    if options.zinc_events_only {
        let results = zinc_events::populate_results(&database, server_id, now).await?;
        println!("Inserted {results} demo event results (existing results preserved).");
        return Ok(());
    }
    if !options.zinc_only {
        let count = persist::populate(&database, options).await?;
        println!(
            "Generated {} demo player profiles and inserted {count} new demo hotlaps.",
            options.players
        );
    }
    let results = zinc_events::populate_results(&database, server_id, now).await?;
    println!("Inserted {results} demo event results (existing results preserved).");
    if options.zinc_races > 0 {
        let mut rng = <rand::rngs::StdRng as rand::SeedableRng>::seed_from_u64(
            options.seed.unwrap_or_else(rand::random),
        );
        zinc::populate(&database, &mut rng, options.zinc_races, now).await?;
        println!(
            "Inserted {} ZINC races between demo players.",
            options.zinc_races
        );
    }
    Ok(())
}
