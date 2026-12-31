//! Operator CLI for populating a development database with synthetic demo data.

use anyhow::ensure;
use clap::Args as ClapArgs;
use lfsplanet_hotlaps::demo::progress;
use lfsplanet_zinc::demo::DemoDriver;
use rand::{SeedableRng, rngs::StdRng};
use sea_orm::TransactionTrait;
use time::OffsetDateTime;

use crate::{Planet, cli::Args};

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
    /// Seed for repeatable generation; randomly chosen when omitted.
    #[arg(long)]
    pub seed: Option<u64>,
}

pub(crate) async fn run(args: &Args, options: &DemoArgs) -> anyhow::Result<()> {
    ensure!(options.yes, "generating demo data requires --yes");
    eprintln!("Connecting to the database for demo generation...");
    let planet = Planet::connect(&args.config, 2).await?;
    let database = planet.database;
    let seed = options.seed.unwrap_or_else(rand::random);
    eprintln!("Demo seed: {seed} (repeat with --seed {seed})");

    if !options.zinc_only {
        let mut rng = StdRng::seed_from_u64(seed);
        let now = OffsetDateTime::now_utc();
        let transaction = database.begin().await?;
        progress(
            "Waiting for the catalogue lock",
            lfsplanet_core::db::lock_catalogue_write(&transaction),
        )
        .await?;
        progress(
            "Creating demo tracks, vehicles, and badges",
            lfsplanet_core::demo::seed_catalogue(&transaction),
        )
        .await?;
        let players =
            lfsplanet_core::demo::upsert_players(&transaction, &mut rng, options.players, now)
                .await?;
        let pending = lfsplanet_hotlaps::demo::populate_in(
            &transaction,
            &mut rng,
            &players,
            options.coverage,
            now,
        )
        .await?;
        progress("Committing demo data", transaction.commit()).await?;
        let count = pending.finish(&database).await?;
        println!(
            "Generated {} demo player profiles and inserted {count} new demo hotlaps.",
            options.players
        );
    }

    if options.zinc_races > 0 {
        let drivers: Vec<DemoDriver> = lfsplanet_hotlaps::demo::demo_players(&database)
            .await?
            .into_iter()
            .map(|player| DemoDriver {
                username: player.username,
                display_name: player.display_name,
            })
            .collect();
        let mut rng = StdRng::seed_from_u64(seed);
        lfsplanet_zinc::demo::populate(
            &database,
            &mut rng,
            &drivers,
            options.zinc_races,
            OffsetDateTime::now_utc(),
        )
        .await?;
        println!(
            "Inserted {} ZINC races between demo players.",
            options.zinc_races
        );
    }

    Ok(())
}
