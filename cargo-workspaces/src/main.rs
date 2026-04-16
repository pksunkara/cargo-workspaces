mod changed;
mod create;
mod exec;
mod init;
mod list;
mod plan;
mod publish;
mod rename;
mod version;

mod utils;

use cargo_metadata::{CargoOpt, MetadataCommand};
use clap::Parser;
use oclif::finish;
use semver::VersionReq;
use serde_json::Value;

#[derive(Debug, Parser)]
enum Subcommand {
    // TODO: add
    List(list::List),
    Changed(changed::Changed),
    Version(version::Version),
    Publish(publish::Publish),
    Exec(exec::Exec),
    Create(create::Create),
    Rename(rename::Rename),
    Init(init::Init),
    Plan(plan::Plan),
}

#[derive(Debug, Parser)]
#[clap(
    version,
    replace("la", &["list", "-a"]),
    replace("ll", &["list", "-l"])
)]
struct Opt {
    /// Path to workspace Cargo.toml
    #[clap(long, value_name = "path")]
    manifest_path: Option<String>,

    /// Verbose mode
    #[clap(short)]
    verbose: bool,

    #[clap(subcommand)]
    subcommand: Subcommand,
}

#[derive(Debug, Parser)]
#[clap(name = "cargo-workspaces", bin_name = "cargo", version)]
enum Cargo {
    #[clap(alias = "ws")]
    Workspaces(Opt),
}

fn main() {
    set_handlers();

    let Cargo::Workspaces(opt) = Cargo::parse();

    if opt.verbose {
        utils::set_debug();
    }

    let result = if let Subcommand::Init(ref init) = opt.subcommand {
        init.run()
    } else {
        let mut cmd = MetadataCommand::new();

        cmd.features(CargoOpt::AllFeatures);
        cmd.no_deps();

        if let Some(path) = opt.manifest_path {
            cmd.manifest_path(path);
        }

        let metadata = exec_metadata_with_sanitized_reqs(&cmd);

        match opt.subcommand {
            Subcommand::List(x) => x.run(metadata),
            Subcommand::Changed(x) => x.run(metadata),
            Subcommand::Version(x) => x.run(metadata),
            Subcommand::Publish(x) => x.run(metadata),
            Subcommand::Exec(x) => x.run(metadata),
            Subcommand::Create(x) => x.run(metadata),
            Subcommand::Rename(x) => x.run(metadata),
            Subcommand::Plan(x) => x.run(metadata),
            _ => unreachable!(),
        }
    };

    finish(result)
}

fn exec_metadata_with_sanitized_reqs(cmd: &MetadataCommand) -> cargo_metadata::Metadata {
    match cmd.exec() {
        Ok(metadata) => metadata,
        Err(err) => {
            // Older cargo-workspaces + semver can fail to deserialize some prerelease
            // dependency requirements from `cargo metadata`. When that happens, sanitize
            // only the invalid req strings and retry parse.
            if !format!("{}", err).contains("the given version requirement is invalid") {
                panic!("{}", err);
            }

            let output = cmd.cargo_command().output().unwrap();
            let stdout = std::str::from_utf8(&output.stdout).unwrap();
            let json_line = stdout
                .lines()
                .find(|line| line.starts_with('{'))
                .unwrap();

            let mut root: Value = serde_json::from_str(json_line).unwrap();
            sanitize_invalid_dependency_reqs(&mut root);

            let sanitized = serde_json::to_string(&root).unwrap();
            MetadataCommand::parse(sanitized).unwrap()
        }
    }
}

fn sanitize_invalid_dependency_reqs(root: &mut Value) {
    let Some(packages) = root.get_mut("packages").and_then(Value::as_array_mut) else {
        return;
    };

    for package in packages {
        let Some(dependencies) = package.get_mut("dependencies").and_then(Value::as_array_mut)
        else {
            continue;
        };

        for dep in dependencies {
            let Some(req) = dep.get("req").and_then(Value::as_str) else {
                continue;
            };

            if VersionReq::parse(req).is_err() {
                dep["req"] = Value::String("*".to_string());
            }
        }
    }
}

fn set_handlers() {
    // https://github.com/console-rs/dialoguer/issues/77
    ctrlc::set_handler(move || {
        let term = dialoguer::console::Term::stdout();
        let _ = term.show_cursor();
        // Mimic normal `Ctrl-C` exit code.
        std::process::exit(130);
    })
    .expect("Error setting Ctrl-C handler");
}
