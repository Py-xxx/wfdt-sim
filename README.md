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
`query_data`, `save_build`, `list_builds`. Every result carries the data version, a
confidence level and the assumed rules it depends on.

## Crates

- `wf-core`: data types. `wf-store`: SQLite. `wf-import`: Public Export + wiki import.
- `wf-engine`: hit calculator and the mechanics rules registry (every rule sourced to a wiki revision or marked assumed).
- `wf-sim`: event-by-event combat simulator. `wf-opt`: build optimizer.
- `wf-cli` (`wfsim`) and `wf-mcp` (`wfsim-mcp`).
