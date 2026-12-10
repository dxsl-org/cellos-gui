// SPDX-License-Identifier: MIT OR Apache-2.0
//! `lipos-compiler [--emit rust] <file.lps> [-o <out.rs>]`
//!
//! Prints (or writes) the builder code a `.lps` file compiles to. The output is
//! ordinary Rust: commit it and delete the `.lps` file to eject from the DSL.

use std::{env, fs, process};

const USAGE: &str = "usage: lipos-compiler [--emit rust] <file.lps> [-o <out.rs>]";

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
    let src =
        fs::read_to_string(&path).unwrap_or_else(|e| fail(&format!("error reading {path}: {e}")));
    let options = lipos_compiler::Options::file(&path);
    let rust = match lipos_compiler::compile(&src, &options) {
        Ok(out) => out.rust,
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
