//! `aoex prbl` — THE PROBLEM SUBSTRATE's own commands (family prbl): what
//! is wrong in the estate, from every source that raises it, out of the
//! one store `$AO_DATA/state/prbl/<source>/<scope>`.
//!
//! The reads change nothing: the occurrences, their groups, the ledger,
//! what recurs. `raise` is how a family or a foreign event source opens
//! and resolves an occurrence.
//!
//! Exit: 0 · 2 usage · 3 refused: a value, a file or the store does not
//! hold, or there is no such occurrence or group.

mod read;
mod run;

use std::process::ExitCode;

use clap::builder::PossibleValuesParser as OneOf;
use clap::{Parser, Subcommand};

/// The family's message catalog (PRBL<NNNN><severity>).
const MESSAGES: &str = include_str!("../../specs/msgs/messages.yaml");

const STATES: [&str; 3] = ["open", "resolved", "all"];
const SEVERITIES: [&str; 3] = ["info", "warning", "critical"];
const SEVERITIES_OR_ALL: [&str; 4] = ["all", "info", "warning", "critical"];

/// The problem substrate: every problem in one place — the occurrences
/// each source raises (moni's watches, wfen's failed runs, a foreign alert
/// manager), their groups, the ledger of every change and what recurs. The
/// reads change nothing; `raise` opens and resolves an occurrence
#[derive(Parser)]
#[command(name = "aoex-prbl", bin_name = "aoex prbl", version, disable_help_subcommand = true)]
struct Cli {
    #[command(subcommand)]
    command: Top,
}

#[derive(Subcommand)]
enum Top {
    /// List: occurrences — what is wrong, from every source; groups — the occurrences that belong together; recurring — what went wrong more than once.
    List {
        #[command(subcommand)]
        cmd: ListCmd,
    },
    /// Show: occurrence — one occurrence with its ledger; group — one group with its occurrences; ledger — every change, who and when.
    Show {
        #[command(subcommand)]
        cmd: ShowCmd,
    },
    /// Raise: occurrence — open or resolve one occurrence; occurrences — a file of them (an Alertmanager webhook, or JSONL).
    Raise {
        #[command(subcommand)]
        cmd: RaiseCmd,
    },
}

#[derive(Subcommand)]
enum ListCmd {
    /// The occurrences of every source: what is open, what was resolved, how bad, since when.
    ///
    /// An occurrence is one key (a trigger, a card, an alert name) being
    /// wrong on one asset. The open ones are what each source last saved
    /// (problems.json), the resolved ones come from its ledger. A store
    /// that does not read is said and left out. Exit 0; 3 the store does
    /// not hold.
    #[command(after_long_help = "Examples:\n  aoex prbl list occurrences\n  aoex prbl list occurrences --source moni --state all --severity critical\n  aoex prbl list occurrences --group 'same-trigger:disk@20261223T100000Z' --json true")]
    Occurrences {
        /// Only this source's (moni, wfen, …); empty = every source.
        #[arg(long, value_name = "PROBLEM_SOURCE", default_value = "")]
        source: String,
        /// Only this scope of a source (watch, runs, …); empty = every scope.
        #[arg(long, value_name = "PROBLEM_SCOPE", default_value = "")]
        scope: String,
        /// Only the occurrences in this state.
        #[arg(long, value_name = "STATE", value_parser = OneOf::new(STATES), default_value = "open")]
        state: String,
        /// Only the occurrences of this severity.
        #[arg(long, value_name = "SEVERITY", value_parser = OneOf::new(SEVERITIES_OR_ALL), default_value = "all")]
        severity: String,
        /// Only the occurrences of this group; empty = grouped or not.
        #[arg(long, value_name = "PROBLEM_GROUP", default_value = "")]
        group: String,
        /// JSON instead of the table.
        #[arg(long)]
        json: bool,
    },
    /// The groups each source keeps: the occurrences that belong together, with their rule and root.
    ///
    /// A group is a correlated event of the source (the same key in a
    /// sliding window, or the assets depending on a failed one). Exit 0; 3
    /// the store does not hold.
    #[command(after_long_help = "Examples:\n  aoex prbl list groups\n  aoex prbl list groups --source moni --json true")]
    Groups {
        /// Only this source's; empty = every source.
        #[arg(long, value_name = "PROBLEM_SOURCE", default_value = "")]
        source: String,
        /// Only this scope of a source; empty = every scope.
        #[arg(long, value_name = "PROBLEM_SCOPE", default_value = "")]
        scope: String,
        /// JSON instead of the table.
        #[arg(long)]
        json: bool,
    },
    /// What went wrong more than once: the openings per source and key, with reopenings, assets, first and last seen.
    ///
    /// Counted from the ledgers. The same key on several assets is one
    /// recurring thing; a reopening is an opening on an asset where it had
    /// been resolved before. The JSON also carries the openings per day (the
    /// trend). Exit 0; 3 the store does not hold.
    #[command(after_long_help = "Examples:\n  aoex prbl list recurring\n  aoex prbl list recurring --days 90 --min 3 --source moni --json true")]
    Recurring {
        /// Over the last so many days.
        #[arg(long, value_name = "RECURRENCE_DAYS", default_value_t = 30)]
        days: u32,
        /// Only what opened at least so often.
        #[arg(long, value_name = "MIN_OPENINGS", default_value_t = 2)]
        min: u32,
        /// Only this source's; empty = every source.
        #[arg(long, value_name = "PROBLEM_SOURCE", default_value = "")]
        source: String,
        /// JSON instead of the table.
        #[arg(long)]
        json: bool,
    },
}

#[derive(Subcommand)]
enum ShowCmd {
    /// One occurrence: its state, severity and times, the earlier ones of the same key and asset, and its ledger entries.
    ///
    /// The occurrence shown is the open one, else the one resolved last. A
    /// key that is wrong on several assets needs --asset: none is guessed.
    /// Exit 0; 3 there is no such occurrence.
    #[command(after_long_help = "Examples:\n  aoex prbl show occurrence --source moni --key disk-full --asset db1\n  aoex prbl show occurrence --source wfen --key wfen:nightly-backup --json true")]
    Occurrence {
        /// The source that raised it (moni, wfen, …).
        #[arg(long, value_name = "PROBLEM_SOURCE", required = true)]
        source: String,
        /// What is wrong: the trigger, the card, the alert name.
        #[arg(long, value_name = "OCCURRENCE_KEY", required = true)]
        key: String,
        /// The asset it is wrong on; empty = the key's one asset.
        #[arg(long, value_name = "ASSET", default_value = "")]
        asset: String,
        /// Only this scope of the source; empty = every scope.
        #[arg(long, value_name = "PROBLEM_SCOPE", default_value = "")]
        scope: String,
        /// JSON instead of lines.
        #[arg(long)]
        json: bool,
    },
    /// One group: its rule, key, root and times, and the occurrences in it.
    ///
    /// Exit 0; 3 there is no such group.
    #[command(after_long_help = "Examples:\n  aoex prbl show group --group 'same-trigger:disk@20261223T100000Z'\n  aoex prbl show group --group 'same-trigger:disk@20261223T100000Z' --source moni --json true")]
    Group {
        /// The group's id (`aoex prbl list groups`).
        #[arg(long, value_name = "PROBLEM_GROUP", required = true)]
        group: String,
        /// Only this source's; empty = every source.
        #[arg(long, value_name = "PROBLEM_SOURCE", default_value = "")]
        source: String,
        /// JSON instead of lines.
        #[arg(long)]
        json: bool,
    },
    /// The ledger: every change of every occurrence, who and when, the oldest first.
    ///
    /// The kinds: opened, resolved, acknowledged, noted, suppressed,
    /// grouped, attributed, evidence. Exit 0; 3 --since is not a moment, or
    /// the store does not hold.
    #[command(after_long_help = "Examples:\n  aoex prbl show ledger\n  aoex prbl show ledger --source moni --key disk-full --since 2026-12-01T00:00:00Z --json true")]
    Ledger {
        /// Only this source's; empty = every source.
        #[arg(long, value_name = "PROBLEM_SOURCE", default_value = "")]
        source: String,
        /// Only this scope of a source; empty = every scope.
        #[arg(long, value_name = "PROBLEM_SCOPE", default_value = "")]
        scope: String,
        /// Only the entries of this key; empty = every key.
        #[arg(long, value_name = "OCCURRENCE_KEY", default_value = "")]
        key: String,
        /// Only the entries of this asset; empty = every asset.
        #[arg(long, value_name = "ASSET", default_value = "")]
        asset: String,
        /// Only what happened at or after this moment (RFC 3339, or a day YYYY-MM-DD); empty = from the beginning.
        #[arg(long, value_name = "SINCE", default_value = "")]
        since: String,
        /// JSON instead of the table.
        #[arg(long)]
        json: bool,
    },
}

#[derive(Subcommand)]
enum RaiseCmd {
    /// Open or resolve one occurrence in the store: `problem` opens it once, `ok` resolves it.
    ///
    /// An occurrence that is open already stays as it is, and so does an
    /// `ok` with nothing open: said, exit 0. Each change is a ledger entry,
    /// who = the source. The store is the source's scope
    /// ($AO_DATA/state/prbl/<source>/<scope>). Exit 0; 3 refused.
    #[command(after_long_help = "Examples:\n  aoex prbl raise occurrence --source backup --key nightly-copy --asset nas1 --severity critical --state problem\n  aoex prbl raise occurrence --source backup --key nightly-copy --asset nas1 --state ok --dry-run true")]
    Occurrence {
        /// Who raises it: a family or a foreign source, as a name (lowercase letters, digits, -, _ and .).
        #[arg(long, value_name = "PROBLEM_SOURCE", required = true)]
        source: String,
        /// What is wrong: a trigger, a card, an alert name.
        #[arg(long, value_name = "OCCURRENCE_KEY", required = true)]
        key: String,
        /// The asset it is wrong on.
        #[arg(long, value_name = "ASSET", required = true)]
        asset: String,
        /// How bad it is.
        #[arg(long, value_name = "SEVERITY", value_parser = OneOf::new(SEVERITIES), default_value = "warning")]
        severity: String,
        /// The state the source says: problem opens the occurrence, ok resolves it.
        #[arg(long, value_name = "RAISED_STATE", value_parser = OneOf::new(["problem", "ok"]), required = true)]
        state: String,
        /// The source's scope the occurrence is kept in.
        #[arg(long, value_name = "PROBLEM_SCOPE", default_value = "raised")]
        scope: String,
        /// true = say what would change, write nothing.
        #[arg(long = "dry-run", value_name = "DRY_RUN", num_args = 0..=1, default_missing_value = "true", action = clap::ArgAction::Set, default_value_t = false)]
        dry_run: bool,
        /// JSON instead of lines.
        #[arg(long)]
        json: bool,
    },
    /// A file of states into the store: an Alertmanager webhook body, or JSONL — the whole file or nothing of it.
    ///
    /// The webhook: `{"alerts": [...]}`, each with `status` firing or
    /// resolved, `labels.alertname` (the key), `labels.instance` or
    /// `labels.job` (the asset), `labels.severity`, `startsAt`, `endsAt`.
    /// JSONL: one `{"key", "asset", "severity", "state", "at"}` per line,
    /// state problem or ok; a line without `at` is now. A file with a fault
    /// changes nothing. Exit 0; 3 a fault, named with its line.
    #[command(after_long_help = "Examples:\n  aoex prbl raise occurrences --source alertmanager --file webhook.json --dry-run true\n  aoex prbl raise occurrences --source backup --file states.jsonl")]
    Occurrences {
        /// Who raises them: a family or a foreign source, as a name.
        #[arg(long, value_name = "PROBLEM_SOURCE", required = true)]
        source: String,
        /// The file; - = the input.
        #[arg(value_hint = clap::ValueHint::AnyPath, long, value_name = "FILE", required = true)]
        file: String,
        /// The source's scope the occurrences are kept in.
        #[arg(long, value_name = "PROBLEM_SCOPE", default_value = "raised")]
        scope: String,
        /// true = judge the file, say what would change, write nothing.
        #[arg(long = "dry-run", value_name = "DRY_RUN", num_args = 0..=1, default_missing_value = "true", action = clap::ArgAction::Set, default_value_t = false)]
        dry_run: bool,
        /// JSON instead of lines.
        #[arg(long)]
        json: bool,
    },
}

/// A failure: its exit code and its catalog message.
#[derive(Debug)]
struct Fail(u8, String);

/// The catalog's text of message `n`, `{name}` filled from `args`.
fn msg(n: u32, args: &[(&str, &str)]) -> String {
    match u16::try_from(n).ok().and_then(|n| msgh_lib::Catalog::from_yaml(MESSAGES).ok()?.render(n, args).ok()) {
        Some((id, text)) => format!("{id} {text}"),
        None => format!("PRBL{n:04}E (no text)"),
    }
}

fn say(n: u32, args: &[(&str, &str)]) {
    eprintln!("{}", msg(n, args));
}

/// What the generator of the man pages and the CLI spec knows of prbl (`AO_GENERATE`).
const GENERATE: command_spec::generate::Family = command_spec::generate::Family::new("prbl", "aoex-prbl", &[]);

/// THE FAMILY'S REST API (`aoex prbl serve [--listen ADDR]`, the fleet's
/// REST doctrine, ao docs/md/rest-api.md): the activities of the command
/// spec over HTTP. prbl is not on the shared router, so it answers `serve`
/// itself, before its parser.
fn rest_family() -> command_spec::router::Family {
    command_spec::router::Family {
        name: "prbl",
        env_prefix: "PRBL",
        share_dir: "ao-prbl",
        spec_path: "specs/run/cli/cli.yaml",
        routable_verbs: &[],
        workflow_verbs: &[],
        mode_defaults: &[],
        compiled_verbs: &[],
        restart_verbs: &[],
        idempotent_verbs: &[],
        surface: &[],
        source_wf_dir: Some(concat!(env!("CARGO_MANIFEST_DIR"), "/../specs/run/wf")),
        inline_flag: None,
    }
}

/// `aoex prbl serve …` → the server, else `None` (the parser's turn).
fn serve_if_asked() -> Option<ExitCode> {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    if argv.first().map(String::as_str) != Some(command_spec::rest::SERVE_VERB) {
        return None;
    }
    Some(match command_spec::rest::server::serve_main(&rest_family(), &argv[1..], command_spec::rest::server::Options::default()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::from(1)
        }
    })
}

fn main() -> ExitCode {
    if let Some(code) = command_spec::generate::answer(&GENERATE, <Cli as clap::CommandFactory>::command) {
        return ExitCode::from(code);
    }
    command_spec::release_main!();
    if let Some(code) = serve_if_asked() {
        return code;
    }
    let cli = command_spec::clap_bridge::parse_with_policy::<Cli>();
    match run::run(cli) {
        Ok(code) => code,
        Err(Fail(code, m)) => {
            eprintln!("{m}");
            ExitCode::from(code)
        }
    }
}
