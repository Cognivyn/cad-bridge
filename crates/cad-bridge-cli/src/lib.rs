// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (C) 2026 Cognivyn Infrasys LLP and contributors
//
// This file is part of cad-bridge (MIT OR Apache-2.0).
// See NOTICE and docs/provenance.md for project provenance.

//! `cad-bridge` command line tool (also installed as `cb`).

use std::path::Path;
use std::process::ExitCode;

use cad_bridge_core::{Document, ObjectKind};
use cad_bridge_dwg::{read_container, Container};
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
           cad-bridge audit <input.dwg> [--json]\n  \
           cad-bridge info <input.dwg> [--json]\n  \
           cad-bridge --version\n\
         \n\
         OUTPUT:\n  \
           --json emits machine-readable UTF-8 JSON on stdout.\n  \
           convert writes ASCII DXF to --dxf (or stdout). With --audit the\n  \
           JSON report goes to stdout when --dxf is given, otherwise to\n  \
           stderr so stdout stays a valid DXF stream.\n\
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
        // Keep stdout a clean DXF stream when the DXF itself goes to stdout.
        if dxf_out.is_some() {
            println!("{}", report_json(&output));
        } else {
            eprintln!("{}", report_json(&output));
        }
    }
    if !output.missing_owner_handles.is_empty() {
        EXIT_AUDIT
    } else {
        EXIT_OK
    }
}

fn cmd_audit(args: &[String]) -> u8 {
    let mut input: Option<&str> = None;
    for arg in args {
        match arg.as_str() {
            // The audit report is JSON by default; --json is accepted so
            // scripts can be explicit.
            "--json" => {}
            other if other.starts_with("--") => {
                eprintln!("error: unknown option '{other}'");
                return EXIT_PARSE;
            }
            other => {
                if input.is_some() {
                    eprintln!("error: unexpected argument '{other}'");
                    return EXIT_PARSE;
                }
                input = Some(other);
            }
        }
    }
    let Some(input) = input else {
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
    let mut input: Option<&str> = None;
    let mut json = false;
    for arg in args {
        match arg.as_str() {
            "--json" => json = true,
            other if other.starts_with("--") => {
                eprintln!("error: unknown option '{other}'");
                return EXIT_PARSE;
            }
            other => {
                if input.is_some() {
                    eprintln!("error: unexpected argument '{other}'");
                    return EXIT_PARSE;
                }
                input = Some(other);
            }
        }
    }
    let Some(input) = input else {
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
    if json {
        return match cad_bridge_dwg::decode(&data) {
            Ok(doc) => {
                println!("{}", info_json(input, &container, &doc));
                EXIT_OK
            }
            Err(e) => {
                eprintln!("error: parse error in {input}: {e}");
                EXIT_PARSE
            }
        };
    }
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
            let (entities, tables, dicts, unknown) = object_counts(&doc);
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

fn object_counts(doc: &Document) -> (usize, usize, usize, usize) {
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
    (entities, tables, dicts, unknown)
}

fn info_json(file: &str, container: &Container, doc: &Document) -> String {
    let (entities, tables, dicts, unknown) = object_counts(doc);
    let mut sections = String::new();
    for (i, sec) in container.sections.values().enumerate() {
        if i > 0 {
            sections.push(',');
        }
        sections.push_str(&format!(
            "{{\"name\":{},\"number\":{},\"address\":{},\"size\":{}}}",
            json_string(&sec.name),
            sec.number,
            sec.address,
            sec.size
        ));
    }
    format!(
        "{{\"file\":{},\"version\":{},\"release\":{},\"sections\":[{}],\"objects\":{{\"total\":{},\"entities\":{},\"tables\":{},\"dictionaries\":{},\"unknown\":{}}}}}",
        json_string(file),
        json_string(container.version.acadver()),
        json_string(container.version.release()),
        sections,
        doc.objects.len(),
        entities,
        tables,
        dicts,
        unknown
    )
}

fn json_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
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

#[cfg(test)]
mod tests {
    use super::*;
    use cad_bridge_core::DwgVersion;
    use std::collections::BTreeMap;

    #[test]
    fn json_string_escapes_controls_and_quotes() {
        assert_eq!(json_string("a\"b\\c\n\t"), "\"a\\\"b\\\\c\\n\\t\"");
        assert_eq!(json_string("\u{1}"), "\"\\u0001\"");
    }

    #[test]
    fn info_json_empty_document() {
        let container = Container {
            version: DwgVersion::R2018,
            sections: BTreeMap::new(),
        };
        let doc = Document::new(DwgVersion::R2018);
        assert_eq!(
            info_json("plan.dwg", &container, &doc),
            "{\"file\":\"plan.dwg\",\"version\":\"AC1032\",\"release\":\"R2018\",\"sections\":[],\"objects\":{\"total\":0,\"entities\":0,\"tables\":0,\"dictionaries\":0,\"unknown\":0}}"
        );
    }
}
