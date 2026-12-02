# CryptoX Architecture & Code Organization Rules

## 1. Strict File Length Limit (300–400 Lines Max)
- **NEVER** write monolithic files (1,000–4,000 lines) in either the Rust backend (`crates/`, `services/`) or the React/TypeScript frontend (`apps/web/src/`).
- Every newly created or refactored `.rs`, `.ts`, or `.tsx` source file MUST stay strictly within **300–400 lines maximum** (target: 120–320 lines).
- If adding functionality would push a file past ~350 lines, extract a dedicated submodule (`mod <feature>;` in Rust, or `src/modules/<domain>/<ComponentOrHook>.tsx` in TypeScript) instead of growing the existing file.

## 2. Domain-Driven Module Parity
- Frontend modules live in `apps/web/src/modules/{auth,directory,search,voice,attachments,messaging}/`.
- Backend handlers and domain logic must be split into focused submodules by capability rather than accumulating inside a single gateway file.

## 3. Quality & Safety Gates
- Zero `unsafe`, zero `.unwrap()` / `.expect()` in production Rust crates (`cargo clippy --workspace --all-targets -- -D warnings`).
- Zero TypeScript errors (`pnpm exec tsc --noEmit`) and zero SonarQube issues (avoid nested ternaries `typescript:S3358`; always provide keyboard/ARIA roles on interactive elements `typescript:S6848`).
