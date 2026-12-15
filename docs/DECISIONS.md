# Decisions

This log explains decisions in plain language. New decisions are appended; existing entries are not silently rewritten.

## 2026-12-15 — Phase 0: repository and toolchain

- The checkout contained only `README.md` (`# distance`) and no Rust code, license, manifest, configuration, tests, or existing harness. There was nothing to reuse. The branch is `arena/e03bec55-distance`, based on `9534a49cc1ba5299e1b25f22146cfc1e39dac5bb`.
- The sandbox initially had no `rustc`, `cargo`, `rustup`, or `pkg-config` on `PATH`. Debian 12 is the target. A Rust 1.100.1 compiler/Cargo was installed outside the checkout from the published `rustc-bin` PyPI wheel for reconnaissance; a matching 1.99.0 Rust/Cargo/rustfmt/Clippy toolchain was then installed outside the checkout from the published `@toolchain-bin` npm components so all four gates can run on dependency-free code. The sandbox's direct crates.io index connection failed with a TLS EOF; the crates.io/docs.rs web tools and GitHub source archives worked. This is an environment limitation, not a claim that builds requiring dependencies have passed.
- Pin `gpui = "=0.3.0"` (latest stable on crates.io at inspection) and `gpui_platform = "=0.3.0"`. In 0.3.0 the platform constructor is `gpui_platform::application()`, not the old `gpui::Application::new()` pattern. The exact source tag is `zed-industries/gpui` `v0.3.0` (`531fd5df2f7fb9c6f8406f885c5254dfa5755ba9`). The published package reports `edition = 2024` and no explicit MSRV; GPUI documents tracking latest stable Rust.
- Pin `genai = "=0.7.7"` (latest stable; `0.8.0-alpha.2` is newer but is prerelease). The exact source tag is `jeremychone/rust-genai` `v0.7.7` (`30334a2a173d53707563d903c42177adc84b1bde`). Its public API has `Client::builder()`, `exec_chat`, `exec_chat_stream`, `ChatOptions::with_reasoning_effort`, and `ServiceTargetResolver::from_resolver_fn`. The `ChatOptions` field for exact outgoing request options exists; a wire-level redacted capture will be used to verify it.
- `gpui-component` 1.0.0 was checked. It is optional; the first implementation will use native GPUI elements so the application is not coupled to an additional pre-1.0 dependency or a second widget stack. Re-evaluate only if native widgets become a maintenance burden.
- Use edition 2024 and a workspace resolver 3. The workspace declares Rust 1.93 as the project floor for `let` chains and current ecosystem compatibility; GPUI itself does not promise an MSRV. The sandbox compiler used for initial verification is newer (1.100.1).
- `harness-core` must not import GPUI. The GUI communicates only with commands and typed events. A dedicated Tokio runtime thread owns provider, tools and persistence; a GPUI context task drains a bounded event channel and updates entities with `cx.notify()`.
- No license exists. The owner will be asked which license to add in Phase 7; manifests temporarily say `UNLICENSED` and do not publish crates. Do not silently choose a license on the owner's behalf.

## Verification references

- [GPUI crates.io API](https://crates.io/api/v1/crates/gpui), [GPUI 0.3.0 docs](https://docs.rs/gpui/0.3.0/gpui/), [GPUI 0.3.0 source tag](https://github.com/zed-industries/gpui/tree/v0.3.0), [GPUI platform 0.3.0 docs](https://docs.rs/gpui_platform/0.3.0/gpui_platform/).
- [genai crates.io API](https://crates.io/api/v1/crates/genai), [genai 0.7.7 docs](https://docs.rs/genai/0.7.7/genai/), [genai 0.7.7 source tag](https://github.com/jeremychone/rust-genai/tree/v0.7.7), [ChatOptions](https://docs.rs/genai/0.7.7/genai/chat/struct.ChatOptions.html), [Client](https://docs.rs/genai/0.7.7/genai/struct.Client.html), [ReasoningEffort](https://docs.rs/genai/0.7.7/genai/chat/enum.ReasoningEffort.html).
- [gpui-component crates.io API](https://crates.io/api/v1/crates/gpui-component).
