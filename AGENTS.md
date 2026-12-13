# Repository Guidelines

## Git Rules
1. No auto git commit
2. No auto git push

Only run `git commit` or `git push` when the user explicitly asks for it.

## Project Context
- Language & memory management specification: `PRD.md`
- Run compiler unit tests with `cargo test`
- Run a Noor program with `cargo run -- run <file.noor>`

## Current Progress
- **Completed:** Milestone 1 (Noor-0 vertical slice), Milestone 2A (`struct`s, `impl` methods, field places, field-sensitive aliasing), Milestone 2B (`enum`s, `match`, on-demand monomorphization for generics)
- **Next Up:** Milestone 2C (lowered IR `src/ir.rs`, `move` semantics, flow-sensitive use-after-move checker, stack drop flags, deterministic `drop()` insertion)
