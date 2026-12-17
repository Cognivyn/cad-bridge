// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (C) 2026 Cognivyn Infrasys LLP and contributors
//
// This file is part of cad-bridge (MIT OR Apache-2.0).
// See NOTICE and docs/provenance.md for project provenance.

//! `cad-bridge` command line tool (also installed as `cb`).

use std::path::Path;
use std::process::ExitCode;

use cad_bridge_core::ObjectKind;
use cad_bridge_dwg::read_container;
use cad_bridge_dxf::write_with_audit;

const EXIT_OK: u8 = 0;
const EXIT_PARSE: u8 = 1;
const EXIT_AUDIT: u8 = 2;
const EXIT_IO: u8 = 3;

/// Entry point shared by the `cad-bridge` and `cb` binaries.
pub fn run() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() || args[0] == "--help" || args[0] == "-h" {
        print_help();
        return ExitCode::from(EXIT_OK);
    }
    if args[0] == "--version" || args[0] == "-V" {
        println!("cad-bridge {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::from(EXIT_OK);
    }
    let code = match args[0].as_str() {
        "convert" => cmd_convert(&args[1..]),
        "audit" => cmd_audit(&args[1..]),
        "info" => cmd_info(&args[1..]),
        other => {
            eprintln!("error: unknown command '{other}'");
            print_help();
            EXIT_PARSE
        }
    };
    ExitCode::from(code)
}

fn print_help() {
    println!(
        "cad-bridge {} — pure-Rust DWG to DXF converter\n\
         \n\
         USAGE:\n  \
           cad-bridge convert <input.dwg> [--dxf <out.dxf>] [--audit]\n  \
           cad-bridge audit <input.dwg>\n  \
           cad-bridge info <input.dwg>\n  \
           cad-bridge --version\n\
         \n\
         EXIT CODES:\n  \
           0 success  1 parse error  2 audit failure  3 I/O error",
        env!("CARGO_PKG_VERSION")
    );
}

fn cmd_convert(args: &[String]) -> u8 {
    let mut input: Option<String> = None;
    let mut dxf_out: Option<String> = None;
    let mut audit = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--dxf" => {
                i += 1;
                match args.get(i) {
                    Some(v) => dxf_out = Some(v.clone()),
                    None => {
                        eprintln!("error: --dxf requires a path");
                        return EXIT_PARSE;
                    }
                }
            }
            "--audit" => audit = true,
            "--pdf" => {
                eprintln!("error: Unsupported: PDF plotting is out of scope for v1.0");
                return EXIT_PARSE;
            }
            other if other.starts_with("--") => {
                eprintln!("error: unknown option '{other}'");
                return EXIT_PARSE;
            }
            other => {
                if input.is_none() {
                    input = Some(other.to_string());
                } else {
                    eprintln!("error: unexpected argument '{other}'");
                    return EXIT_PARSE;
                }
            }
        }
        i += 1;
    }
    let Some(input) = input else {
        eprintln!("error: convert requires <input.dwg>");
        return EXIT_PARSE;
    };
    let data = match std::fs::read(&input) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("error: cannot read {input}: {e}");
            return EXIT_IO;
        }
    };
    let doc = match cad_bridge_dwg::decode(&data) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("error: parse error in {input}: {e}");
            return EXIT_PARSE;
        }
    };
    let output = match write_with_audit(&doc) {
        Ok(o) => o,
        Err(e) => {
            eprintln!("error: DXF write failed: {e}");
            return EXIT_PARSE;
        }
    };
    match &dxf_out {
        Some(path) => {
            if let Err(e) = std::fs::write(path, &output.bytes) {
                eprintln!("error: cannot write {path}: {e}");
                return EXIT_IO;
            }
        }
        None => {
            // No --dxf: write to stdout.
            use std::io::Write;
            if let Err(e) = std::io::stdout().write_all(&output.bytes) {
                eprintln!("error: cannot write stdout: {e}");
                return EXIT_IO;
            }
        }
    }
    if audit {
        println!("{}", report_json(&output));
    }
    if !output.missing_owner_handles.is_empty() {
        EXIT_AUDIT
    } else {
        EXIT_OK
    }
}

fn cmd_audit(args: &[String]) -> u8 {
    let Some(input) = args.first() else {
        eprintln!("error: audit requires <input.dwg>");
        return EXIT_PARSE;
    };
    let data = match std::fs::read(input) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("error: cannot read {input}: {e}");
            return EXIT_IO;
        }
    };
    let doc = match cad_bridge_dwg::decode(&data) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("error: parse error in {input}: {e}");
            return EXIT_PARSE;
        }
    };
    let output = match write_with_audit(&doc) {
        Ok(o) => o,
        Err(e) => {
            eprintln!("error: audit failed: {e}");
            return EXIT_PARSE;
        }
    };
    println!("{}", report_json(&output));
    if output.missing_owner_handles.is_empty() {
        EXIT_OK
    } else {
        EXIT_AUDIT
    }
}

fn cmd_info(args: &[String]) -> u8 {
    let Some(input) = args.first() else {
        eprintln!("error: info requires <input.dwg>");
        return EXIT_PARSE;
    };
    let data = match std::fs::read(input) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("error: cannot read {input}: {e}");
            return EXIT_IO;
        }
    };
    let container = match read_container(&data) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("error: parse error in {input}: {e}");
            return EXIT_PARSE;
        }
    };
    println!("file: {}", Path::new(input).display());
    println!("version: {}", container.version);
    println!("sections: {}", container.sections.len());
    for sec in container.sections.values() {
        println!(
            "  {:<22} #{:<3} @{:#08x} size {}",
            sec.name, sec.number, sec.address, sec.size
        );
    }
    match cad_bridge_dwg::decode(&data) {
        Ok(doc) => {
            let mut entities = 0usize;
            let mut tables = 0usize;
            let mut dicts = 0usize;
            let mut unknown = 0usize;
            for o in &doc.objects {
                match &o.kind {
                    ObjectKind::Entity(_) => entities += 1,
                    ObjectKind::Dictionary(_) => dicts += 1,
                    ObjectKind::Layer(_)
                    | ObjectKind::Ltype(_)
                    | ObjectKind::Style(_)
                    | ObjectKind::BlockHeader(_) => tables += 1,
                    ObjectKind::Unknown { .. } => unknown += 1,
                }
            }
            println!("objects: {}", doc.objects.len());
            println!(
                "  entities={entities} tables={tables} dictionaries={dicts} unknown={unknown}"
            );
            EXIT_OK
        }
        Err(e) => {
            eprintln!("error: parse error in {input}: {e}");
            EXIT_PARSE
        }
    }
}

fn report_json(output: &cad_bridge_dxf::DxfOutput) -> String {
    let r = &output.brmr;
    let missing: Vec<String> = output
        .missing_owner_handles
        .iter()
        .map(|h| format!("\"{h:X}\""))
        .collect();
    format!(
        "{{\"scanned\":{},\"repaired\":{},\"abstained_ambiguous\":{},\"abstained_no_parent\":{},\"missing_owner_handles\":[{}]}}",
        r.scanned,
        r.repaired,
        r.abstained_ambiguous,
        r.abstained_no_parent,
        missing.join(",")
    )
}
