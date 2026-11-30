# DuckShop Scale

A deterministic generator for a SQLBuild project the size of a large production one, which runs on
DuckDB with no credentials. It takes the business, source systems and table shapes of
[DuckShop 10K](../duckshop-10k/README.md) and writes a smaller selection of them as DuckDB SQL, so a
local build runs end to end, with orchestration like a production nightly group. Every name and value
is invented.

It is for two things: serving the web UI on a big project with a live group run, and the UI's scale
checks (long tasks and frames during a live group run, never wall time).

Only the generator, its tests and `checksum.txt` are committed. The generated project is written to
a directory you choose.

## Usage

```bash
python benchmarks/duckshop-scale/generate.py --out /path/to/duckshop-scale     # write the project
python benchmarks/duckshop-scale/generate.py --verify /path/to/duckshop-scale  # check a written copy
python benchmarks/duckshop-scale/generate.py --check                           # check an in-memory build
python benchmarks/duckshop-scale/serve.py --dir /path/to/duckshop-scale        # serve it with a live run
```

`serve.py` generates the project if the directory doesn't exist, starts `sqb dev` on it, waits for
the first publication and starts `nightly_job_group`. Open the address `sqb dev` prints. With
`--no-run` it only serves. Each loader waits `--loader-seconds` (default 2) to stand in for its
partner API, so a group run takes several minutes on a laptop.

## Shape

| | Count |
|---|---|
| Models | 3,384: 1,448 staging, 1,594 intermediate, 342 marts |
| Incremental models | 13, with timestamp cursors |
| Python loaders | 184, one per source instance |
| Sources | 1,448: 184 loaded by the loaders, the rest DuckDB expressions |
| Audits | 310 (`not_null`, `unique`, `accepted_values`) |
| Seeds and unit tests | 2 and 15 |
| Jobs | 63, all members of `nightly_job_group` (about 3,600 nodes per group run): each system's staging, conformed, facts and reports, and six shared jobs |

Each source instance's tables are staged, brought to a shared shape (amounts converted with the
`currencies` seed), unioned per system, published as facts with audits, kept incrementally where the
table has history, and summarised daily, monthly, per instance, per region and for the executive
pack, so the graph is both deep and wide.

## Failures on purpose

A group run always has these, so the failure UI has something to show:

- one marketplace partner's loader raises `ConnectionError` (a 503 from its API), skipping what
  reads it;
- one carrier's conformed invoices cast `'n/a'` to `INTEGER`;
- one store's overview casts an invalid date;
- one store's returns repeat keys, failing the `unique` audit of the store returns fact.

## Determinism and versioning

The generator uses no randomness, clocks or environment. `checksum.txt` holds the generator version,
the file count and the SHA-256 of DuckShop 10K's manifest of file hashes. When a change alters any
generated file, bump `GENERATOR_VERSION` in `duckshop_scale/__init__.py` and run
`python benchmarks/duckshop-scale/generate.py --update-checksum`.

## Checks

`benchmarks/duckshop-scale/tests/` checks the shape, the determinism of two builds and the recorded
checksum, and that the written project compiles with no errors or warnings and its unit tests pass
with the checkout's `sqb`. CI runs them in the 10,000-model cell of the dense compile job, after
DuckShop 10K's own checks.
