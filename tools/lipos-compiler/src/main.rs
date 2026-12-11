// SPDX-License-Identifier: MIT OR Apache-2.0
//! `lipos-compiler [--emit rust] <file.lipos> [-o <out.rs>]`
//!
//! Prints (or writes) the builder code a `.lipos` file compiles to; files it
//! imports (inside the current directory) are checked with it. The output is
//! ordinary Rust: commit it and delete the `.lipos` file to eject from the DSL.

use std::{env, fs, process};

const USAGE: &str = "usage: lipos-compiler [--emit rust] <file.lipos> [-o <out.rs>]";

fn fail(msg: &str) -> ! {
    eprintln!("{msg}");
    process::exit(1);
}

fn main() {
    let mut input = None;
    let mut output = None;
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--emit" => match args.next().as_deref() {
                Some("rust") => {}
                Some(other) => fail(&format!(
                    "unsupported --emit target '{other}' (only 'rust')"
                )),
                None => fail(USAGE),
            },
            "-o" => output = Some(args.next().unwrap_or_else(|| fail(USAGE))),
            "-h" | "--help" => {
                println!("{USAGE}");
                return;
            }
            _ if input.is_none() && !arg.starts_with('-') => input = Some(arg),
            _ => fail(USAGE),
        }
    }
    let path = input.unwrap_or_else(|| fail(USAGE));
    // Imports resolve inside the current directory, as inside a crate.
    let root = env::current_dir().unwrap_or_else(|e| fail(&format!("no current directory: {e}")));
    let file = root.join(&path);
    let rust = match lipos_compiler::compile_files(&root, std::slice::from_ref(&file)) {
        Ok(out) => out
            .into_iter()
            .find(|c| c.path == file)
            .map(|c| c.rust)
            .unwrap_or_default(),
        Err(diags) => {
            for d in &diags {
                eprintln!("{d}\n");
            }
            fail(&format!("{path}: {} error(s)", diags.len()))
        }
    };
    match output {
        Some(out) => {
            fs::write(&out, rust).unwrap_or_else(|e| fail(&format!("error writing {out}: {e}")))
        }
        None => print!("{rust}"),
    }
}
