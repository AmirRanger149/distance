# Architecture and phase checklist

## Boundaries

```text
harness-gui (GPUI; UI, commands, rendering only)
      | commands (bounded channel)
      v
Tokio runtime on a dedicated std::thread
      | owns harness-core + provider + tools + persistence
      v
harness-core (no GPUI; testable directly)
      | typed events (bounded channel)
      v
GPUI context task -> entity update -> cx.notify()

harness-cli -> harness-core (headless)
```

- `harness-core`: config, provider abstraction, typed events/commands, agent loop, tool registry and permission policy, workspace sandbox, context budgeting and session store.
- `harness-gui`: application shell and rendering only; never runs network, tools, disk I/O, or blocking Tokio operations on the UI thread. Commands include send, cancel, permission decision and session controls.
- `harness-cli`: thin headless entry point for real providers and deterministic mock runs. It must not reimplement core behavior.
- The core provider trait is small and returns a stream of normalized deltas plus final captured content, tool calls and usage. `genai::Client` is the real implementation; a scripted mock is used for deterministic tests.
- One system prompt is kept stable. Context trimming targets old tool outputs first, then older conversation content while retaining the latest user request and required tool-result pairs. Tool output is capped, marked and persisted separately when useful. Token estimates are labelled when provider usage is unavailable.
- Every file tool resolves its path against a canonical workspace root and rejects `..`, absolute paths outside the workspace and symlink escapes. Shell commands are explicitly approved in the default mode; shell execution is not an OS security sandbox. A path sandbox is not a substitute for a container when running untrusted code.
- Sessions are local JSON/JSONL, with versioning and no keys in persisted files. Debug request dumps are opt-in, redact authentication and known secret fields, and do not log raw provider errors that may echo credentials.

## Phase acceptance criteria

The checklists are defined before implementation. Each code slice runs `cargo fmt`, `cargo clippy -- -D warnings`, `cargo test` and `cargo build`; a slice is not called passing until all commands succeed. Each phase is committed with a clear message.

| Phase | Acceptance criteria | Status |
| --- | --- | --- |
| 0 — Recon | Inspect checkout/toolchain; verify published GPUI and genai APIs and exact source; document decisions and architecture; set up a dependency-free compile checkpoint. | Complete (four gates passed on the dependency-free checkpoint) |
| 1 — Core skeleton | Workspace and tiny CLI; TOML config; real genai non-streaming call behind an explicit flag, plus an offline CLI/mock path; no secrets in logs. | Mock/config implementation and four default gates pass; optional provider feature implementation is present but dependency downloads are blocked (TLS EOF), so the phase is not fully verified. |
| 2 — Streaming | Typed event enum, stream normalization (text, reasoning, tool chunks, usage), deterministic mock, cancellation and retry boundaries. | Not started |
| 3 — Tools and agent loop | Trait/registry; read, write, exact edit, list, grep/glob and shell; all permission modes; path and symlink tests; full mock model → tool → model integration test. | Not started |
| 4 — GPUI spike | Native window opens; a Tokio runtime in its own thread streams fake text through a channel; a GPUI context task updates an entity with `cx.notify()` without blocking. | Not started |
| 5 — GUI | Streaming conversation, collapsible reasoning, tool cards, permission modal, multiline composer, stop button, settings selectors and shortcuts; commands/events only. | Not started |
| 6 — Persistence and context | JSON/JSONL save/load/resume, token estimates and usage, old-tool truncation, stable system prompt and opt-in redacted exact outgoing request dump. | Not started |
| 7 — Polish | `tracing`, actionable errors, Linux system package documentation, README, owner-selected license and honest final limitations; full quality gates. | Not started |

## Linux platform notes

GPUI 0.3.0 uses `gpui_platform` for the native backend. Its Linux crate enables Wayland and X11 by default and uses `gpui_renderer_wgpu`; the Vulkan/WGPU renderer also needs a working Vulkan driver. Debian packages to document and test include `build-essential`, `pkg-config`, `libxkbcommon-dev`, `libwayland-dev`, `libxcb1-dev`, `libxcb-render0-dev`, `libxcb-shape0-dev`, `libxcb-xfixes0-dev`, `libvulkan-dev`, `mesa-vulkan-drivers`, `libfontconfig1-dev`, and `libssl-dev`; headless verification can use `xvfb` and `xauth`. The exact package list will be checked when the GUI is compiled.
