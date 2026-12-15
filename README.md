# distance

A native Rust agent harness with a headless core and a small CLI. The GUI is planned in later phases; it is not implemented yet.

## Current status

- Phase 0: repository, toolchain and published API reconnaissance completed.
- Phase 1: dependency-free mock CLI, configuration, typed errors and provider-neutral model types are implemented. The optional rust-genai adapter is implemented but could not be compiled in this sandbox because crate downloads to `static.crates.io` fail with a TLS EOF. No live provider call has been verified.
- Streaming, tools, sessions and the GPUI GUI are not implemented yet.

## Run the offline CLI

Use a current Rust toolchain (the workspace declares Rust 1.93 or newer):

```sh
cargo run -p harness-cli -- --mock 'Hello from distance'
printf 'Hello from stdin\n' | cargo run -q -p harness-cli -- --mock
cargo run -p harness-cli -- --help
```

The default feature set builds without third-party dependencies. The mock replies deterministically and never contacts a provider.

## Configuration

The CLI searches, in order: `DISTANCE_CONFIG`, `.distance/config.toml`, then `~/.config/distance/config.toml`. `--config PATH` explicitly selects a file. The current parser accepts flat TOML scalar strings, booleans and integers; it does not support tables or arrays.

```toml
provider = "mock"
model = "mock"
workspace = "."
permission_mode = "ask-before-write"
max_iterations = 8
max_retries = 2
context_limit = 32000
tool_output_limit = 12000
shell_timeout_secs = 30
```

CLI overrides: `--provider NAME`, `--model NAME`, `--workspace PATH`, `--mock`. For real providers, build with `--features provider`. The adapter recognizes `openai`, `anthropic`, `gemini`, `ollama`, `openrouter`, `nvidia` and `custom`. NVIDIA defaults to `https://integrate.api.nvidia.com/v1/`; custom endpoints are OpenAI-compatible and require `endpoint`. For a remote provider, prefer an environment variable (`OPENAI_API_KEY`, `ANTHROPIC_API_KEY`, `GEMINI_API_KEY`, `OPEN_ROUTER_API_KEY`, `NVIDIA_API_KEY`) or set `api_key_env` to your own variable. Do not commit API keys. Local Ollama does not require a key.

## Quality gates

```sh
cargo fmt
cargo clippy -- -D warnings
cargo test
cargo build
```

If the sandbox cannot reach the sparse Cargo index but can reach GitHub, the index can be fetched via `CARGO_REGISTRIES_CRATES_IO_PROTOCOL=git`. This does not solve blocked crate archive downloads for the optional provider feature.

See [ARCHITECTURE.md](docs/ARCHITECTURE.md) for boundaries and phase criteria, and [DECISIONS.md](docs/DECISIONS.md) for pinned versions and design choices. A license has not yet been selected.
