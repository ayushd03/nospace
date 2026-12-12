use clap::{Parser, Subcommand};
use nospace_core::{clean_bulk, scan, Choices, Env, Item, Mode, Registry, Report, Safety};
use std::process::ExitCode;

#[derive(Parser)]
#[command(version, about)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Show what can be removed. Never deletes anything.
    Scan {
        /// Print the full report as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Remove what `scan` reports as safe, plus anything you chose to always clean.
    Clean {
        /// Also remove inactive items marked "caution".
        #[arg(long)]
        include_caution: bool,
        /// Only clean these rule ids (repeatable).
        #[arg(long = "rule", value_name = "ID")]
        rules: Vec<String>,
        /// Move to the trash instead of deleting.
        #[arg(long)]
        trash: bool,
        /// Required to actually delete; without it, only lists what would go.
        #[arg(long, short)]
        yes: bool,
    },
    /// List every rule and its targets.
    Rules,
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("error: {message}");
            ExitCode::FAILURE
        }
    }
}

fn run(cli: Cli) -> Result<(), String> {
    let env = Env::current().ok_or("could not find your home folder")?;
    // Choices made in the app apply here too: "never clean" items are hidden
    // and tracked folders are scanned.
    let choices =
        Choices::load().map_err(|error| format!("cannot read cleanup choices: {error}"))?;
    let registry = Registry::load()
        .map_err(|e| e.to_string())?
        .with_folders(&env, &choices);
    for warning in &registry.warnings {
        eprintln!("warning: skipped: {warning}");
    }
    let scan = |registry: &Registry, env: &Env| {
        let mut report = scan(registry, env, &|_| {});
        report.apply(&choices);
        report
    };

    match cli.command {
        Command::Rules => {
            for rule in registry.rules() {
                println!("{:<18} {}", rule.id, rule.name);
                for target in &rule.targets {
                    println!("  {:<16} {:?}: {}", target.id, target.safety, target.name);
                }
            }
        }
        Command::Scan { json } => {
            let report = scan(&registry, &env);
            if json {
                let text = serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?;
                println!("{text}");
            } else {
                print_report(&report);
            }
        }
        Command::Clean {
            include_caution,
            rules,
            trash,
            yes,
        } => {
            for id in &rules {
                if !registry.rules().iter().any(|rule| rule.id == *id) {
                    return Err(format!("unknown rule `{id}`; see `nospace rules`"));
                }
            }
            let report = scan(&registry, &env);
            let wanted = |rule_id: &str| rules.is_empty() || rules.iter().any(|id| id == rule_id);
            let levels: &[Safety] = if include_caution {
                &[Safety::Safe, Safety::Caution]
            } else {
                &[Safety::Safe]
            };
            let selections: Vec<_> = levels
                .iter()
                .flat_map(|safety| report.selections(*safety))
                .filter(|selection| wanted(&selection.rule_id))
                .collect();
            let mut total = 0;
            for rule in report.rules.iter().filter(|rule| wanted(&rule.id)) {
                for target in &rule.targets {
                    let selected = || {
                        target
                            .items
                            .iter()
                            .filter(|item| !item.recent && levels.contains(&item.safety))
                    };
                    let size: u64 = selected().map(|item| item.size).sum();
                    if size > 0 {
                        println!("{:>10}  {} / {}", human(size), rule.name, target.name);
                        if !yes {
                            for item in selected() {
                                print_item(item);
                            }
                        }
                        total += size;
                    }
                }
            }
            println!("{:>10}  selected", human(total));
            if !yes {
                println!("\nDry run. Run again with --yes to clean. Active items require individual selection in the app.");
                return Ok(());
            }
            let mode = if trash { Mode::Trash } else { Mode::Delete };
            let max_safety = if include_caution {
                Safety::Caution
            } else {
                Safety::Safe
            };
            let outcomes = clean_bulk(&registry, &env, &selections, mode, max_safety, &|_| {});
            let failed: Vec<_> = outcomes.iter().filter(|o| o.error.is_some()).collect();
            for outcome in &failed {
                let error = outcome.error.as_deref().unwrap_or_default();
                eprintln!("failed: {}: {error}", outcome.path.display());
            }
            let trashed = outcomes.iter().filter(|o| o.trashed).count();
            println!(
                "\nRemoved {} of {} items{}.",
                outcomes.len() - failed.len(),
                outcomes.len(),
                match trashed {
                    0 => String::new(),
                    n => format!(" ({n} moved to the Trash)"),
                }
            );
            if !failed.is_empty() {
                return Err(format!("{} item(s) could not be removed", failed.len()));
            }
        }
    }
    Ok(())
}

fn print_report(report: &Report) {
    for rule in &report.rules {
        println!("{:>10}  {}", human(rule.size), rule.name);
        for target in &rule.targets {
            println!("{:>10}    {}", human(target.size), target.name);
            for item in &target.items {
                print_item(item);
            }
        }
    }
    println!("{:>10}  total", human(report.size));
    if !report.advice.is_empty() {
        println!("\nNeeds your action:");
        for advice in &report.advice {
            let size = if advice.size > 0 {
                human(advice.size)
            } else {
                String::new()
            };
            println!("{size:>10}  {}. {}", advice.title, advice.detail);
        }
    }
}

fn print_item(item: &Item) {
    let status = if item.recent {
        "active"
    } else if item.safety == Safety::Caution {
        "caution"
    } else {
        "safe"
    };
    println!(
        "{:>10}      {} ({status})",
        human(item.size),
        item.path.display()
    );
}

/// Decimal units, matching Finder and most disk tools.
fn human(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1000.0 && unit < UNITS.len() - 1 {
        value /= 1000.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}
