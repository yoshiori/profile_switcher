// Copyright (c) 2025 Yoshiori Shoji
//
// This software is released under the MIT License.
// https://opensource.org/licenses/MIT

use anyhow::{Context, Result};
use clap::Parser;
use std::fs;
use std::process::Command;

mod profile_selector;
use profile_selector::{parse_config, resolve_launch_command, Config};

mod target_url;
use target_url::normalize_target;

mod config_handler;
use config_handler::{determine_config_file_path, create_default_config_if_possible, print_config_not_found_error_and_example};

#[derive(Parser, Debug)]
#[clap(author, version, about, long_about = None)]
struct Args {
    /// URL to open
    url: String,
}

fn main() -> Result<()> {
    let args = Args::parse();

    let config_path = match determine_config_file_path() {
        Ok(path) => path,
        Err(tried_paths) => {
            match create_default_config_if_possible() {
                Some(created_path) => created_path,
                None => {
                    print_config_not_found_error_and_example(&tried_paths);
                    return Err(anyhow::anyhow!("Configuration file not found and could not be created. Please check permissions or create the file manually."));
                }
            }
        }
    };

    println!("Using config file: {:?}", config_path);

    let config_str = fs::read_to_string(&config_path)
        .with_context(|| format!("Failed to read config file from {:?}", config_path))?;
    let config: Config = parse_config(&config_str)?;

    let target_url = normalize_target(&args.url)?;
    let launch = resolve_launch_command(&config, &target_url)?;

    let mut command = Command::new(&launch.program);
    command.args(&launch.args);

    match command.spawn() {
        Ok(child) => {
            std::mem::forget(child);
        }
        Err(e) => {
            eprintln!("Failed to launch browser '{}': {}", launch.program, e);
            eprintln!("Please ensure the browser is installed and accessible.");
            eprintln!(
                "You can specify the browser path in config.toml using the 'chrome_path' key."
            );
            return Err(e.into());
        }
    }

    Ok(())
}
