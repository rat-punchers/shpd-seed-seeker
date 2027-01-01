//! Human-readable scouting for seed codes and UTC daily runs.

use crate::Palette;
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::Path;

use shpd_seedfinder_core::catalog::item;
use shpd_seedfinder_core::challenges::Challenges;
use shpd_seedfinder_core::main_world::generate_main_world_with_trinket;
use shpd_seedfinder_core::seed::DungeonSeed;

pub fn parse_seed(value: Option<&str>, daily: bool) -> Result<DungeonSeed, String> {
    if let Some(value) = value {
        if daily {
            DungeonSeed::from_daily_date(value)
        } else {
            DungeonSeed::from_code(value)
        }
        .map_err(|error| error.to_string())
    } else if daily {
        let seconds = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|error| error.to_string())?
            .as_secs();
        DungeonSeed::daily_at_unix_seconds(seconds).map_err(|error| error.to_string())
    } else {
        Err("--scout requires a XXX-XXX-XXX seed code".to_owned())
    }
}

pub fn run(seed: DungeonSeed, items: Option<&Path>, output: Option<&Path>) -> Result<(), String> {
    let query = items.map(super::load_query).transpose()?;
    if let (Some(input), Some(output)) = (items, output) {
        if std::fs::canonicalize(input).ok() == std::fs::canonicalize(output).ok() {
            return Err("--output must be different from the --items file".to_owned());
        }
    }
    if let Some(output) = output {
        let text = report(seed, query.as_ref())?;
        std::fs::write(output, text).map_err(|error| error.to_string())
    } else {
        let text = render(seed, query.as_ref(), Palette::stdout())?;
        std::io::stdout()
            .lock()
            .write_all(text.as_bytes())
            .map_err(|error| error.to_string())
    }
}

pub(super) fn report(
    seed: DungeonSeed,
    query: Option<&super::SearchQuery>,
) -> Result<String, String> {
    render(seed, query, Palette::default())
}

fn render(
    seed: DungeonSeed,
    query: Option<&super::SearchQuery>,
    colors: Palette,
) -> Result<String, String> {
    let Palette {
        title,
        label,
        value,
        shattered,
        accent,
        warning,
        reset,
        ..
    } = colors;
    let challenges = query.map_or(Challenges::NONE, |q| q.challenges);
    let selected = query.and_then(|q| shpd_seedfinder_core::trinkets::selected_for_query(seed, q));
    let world = generate_main_world_with_trinket(seed, 24, challenges, selected)
        .map_err(|error| error.to_string())?;
    let mut text = format!(
        "{title}{}{reset} {shattered}{seed}{reset}\nShattered Pixel Dungeon {value}{}{reset}\n",
        if seed.is_daily() {
            "Daily run (UTC)"
        } else {
            "Seed"
        },
        shpd_seedfinder_core::SHPD_VERSION
    );
    writeln!(
        text,
        "{label}Trinket:{reset} {accent}{}{reset}",
        selected.map_or("None", |id| item(id).name)
    )
    .unwrap();
    if let Some(query) = query {
        let matches = shpd_seedfinder_core::query::scout_matches(&world, query);
        let outcome = if matches.matched_requirements == matches.total_requirements {
            shattered
        } else {
            warning
        };
        writeln!(
            text,
            "{outcome}{} of {} requirements matched{reset}",
            matches.matched_requirements, matches.total_requirements
        )
        .unwrap();
    }
    for depth in 1..=24 {
        let floor: Vec<_> = world
            .items
            .iter()
            .filter(|entry| entry.depth == depth)
            .collect();
        if floor.is_empty() {
            continue;
        }
        writeln!(text, "\n{title}Floor {depth}{reset}").unwrap();
        for entry in floor {
            write!(
                text,
                "  {value}{}{reset} {}+{}{reset}",
                item(entry.item).name,
                if entry.displayed_upgrade() > 0 {
                    shattered
                } else {
                    ""
                },
                entry.displayed_upgrade()
            )
            .unwrap();
            if let Some(effect) = entry.effect {
                write!(text, " {accent}{}{reset}", effect.wire_name()).unwrap();
            }
            if entry.cursed {
                write!(text, " {}[cursed]{reset}", colors.error).unwrap();
            }
            if entry.secret {
                write!(text, " {warning}[secret]{reset}").unwrap();
            }
            write!(text, " — {:?}", entry.source).unwrap();
            if entry.accessibility != shpd_seedfinder_core::model::Accessibility::Independent {
                write!(text, " ({:?})", entry.accessibility).unwrap();
            }
            text.push('\n');
        }
    }
    let deck = shpd_seedfinder_core::artifacts::deck_at(&world, 0);
    let entries = deck.iter().map(|&id| item(id).name).collect::<Vec<_>>();
    writeln!(text, "\n  {}", entries.join(" · ")).unwrap();
    Ok(text)
}
