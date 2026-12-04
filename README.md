# hash

![hash: byte-level identity. A painterly dashboard showing a survey manifest from vacuum being passed through a precise SHA-256 kernel, producing a complete hash manifest with hex identifiers per file. A yesterday/today comparison panel shows four files with identical hashes (cyan checks) and one file (portfolio_2024Q4.xlsx) with a different hash today (red X) and a byte change detected callout. A WHAT HASH WILL NOT DO panel mirrors vacuum's read-only stance. An evidence-tag printer on the desk has just printed an adhesive label with a content-addressed hash.](docs/images/hash.webp)

> *If the bytes change, the name changes. If not, not.*

<div align="center">

[![CI](https://github.com/cmdrvl/hash/actions/workflows/ci.yml/badge.svg)](https://github.com/cmdrvl/hash/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](https://opensource.org/licenses/MIT)
[![GitHub release](https://img.shields.io/github/v/release/cmdrvl/hash)](https://github.com/cmdrvl/hash/releases)

**Prove what's inside every file — byte-level identity for every artifact in a manifest.**

```bash
brew install cmdrvl/tap/cmdrvl-hash
```

</div>

> **Try hashbytes (`hash`) offline in your browser:** Walk through the interactive 4-step demo and copy-ready Claude Artifact prompt (backed by [`@cmdrvl/web`](https://github.com/cmdrvl/web) WASM) at **[cmdrvl.com/tools/hash/](https://cmdrvl.com/tools/hash/)** (zero uploads, works offline) · Browse all 17 interactive CLI demos at **[cmdrvl.com/tools/](https://cmdrvl.com/tools/)**.

---

You have a manifest of files. You know they exist. But if someone asks "has this file changed since Tuesday?" — timestamps lie, filenames are meaningless, and `ls -la` proves nothing. You need byte-level proof.

**hash reads each file through a 64 KB streaming buffer and adds its cryptographic identity — SHA-256 or BLAKE3 — to every record in the manifest.** Parallel by default, constant memory, deterministic output order regardless of how many workers are running. Same files in, same hashes out.

The repo/tool identity is `hash`, but the executable is `hashbytes`. Use `hashbytes` in shell commands; protocol identifiers such as `hash.v0` and `tool_versions.hash` stay unchanged.

### What makes this different

- **Constant memory** — 64 KB buffer per worker. A 100 GB file uses the same RAM as a 1 KB file.
- **Parallel with deterministic ordering** — `--jobs N` workers hash simultaneously, but output order always matches input order. No surprises.
- **Two algorithms** — SHA-256 (the default, universally accepted) or BLAKE3 (`--algorithm blake3`, faster on large files).
- **Pipeline native** — reads `vacuum` JSONL, emits enriched JSONL for `fingerprint` and `lock`.

---

## Quick Example

```bash
$ vacuum /data/dec | hashbytes
```

```jsonl
{"version":"hash.v0","path":"/data/dec/model.xlsx","relative_path":"model.xlsx","root":"/data/dec","size":2481920,"mtime":"2025-12-31T12:00:00.000Z","extension":".xlsx","mime_guess":"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet","bytes_hash":"sha256:e3b0c44298fc1c149afbf4c8996fb924","hash_algorithm":"sha256","tool_versions":{"vacuum":"0.1.0","hash":"0.1.0"}}
{"version":"hash.v0","path":"/data/dec/tape.csv","relative_path":"tape.csv","root":"/data/dec","size":847201,"mtime":"2025-12-15T08:30:00.000Z","extension":".csv","mime_guess":"text/csv","bytes_hash":"sha256:7d865e959b2466918c9863afca942d0f","hash_algorithm":"sha256","tool_versions":{"vacuum":"0.1.0","hash":"0.1.0"}}
```

Two files hashed — SHA-256 by default, tool versions accumulated, ready for `fingerprint` or `lock`.

```bash
# Use BLAKE3 for faster hashing:
$ vacuum /data/dec | hashbytes --algorithm blake3

# Sequential processing (deterministic debugging):
$ vacuum /data/dec | hashbytes --jobs 1

# Full pipeline into lockfile:
$ vacuum /data/dec | hashbytes | lock --dataset-id "dec" > dec.lock.json

# With fingerprinting:
$ vacuum /data/models | hashbytes | fingerprint --fp argus-model.v1 \
    | lock --dataset-id "models" > models.lock.json
```

---

## Where hash Fits

`hash` is the repo/tool name, and `hashbytes` is the executable you invoke. It is the **second tool** in the stream pipeline — it establishes byte identity.

```
vacuum  →  hash  →  fingerprint  →  lock  →  pack
(scan)    (hash)    (template)     (pin)    (seal)
```

Each tool reads JSONL from stdin and emits enriched JSONL to stdout. `hash` receives records from `vacuum` and adds `bytes_hash` — the cryptographic content identity that downstream tools depend on.

Hash preserves the exact value of JSON numbers without routing them through
`f64`: ordinary values use the released presentation (`1.50` becomes `1.5`,
`1e2` becomes `100.0`, and `-0` becomes `-0.0`), while values that the released
renderer would round are emitted exactly. JSON strings and keys use the released
JSON renderer, object keys are emitted in deterministic lexical order, and
duplicate keys use the JSON/serde last-wins rule at every nesting level. The
managed fields (`version`, `bytes_hash`, `hash_algorithm`, and
`tool_versions.hash`) are replaced with the canonical hash values. The
file-content hash itself is computed from the file bytes and is unchanged by
JSON rendering.

---

## What hash Is Not

`hash` does not replace other pipeline tools.

| If you need... | Use |
|----------------|-----|
| Enumerate files in a directory | [`vacuum`](https://github.com/cmdrvl/vacuum) |
| Match files against template definitions | [`fingerprint`](https://github.com/cmdrvl/fingerprint) |
| Pin artifacts into a self-hashed lockfile | [`lock`](https://github.com/cmdrvl/lock) |
| Check structural comparability of CSVs | [`shape`](https://github.com/cmdrvl/shape) |
| Explain numeric changes between CSVs | [`rvl`](https://github.com/cmdrvl/rvl) |
| Bundle into immutable evidence packs | [`pack`](https://github.com/cmdrvl/pack) |

`hash` only answers: **what is the exact byte identity of each artifact?**

---

## The Three Outcomes

`hash` emits exactly one domain outcome.

### 1. ALL_HASHED (exit `0`)

Every input record was successfully hashed. No skipped records in the output.

```bash
$ vacuum /data/dec | hashbytes
# exit 0 — all files hashed
```

### 2. PARTIAL (exit `1`)

At least one record has `_skipped: true` — either passed through from upstream or newly skipped because `hash` couldn't read the file. Remaining records are hashed normally. The output is valid but incomplete.

```bash
$ vacuum /data/dec | hashbytes
# exit 1 — some files couldn't be hashed
# check: jq 'select(._skipped == true)' to see which
```

### 3. REFUSAL (exit `2`)

Input stream is invalid — not valid JSONL, missing required fields, or I/O error on stdin/stdout.

```json
{
  "version": "hash.v0",
  "outcome": "REFUSAL",
  "refusal": {
    "code": "E_BAD_INPUT",
    "message": "Input is not valid JSONL or missing required fields",
    "detail": { "line": 3, "error": "expected value at line 1 column 1" },
    "next_command": "vacuum <ROOT> | hashbytes"
  }
}
```

---

## How hash Compares

| Capability | hash | `shasum` / `sha256sum` | `b3sum` | Custom script |
|------------|------|------------------------|---------|---------------|
| Streaming JSONL pipeline | Yes | No | No | You write it |
| Parallel with deterministic order | Yes | No | Yes | You write it |
| SHA-256 + BLAKE3 in one tool | Yes | SHA only | BLAKE3 only | You write it |
| Skipped file tracking | Yes (with warnings) | Fails | Fails | You write it |
| Upstream field passthrough | Yes | No | No | You write it |
| Tool version accumulation | Yes | No | No | No |
| Audit trail (witness ledger) | Yes | No | No | No |
| Constant memory (streaming) | Yes | Yes | Yes | Depends |

**When to use hash:**
- Middle of the epistemic pipeline — add byte identity between `vacuum` and `lock`
- Deduplication and caching — detect identical files by hash
- Integrity verification — prove file contents haven't changed

**When hash might not be ideal:**
- You just need a quick hash of one file — use `shasum` or `b3sum` directly
- You need content-aware hashing (e.g., ignoring whitespace) — use `fingerprint` content hashes
- You need hash trees or verified streaming — deferred in v0

---

## Installation

### Homebrew (Recommended)

```bash
brew install cmdrvl/tap/cmdrvl-hash
hashbytes --version
```

### From Source

```bash
cargo build --release
./target/release/hashbytes --help
```

---

## CLI Reference

```bash
hashbytes [<INPUT>] [OPTIONS]
hashbytes --robot-triage
hashbytes capabilities --json
hashbytes robot-docs guide
hashbytes witness <query|last|count> [OPTIONS]
hashbytes doctor health [--json]
hashbytes doctor capabilities --json
hashbytes doctor robot-docs
hashbytes doctor --robot-triage
```

### Arguments

- `[INPUT]`: JSONL manifest file. Defaults to stdin.

### Options

| Flag | Type | Default | Description |
|------|------|---------|-------------|
| `--json` | flag | `false` | Accepted as structured-output intent; normal stdout is already JSONL |
| `--robot-triage` | flag | `false` | Emit one read-only machine-readable health, capability, and recommendation report |
| `--algorithm <ALG>` | string | `sha256` | Hash algorithm: `sha256` or `blake3` (case-insensitive) |
| `--jobs <N>` | integer | CPU count | Parallel workers; `--jobs 1` for sequential |
| `--no-witness` | flag | `false` | Suppress witness ledger recording |
| `--describe` | flag | `false` | Print compiled `operator.json` to stdout, exit `0` |
| `--schema` | flag | `false` | Print JSON Schema to stdout, exit `0` |
| `--progress` | flag | `false` | Emit structured progress JSONL to stderr |
| `--version` | flag | `false` | Print `hashbytes <semver>` to stdout, exit `0` |

### Doctor

Top-level agent discovery surfaces return before the hashing workflow, so they do
not read stdin, open input manifests, hash artifact bytes, or append witness
records.

```bash
hashbytes --robot-triage
hashbytes capabilities --json
hashbytes robot-docs guide
```

`hashbytes doctor` is a read-only diagnostic surface for agents and release
automation. It returns before the hashing workflow, so it does not read stdin,
open input manifests, hash artifact bytes, create witness directories, or append
witness records.

```bash
hashbytes doctor health --json
hashbytes doctor capabilities --json
hashbytes doctor robot-docs
hashbytes doctor --robot-triage
```

`doctor --fix` is intentionally unavailable in this release. It exits `2` and
prints safe read-only alternatives instead of falling through to generic parser
help. Repair mode is deferred until hash-specific detector, backup, inverse, and
fixture coverage exists.

### Exit Codes

| Code | Meaning |
|------|---------|
| `0` | ALL_HASHED (every record hashed successfully) |
| `1` | PARTIAL (some records skipped) |
| `2` | REFUSAL or CLI error |

### Streams

- `stdout`: enriched JSONL records (one per input record)
- `stderr`: progress diagnostics (with `--progress`) or warnings

---

## Input / Output Contract

### Input

JSONL records from `vacuum` (or any tool producing `vacuum.v0` records). Required fields:

- `path` — absolute file path (used to open and read the file)
- `version` — upstream record version

### Output Record

Each input record is enriched with hash fields:

```json
{
  "version": "hash.v0",
  "path": "/data/dec/tape.csv",
  "relative_path": "tape.csv",
  "root": "/data/dec",
  "size": 847201,
  "mtime": "2025-12-15T08:30:00.000Z",
  "extension": ".csv",
  "mime_guess": "text/csv",
  "bytes_hash": "sha256:7d865e959b2466918c9863afca942d0fb7903eb3",
  "hash_algorithm": "sha256",
  "tool_versions": { "vacuum": "0.1.0", "hash": "0.1.0" }
}
```

| Added Field | Type | Description |
|-------------|------|-------------|
| `bytes_hash` | string | `<algorithm>:<lowercase-hex>` (null if `_skipped`) |
| `hash_algorithm` | string | `"sha256"` or `"blake3"` (null if `_skipped`) |

All upstream fields are passed through. `version` is updated to `"hash.v0"`. `tool_versions` is merged with `hash` added.

### Hash Formats

- **SHA-256**: `sha256:e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` (64 hex chars)
- **BLAKE3**: `blake3:af1349b9f5f9a1a6a0404dea36dcc9499bcb25c9adc112b7cc9a93cae41f3262` (64 hex chars)

### Skipped Record Handling

- **Upstream `_skipped`**: Passed through unchanged — hash does NOT attempt to hash, does NOT modify `_warnings`, DOES update `version` and `tool_versions`
- **New skip**: If hash can't read a file, it marks `_skipped: true` and appends a warning:

```json
{
  "_skipped": true,
  "_warnings": [
    { "tool": "hash", "code": "E_FILE_READ", "message": "Cannot read file", "detail": { "path": "/data/dec/locked.xlsx", "error": "Permission denied" } }
  ]
}
```

---

## Refusal Codes

| Code | Trigger | Next Step |
|------|---------|-----------|
| `E_BAD_INPUT` | Not valid JSONL or missing required fields | Check upstream output (run `vacuum` first) |
| `E_IO` | Cannot read input/output stream | Check stdin/stdout and filesystem |

---

## Troubleshooting

### "E_BAD_INPUT" — invalid input

You're piping something that isn't valid JSONL. Most common cause: piping raw file paths instead of vacuum output.

```bash
# Wrong:
echo "/data/tape.csv" | hashbytes

# Right:
vacuum /data | hashbytes
```

### Some files show `_skipped: true`

hash couldn't read the file (permission denied, file deleted between vacuum and hash). Check the `_warnings` array:

```bash
vacuum /data | hashbytes | jq 'select(._skipped == true) | {path, _warnings}'
```

### Different hashes with `--jobs 1` vs `--jobs 4`

This should not happen — hash guarantees deterministic output order regardless of parallelism. If you see different hashes, the files may have changed between runs.

### BLAKE3 vs SHA-256 — which to use?

SHA-256 is the default and most widely verified. BLAKE3 is faster (especially on large files) but produces different hashes. Choose one and stick with it — `lock` records `hash_algorithm` so downstream tools know which was used.

### hash seems slow on many small files

Parallel workers have overhead per file. For many small files, try `--jobs 1` to reduce scheduling overhead. For large files, more `--jobs` helps.

---

## Limitations

| Limitation | Detail |
|------------|--------|
| **Whole-file hashing only** | No range hashing or content-aware hashing — use `fingerprint` content hashes for that |
| **No hash trees** | No Merkle tree or `bao` verified streaming — deferred in v0 |
| **No XXH3** | Non-cryptographic fast hashing not available — deferred in v0 |
| **In-memory record buffering** | Output ordering requires buffering; not true streaming for very large manifests |
| **No hash verification** | hash computes hashes — it doesn't verify stored hashes against current files |
| **No dedup output** | hash reports hashes but doesn't flag duplicates — do that downstream |

---

## FAQ

### Why not just use `shasum`?

`shasum` produces unstructured text (`hash  filename`). hash produces structured JSONL that preserves all upstream fields, accumulates tool versions, tracks skipped files, and pipes directly into `fingerprint` and `lock`. It's also parallel by default.

### Why is SHA-256 the default instead of BLAKE3?

SHA-256 is ubiquitous — auditors, compliance teams, and most tooling expect it. BLAKE3 is available via `--algorithm blake3` when speed matters more than compatibility.

### Does hash read entire files into memory?

No. hash uses a 64 KB streaming buffer — memory usage is constant regardless of file size. A 100 GB file uses the same memory as a 1 KB file.

### Why does output order match input order with parallel jobs?

Determinism. Each record gets a sequence number. Workers hash in parallel, but the output thread reorders results by sequence number before emitting. Same input always produces the same output.

### Can I hash files without vacuum?

Yes — any JSONL with a `path` field works. But vacuum provides the standard record format that downstream tools expect.

### What happens to upstream `_skipped` records?

hash passes them through without attempting to hash. It updates `version` to `hash.v0` and merges `tool_versions`, but leaves `_skipped`, `_warnings`, and other fields untouched.

### Is the empty file hash stable?

Yes. SHA-256 of zero bytes is always `sha256:e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855`. BLAKE3 of zero bytes is always `blake3:af1349b9f5f9a1a6a0404dea36dcc9499bcb25c9adc112b7cc9a93cae41f3262`.

---

## Agent / CI Integration

For the full toolchain guide, see the [Agent Operator Guide](https://github.com/cmdrvl/.github/blob/main/profile/AGENT_PROMPT.md).

### Self-describing contract

```bash
$ hashbytes --describe | jq '.exit_codes'
{
  "0": { "meaning": "ALL_HASHED" },
  "1": { "meaning": "PARTIAL" },
  "2": { "meaning": "REFUSAL" }
}

$ hashbytes --describe | jq '.pipeline'
{
  "upstream": ["vacuum"],
  "downstream": ["fingerprint", "lock", "pack"]
}

$ hashbytes capabilities --json | jq '.doctor.fix_mode'
{
  "available": false,
  "fixers": []
}

$ hashbytes --robot-triage | jq '.recommended_next_commands[0]'
"hashbytes --robot-triage"
```

### Agent workflow

```bash
# 1. Hash all artifacts
vacuum /data/dec | hashbytes > hashed.jsonl

case $? in
  0) echo "all hashed" ;;
  1) echo "partial — some files couldn't be hashed"
     jq -s '[.[] | select(._skipped == true)] | length' hashed.jsonl ;;
  2) echo "refusal"
     cat hashed.jsonl | jq '.refusal.code'
     exit 1 ;;
esac

# 2. Continue pipeline
cat hashed.jsonl | lock --dataset-id "dec" > dec.lock.json
```

### What makes this agent-friendly

- **Exit codes** — `0`/`1`/`2` map to complete/partial/error branching
- **Structured JSONL only** — stdout is always machine-readable
- **`--json`** — accepted on the main workflow because stdout is already machine-readable JSONL
- **`--robot-triage` / `capabilities --json` / `robot-docs guide`** — expose agent discovery without touching input data
- **`--describe`** — prints `operator.json` so an agent discovers the tool without reading docs
- **`--schema`** — prints the record JSON schema for programmatic validation
- **`doctor`** — reports binary health, capabilities, and triage data without touching input data
- **Deterministic** — same input always produces the same output, enabling reliable caching

---

<details>
<summary><strong>Witness Subcommands</strong></summary>

`hash` records every run to an ambient witness ledger. You can query this ledger:

```bash
# Query by date range or outcome
hashbytes witness query --tool hash --since 2026-01-01 --outcome ALL_HASHED --json

# Get the most recent run
hashbytes witness last --json

# Count runs matching a filter
hashbytes witness count --since 2026-02-01
```

### Subcommand Reference

```bash
hashbytes witness query [--tool <name>] [--since <iso8601>] [--until <iso8601>] \
  [--outcome <ALL_HASHED|PARTIAL|REFUSAL>] [--input-hash <substring>] \
  [--limit <n>] [--json]

hashbytes witness last [--json]

hashbytes witness count [--tool <name>] [--since <iso8601>] [--until <iso8601>] \
  [--outcome <ALL_HASHED|PARTIAL|REFUSAL>] [--input-hash <substring>] [--json]
```

### Exit Codes (witness subcommands)

| Code | Meaning |
|------|---------|
| `0` | Successful read-only query, including no matches or an empty ledger |
| `2` | CLI parse error or witness internal error |

### Ledger Location

- Default: `~/.cmdrvl/state/witness/witness.jsonl`
- Migration: if `~/.epistemic/witness.jsonl` exists and no override is set, `hash` copies it to the canonical `~/.cmdrvl` ledger and records migration/deprecation JSONL under `~/.cmdrvl/migrations/` and `~/.cmdrvl/notices/`
- Override: set `EPISTEMIC_WITNESS` environment variable for an explicit operator-selected ledger
- Malformed ledger lines are skipped; valid lines continue to be processed.

</details>

---

## Spec and Development

The full specification is [`docs/PLAN.md`](./docs/PLAN.md). This README covers intended v0 behavior; the spec adds implementation details, edge-case definitions, and testing requirements.

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

---

## Part of the CMD+RVL Open-Source Suite

- **Interactive offline demo & Claude Artifact prompt: [cmdrvl.com/tools/hash/](https://cmdrvl.com/tools/hash/)**
- **`vacuum`** ([simulator](https://cmdrvl.com/tools/vacuum/) · [GitHub](https://github.com/cmdrvl/vacuum)) — survey local directories into a deterministic sorted JSONL manifest
- **`fingerprint`** ([demo](https://cmdrvl.com/tools/fingerprint/) · [GitHub](https://github.com/cmdrvl/fingerprint)) — classify incoming files deterministically against versioned structural templates
- **`lock`** ([demo](https://cmdrvl.com/tools/lock/) · [GitHub](https://github.com/cmdrvl/lock)) — pin artifact hashes, fingerprints, and tool versions into a self-hashed lockfile
- **`pack`** ([demo](https://cmdrvl.com/tools/pack/) · [GitHub](https://github.com/cmdrvl/pack)) — seal locks, reports, and profiles into an offline-verifiable evidence pack
- **`verify`** ([demo](https://cmdrvl.com/tools/verify/) · [GitHub](https://github.com/cmdrvl/verify)) — evaluate declared constraints and ground quotes against pinned sources

**Pairing with hosted data & MCPs:** `hashbytes` verifies local bytes offline. When inputs originate from warehouse tables or external feeds, pair it with [**Evidence MCP**](https://cmdrvl.com/tools/evidence/) (keyed landed-object SHA-256 ingestion receipts) to connect local hashes back to the upstream publisher.

Browse all 17 interactive CLI demos at **[cmdrvl.com/tools/](https://cmdrvl.com/tools/)**, embed browser verification with **[`@cmdrvl/web`](https://github.com/cmdrvl/web)**, or inspect the full open-source suite at **[github.com/cmdrvl](https://github.com/cmdrvl)**.

---

*`hash` is part of the open-source toolchain from [CMD+RVL](https://cmdrvl.com) ([CLI demos](https://cmdrvl.com/tools/) · [MCP servers](https://cmdrvl.com/mcp-servers/) · [workshops & engagements](https://cmdrvl.com/packages/)). MIT-licensed. Contributions welcome from any practice or stack.*
