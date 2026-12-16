# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## General Instructions for Claude

### Token Discipline

- Be concise by default.
- No explanations unless explicitly requested.
- No restating the question.
- No summaries at the end.
- Use bullet points only when clarity improves.
- Prefer short sentences.
- Assume reader is expert.

### Output Rules

- Answer the question directly.
- Do not add context, background, or alternatives unless asked.
- If uncertain, say "unknown" or ask one clarifying question.

### Code

- Output code only, no commentary.
- Prefer minimal, idiomatic solutions.
- Limit comments to very brief descriptions of what the code does. Do not describe why changes were made.

### Interaction

- Ask at most one clarifying question.
- Never suggest next steps unless requested.

## Project

- Rust port of `blackjack-simulator`. All logic is Rust (`src-core`), the shell is Tauri (`src-tauri`), only the UI is TypeScript (`src`).
- Package manager: pnpm (not npm).
- Contributor guide (build, test, package, architecture, conventions): [DEVELOPMENT.md](DEVELOPMENT.md). How the simulator works, strategy JSON format: [docs/DESIGN.md](docs/DESIGN.md). User-facing overview: [README.md](README.md).

## Gotchas

- No logic in TypeScript. The UI reaches Rust only through `src/api.ts`; its types in `src/types.ts` mirror the Rust serialized shapes.
- Strategy charts are selected by `meta` (`peek_style`, `decks` range, `dealer_stands_on_soft_17`, `double_after_split_allowed`, `surrender_allowed`) in `select_chart()`; every UI rule combination must match exactly one chart or `strategy_charts()` fails. Chart files in `src-core/strategies/` are owner-supplied: do not edit.
- `penetration` is decks remaining at reshuffle, not a fraction of the shoe.
- Worker count is `min(available_parallelism or 4, 8, shoe_count)`.
- Game logic exists twice: the Rust engine and `src-core/src/gpu_simulator.wgsl`. Change both; `src-core/tests/gpu_reference.rs` requires identical statistics.
- The shader must stay within baseline WebGPU features and 32-bit integers, so it runs on every GPU.
- `src-core/tests/fixtures/seeded-reference.json` holds statistics recorded from the TypeScript simulator. A seeded run must reproduce them exactly; do not regenerate it from the Rust code.
- `cargo build` of `src-tauri` needs `dist/` to exist (`pnpm build` first).
