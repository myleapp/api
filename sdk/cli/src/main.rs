// Copied by sdk/generator from sdk/generator/templates/cli/src/main.rs: edit the template.

//! `myle`: the Myle API from a terminal, with the Stripe CLI's commands and habits (`myle login`, `myle articles
//! list`, `myle get /…`, `-d key=value`, `--project-name`), on the Rust SDK. Guide:
//! <https://developers.myleapp.fr/en/guides/cli>.

mod commands;
mod config;
mod data;
mod invoke;
mod output;

use std::io::{BufRead, IsTerminal, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{ArgAction, Args, CommandFactory, Parser, Subcommand};
use clap_complete::Shell;
use serde_json::json;

use crate::commands::ResourceCommand;
use crate::config::{mask, Config};
use crate::invoke::{Context, Failure, Invocation, RawArgs};
use crate::output::{Color, Format, Level, Output};

/// The CLI's version (the SDK's: one version for every package of a publication).
const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The Myle API from your terminal: resource commands, raw HTTP requests, keys kept per project.
///
/// Start with `myle login --interactive`, then `myle resources`. Every answer is JSON on stdout (a file, a PDF,
/// with `-o <file>`); errors are the API's error object on stderr, with exit code 1.
///
/// In a script, pass `--format json`: warnings and other messages are then off (stderr holds the error object
/// alone), unless `--log-level warn|info|debug` asks for them, as JSON lines on stderr. `-i --format json` prints
/// `{status, headers, body}`: `myle articles retrieve article_… -i --format json | jq -r '.headers.etag'`.
#[derive(Debug, Parser)]
#[command(name = "myle", version, disable_version_flag = true, max_term_width = 110)]
struct Cli {
    /// Print the version
    #[arg(short = 'v', long = "version", action = ArgAction::Version)]
    version: Option<bool>,

    #[command(flatten)]
    global: Global,

    #[command(subcommand)]
    command: Command,
}

/// The flags every command takes.
#[derive(Debug, Args)]
struct Global {
    /// Use this API key for this command only (overrides MYLE_API_KEY and the project's key)
    #[arg(long, global = true, value_name = "KEY", hide_env_values = true)]
    api_key: Option<String>,

    /// The project (a profile of the config file: a key, an organization) [default: default]
    #[arg(short = 'p', long, global = true, value_name = "NAME", env = "MYLE_PROJECT_NAME")]
    project_name: Option<String>,

    /// The organization of the resource commands [default: the project's]
    #[arg(long, global = true, value_name = "ORGANIZATION_ID")]
    organization: Option<String>,

    /// The output: json (pretty on a terminal, compact in a pipe), jsonl (a list's items one per line), or the file
    /// of a command that answers one (its help says « Answers a file »), written with -o. Given json or jsonl, logs
    /// are off unless --log-level says otherwise, and JSON lines [default: json]
    #[arg(long, global = true, value_name = "FORMAT", value_parser = output::format_parser())]
    format: Option<String>,

    /// How many times a call is retried after a network error, a 429 or a 5xx when repeating is safe (0: never)
    /// [default: 2]
    #[arg(long, global = true, value_name = "N", env = "MYLE_MAX_RETRIES")]
    max_retries: Option<u32>,

    /// The language of error messages, fr or en (Accept-Language) [default: the project's accept_language, else
    /// English]
    #[arg(long, global = true, value_name = "TAG", env = "MYLE_ACCEPT_LANGUAGE")]
    accept_language: Option<String>,

    /// Colors: on, off, or auto (on a terminal, unless NO_COLOR is set)
    #[arg(long, global = true, value_enum, default_value_t = Color::Auto)]
    color: Color,

    /// How much to log on stderr [default: info; error with --format json or jsonl, where the logs given are JSON
    /// lines: {"level": "warn", "message": "…"}]
    #[arg(long, global = true, value_enum)]
    log_level: Option<Level>,

    /// The config file [default: $XDG_CONFIG_HOME/myle/config.toml, else ~/.config/myle/config.toml]
    #[arg(long, global = true, value_name = "FILE")]
    config: Option<PathBuf>,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Store an API key for the project (read on stdin, checked with GET /me)
    Login(LoginArgs),
    /// Forget the project's API key
    Logout {
        /// Forget every project's key
        #[arg(long)]
        all: bool,
    },
    /// Show or change the project's settings (api_key, organization, base_url, api_version, accept_language)
    #[command(arg_required_else_help = true)]
    Config(ConfigArgs),
    /// Who the key is: the user (GET /me), the project, the key's id and suffix
    Whoami,
    /// GET a path of the API: myle get /organizations/organization_…/articles --limit 3
    Get(RawArgs),
    /// POST to a path of the API: myle post /organizations/organization_…/articles -d name=…
    Post(RawArgs),
    /// PATCH a path of the API (a merge patch): myle patch /organizations/…/articles/article_… -d name=…
    Patch(RawArgs),
    /// DELETE a path of the API (asks on a terminal, refused off one, without --confirm)
    Delete(RawArgs),
    /// List the resource commands and their verbs
    Resources,
    /// Print a completion script: myle completion --shell bash > /etc/bash_completion.d/myle
    Completion {
        /// The shell
        #[arg(long, value_enum)]
        shell: Shell,
    },
    /// Print the version and the Myle-API-Version
    Version,
    #[command(flatten)]
    Resource(Box<ResourceCommand>),
}

#[derive(Debug, Args)]
struct LoginArgs {
    /// Paste an API key (read on stdin, never as an argument). The browser pairing of `stripe login` is not
    /// available yet: plain `myle login` does the same
    #[arg(short = 'i', long)]
    interactive: bool,
}

#[derive(Debug, Args)]
struct ConfigArgs {
    /// Print the config file (keys shown by their id and suffix)
    #[arg(long)]
    list: bool,
    /// Set a setting of the project: organization, base_url, api_version, accept_language
    #[arg(long, num_args = 2, value_names = ["KEY", "VALUE"])]
    set: Vec<String>,
    /// Remove a setting of the project
    #[arg(long, value_name = "KEY")]
    unset: Option<String>,
}

const SETTINGS: &[&str] = &["api_key", "organization", "base_url", "api_version", "accept_language"];

fn main() -> ExitCode {
    let cli = Cli::parse();
    let explicit = matches!(cli.global.format.as_deref(), Some("json" | "jsonl"));
    let format = if cli.global.format.as_deref() == Some("jsonl") { Format::Jsonl } else { Format::Json };
    let out = Output::new(format, explicit, cli.global.color, cli.global.log_level);
    match run(cli, &out) {
        Ok(()) => ExitCode::SUCCESS,
        Err(failure) => {
            out.failure(&failure);
            ExitCode::from(1)
        }
    }
}

fn runtime() -> Result<tokio::runtime::Runtime, Failure> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| Failure::local("cli.runtime", format!("cannot start: {e}")))
}

fn run(cli: Cli, out: &Output) -> Result<(), Failure> {
    let global = cli.global;
    let project = global.project_name.clone().unwrap_or_else(|| "default".to_string());
    let path = Config::path(global.config.as_deref()).map_err(|e| Failure::local("cli.config", e))?;
    let mut config = Config::load(&path).map_err(|e| Failure::local("cli.config", e))?;
    match cli.command {
        Command::Login(args) => login(&args, &global, &project, &mut config, out),
        Command::Logout { all } => logout(all, &project, &mut config, out),
        Command::Config(args) => configure(&args, &project, &mut config, out),
        Command::Whoami => {
            let ctx = Context::new(&global_settings(&global), &project, &config, out);
            let me = runtime()?.block_on(ctx.call_me())?;
            let (key, source) = match &ctx.api_key {
                Some((key, source)) => (json!(mask(key)), serde_json::Value::from(*source)),
                None => (json!(null), json!(null)),
            };
            out.value(&json!({
                "project": project,
                "key": key,
                "keySource": source,
                "organization": ctx.organization,
                "user": me,
            }));
            Ok(())
        }
        Command::Get(args) => raw("GET", args, &global, &project, &config, out),
        Command::Post(args) => raw("POST", args, &global, &project, &config, out),
        Command::Patch(args) => raw("PATCH", args, &global, &project, &config, out),
        Command::Delete(args) => raw("DELETE", args, &global, &project, &config, out),
        Command::Resources => {
            resources(out);
            Ok(())
        }
        Command::Completion { shell } => {
            clap_complete::generate(shell, &mut Cli::command(), "myle", &mut std::io::stdout());
            Ok(())
        }
        Command::Version => {
            println!("myle version {VERSION}");
            println!("Myle-API-Version {}", commands::API_VERSION);
            Ok(())
        }
        Command::Resource(command) => {
            let ctx = Context::new(&global_settings(&global), &project, &config, out);
            runtime()?.block_on(ctx.invoke(command.invocation()))
        }
    }
}

/// What the commands need of the global flags.
#[derive(Default)]
pub struct Settings {
    /// `--api-key`.
    pub api_key: Option<String>,
    /// `--organization`.
    pub organization: Option<String>,
    /// `--accept-language` (`MYLE_ACCEPT_LANGUAGE`).
    pub accept_language: Option<String>,
    /// `--max-retries` (`MYLE_MAX_RETRIES`).
    pub max_retries: Option<u32>,
    /// `--format <file format>`: the file to download (`pdf`).
    pub file_format: Option<String>,
}

fn global_settings(global: &Global) -> Settings {
    Settings {
        api_key: global.api_key.clone(),
        organization: global.organization.clone(),
        accept_language: global.accept_language.clone(),
        max_retries: global.max_retries,
        file_format: global.format.clone().filter(|f| !matches!(f.as_str(), "json" | "jsonl")),
    }
}

fn raw(method: &'static str, args: RawArgs, global: &Global, project: &str, config: &Config, out: &Output) -> Result<(), Failure> {
    let ctx = Context::new(&global_settings(global), project, config, out);
    runtime()?.block_on(ctx.invoke(Invocation::raw(method, args)))
}

fn read_secret(prompt: &str) -> Result<String, Failure> {
    let stdin = std::io::stdin();
    let line = if stdin.is_terminal() {
        rpassword::prompt_password(prompt).map_err(|e| Failure::local("cli.input", e.to_string()))?
    } else {
        let mut line = String::new();
        stdin.lock().read_line(&mut line).map_err(|e| Failure::local("cli.input", e.to_string()))?;
        line
    };
    Ok(line.trim().to_string())
}

fn login(args: &LoginArgs, global: &Global, project: &str, config: &mut Config, out: &Output) -> Result<(), Failure> {
    if global.api_key.is_some() {
        return Err(Failure::local(
            "cli.login",
            "`myle login` reads the key on stdin, never as an argument (it would stay in the shell history)",
        ));
    }
    if !args.interactive {
        out.info("Browser pairing (`stripe login` style) is not available yet: paste an API key instead.");
        out.info("Create one in Myle: « Mes clés d'API » (a user key) or the organization's « Clés d'API ».");
    }
    let key = read_secret("Enter your API key: ")?;
    if key.is_empty() {
        return Err(Failure::local("cli.login", "no API key was entered"));
    }
    let mut organization = global.organization.clone();
    if organization.is_none() && std::io::stdin().is_terminal() {
        eprint!("Organization id (organization_…), or Enter for none: ");
        let _ = std::io::stderr().flush();
        let mut line = String::new();
        let _ = std::io::stdin().lock().read_line(&mut line);
        let line = line.trim();
        if !line.is_empty() {
            organization = Some(line.to_string());
        }
    }
    // The key is checked before it is stored: GET /me with it, whatever MYLE_API_KEY says.
    let settings = Settings { api_key: Some(key.clone()), organization: organization.clone(), ..global_settings(global) };
    let ctx = Context::new(&settings, project, config, out);
    let me = runtime()?.block_on(ctx.call_me())?;
    config.set(project, "api_key", &key);
    match &organization {
        Some(org) => config.set(project, "organization", org),
        None => {
            config.unset(project, "organization");
        }
    }
    config.save().map_err(|e| Failure::local("cli.config", e))?;
    let who = format!(
        "{} {} <{}>",
        me["firstName"].as_str().unwrap_or_default(),
        me["lastName"].as_str().unwrap_or_default(),
        me["email"].as_str().unwrap_or_default()
    );
    out.info(&format!(
        "Done! Project {project}: {who}, key {}{}. Stored in {}.",
        mask(&key),
        organization.map(|o| format!(", organization {o}")).unwrap_or_default(),
        config.path.display()
    ));
    if std::env::var_os("MYLE_API_KEY").is_some() {
        out.warn("MYLE_API_KEY is set: it takes precedence over the stored key.");
    }
    Ok(())
}

fn logout(all: bool, project: &str, config: &mut Config, out: &Output) -> Result<(), Failure> {
    let removed = if all { config.remove_all() } else if config.remove_project(project) { vec![project.to_string()] } else { vec![] };
    if removed.is_empty() {
        out.info(&format!("No key stored for {}.", if all { "any project".to_string() } else { format!("project {project}") }));
        return Ok(());
    }
    config.save().map_err(|e| Failure::local("cli.config", e))?;
    out.info(&format!("Done! Forgot the key of project {}.", removed.join(", ")));
    Ok(())
}

fn configure(args: &ConfigArgs, project: &str, config: &mut Config, out: &Output) -> Result<(), Failure> {
    let check = |key: &str| {
        if SETTINGS.contains(&key) {
            Ok(())
        } else {
            Err(Failure::local("cli.config", format!("unknown setting {key:?} (one of {})", SETTINGS.join(", "))))
        }
    };
    if let [key, value] = args.set.as_slice() {
        check(key)?;
        if key == "api_key" {
            return Err(Failure::local("cli.config", "set the key with `myle login --interactive` (never as an argument)"));
        }
        config.set(project, key, value);
        config.save().map_err(|e| Failure::local("cli.config", e))?;
        out.info(&format!("Done! {key} of project {project} set."));
    }
    if let Some(key) = &args.unset {
        check(key)?;
        config.unset(project, key);
        config.save().map_err(|e| Failure::local("cli.config", e))?;
        out.info(&format!("Done! {key} of project {project} removed."));
    }
    if args.list {
        print!("{}", config.listing());
        if config.is_empty() {
            out.info(&format!("{}: nothing stored yet (myle login --interactive).", config.path.display()));
        }
    }
    Ok(())
}

fn resources(out: &Output) {
    let command = |op: &invoke::Op| if op.resource == "me" { "me".to_string() } else { format!("{} {}", op.resource, op.verb) };
    let width = commands::OPS.iter().map(|op| command(op).len()).max().unwrap_or(0);
    let mut text = String::from("Resource commands (myle <resource> <verb> --help):\n");
    let mut last = "";
    for op in commands::OPS {
        if op.resource != last && !last.is_empty() {
            text.push('\n');
        }
        last = op.resource;
        text.push_str(&format!("  {:width$}  {}\n", command(op), op.summary));
    }
    out.text(&text);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_commands_are_well_formed() {
        Cli::command().debug_assert();
    }
}
