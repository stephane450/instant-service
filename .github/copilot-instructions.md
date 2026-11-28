# Rust Development Workspace Instructions

This workspace is configured for Rust development.

## Language
- All responses must be in French.

## Project Guidelines
- Use Rust best practices and idiomatic code
- Follow the Rust API guidelines for naming conventions
- Use `cargo fmt` for code formatting
- Run `cargo clippy` for linting suggestions
- Write unit tests alongside implementation code

## JavaScript License Headers
- Every project-owned JavaScript file created or modified must start with the same Apache 2.0 license comment as `src/main.rs`, including `Copyright 2025 Stéphane Berruer`.
- Preserve the existing year and copyright holder; do not duplicate an existing header.
- Keep any shebang on the first line, before the license comment.
- Do not add or replace headers in third-party dependencies, generated files, or distribution copies.

## Graphic Designer Terminology
- Call alternative graphical contents of a view or symbol "états" in the user interface, not "onglets". A "vue" is the whole document.
- Keep technical JSON fields (`tabs`, `defaultTabId`, `tabId`) and accessibility tab roles stable.
- Implement editor features in dedicated modules instead of expanding the main designer coordinator.

## Build and Run
- Build: `cargo build`
- Run: `cargo run`
- Test: `cargo test`
- Format: `cargo fmt`
- Lint: `cargo clippy`
