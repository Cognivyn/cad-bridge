# Security Policy

## Supported versions

| Version | Supported |
|---|---|
| `main` (0.1.x development) | yes |
| published releases | once released, latest minor |

## Reporting a vulnerability

Please **do not** open a public issue for a memory-safety, denial-of-service or
parsing vulnerability. Report it privately through GitHub's
[Security Advisories](https://github.com/Cognivyn/cad-bridge/security/advisories/new)
for this repository.

Include, when possible:

- the affected crate and version/commit;
- the DWG version (`AC1012` … `AC1032`) and a minimal reproducer or the
  malformed field/offset;
- the observed behaviour (panic, excessive allocation, infinite loop, wrong
  output) and its impact.

We aim to acknowledge reports within 3 business days and to ship a fix or
mitigation within 30 days for confirmed issues.

## Scope

`cad-bridge` parses untrusted binary files. The pure-Rust core is written
without `unsafe` (`#![forbid(unsafe_code)]` in all core crates), uses
bounds-checked readers and caps declared sizes before allocating. Fuzz targets
for Reed–Solomon, both LZ77 variants, the bitstream codecs and the container
live under `fuzz/`.

Out of scope: vulnerabilities in third-party bindings or tools (Node.js,
Python, ezdxf) that are not caused by cad-bridge's own code.
