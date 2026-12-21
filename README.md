# MaximumPenetration

A local Warframe build simulator on real game data (Public Export + wiki), with
an MCP server whose main user is Claude.

## Use

```bash
cargo build --release
./target/release/wfsim sync          # import game data into data/wfsim.db
./target/release/wfsim sim build.json --scenario scenario.json
./target/release/wfsim optimize request.json
```

MCP server (stdio), for example in a project `.mcp.json`:

```json
{ "mcpServers": { "wfsim": {
    "command": "/path/to/MaximumPenetration/target/release/wfsim-mcp",
    "args": ["--db", "/path/to/MaximumPenetration/data/wfsim.db"] } } }
```

Tools: `search_items`, `get_item`, `search_mods`, `get_mechanic`, `list_mechanics`,
`compute_hit`, `evaluate_build`, `simulate_trace`, `compare_builds`, `explain_build`,
`optimize` (a job: `job_status`, `job_result`, `cancel_job`), `replay`, `data_status`,
`query_data`, `save_build`, `list_builds`, and for calibration `sensitivity`, `plan_test`,
`record_test`, `list_tests`, `get_test`, `stale_results`, `watch_patches`, `reset_rule`.
Every result carries the data version, a confidence level and the assumed rules it
depends on.

## Calibration

Rules are wiki-stated, assumed, measured or contradicted. Assumed rules with another
plausible reading have alternatives the engine can run (`wfsim rules --status testable`).

```bash
./target/release/wfsim sensitivity build.json --scenario scenario.json   # what each alternative changes
./target/release/wfsim plan-test --rule dot.first_tick                    # Simulacrum recipe + predictions
./target/release/wfsim record-test 1 '[{"key": "dot.Slash.ticks", "value": 6}]'
./target/release/wfsim stale                                              # runs to replay
./target/release/wfsim patches                                            # flag rules new patch notes touch
```

A test whose observations fit one reading alone marks the rule measured (adopting the
alternative as the engine's default if that is what fit); fitting none marks it
contradicted. `wfsim sync` reads new patch notes after importing a new game version.

## Crates

- `wf-core`: data types. `wf-store`: SQLite. `wf-import`: Public Export + wiki import.
- `wf-engine`: hit calculator and the mechanics rules registry (every rule sourced to a wiki revision or marked assumed).
- `wf-sim`: event-by-event combat simulator. `wf-opt`: build optimizer.
- `wf-calib`: sensitivity, Simulacrum test plans, verdicts, stale results, patch watcher.
- `wf-cli` (`wfsim`) and `wf-mcp` (`wfsim-mcp`).
