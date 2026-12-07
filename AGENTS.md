# StatsPlayground contributor instructions

Use **StatsPlayground** as the name of this repository and application in issues,
PRs, documentation, and UI. **StatsPilot AI** is a downstream project. If a request
uses that name, confirm the repository scope from the task context before changing
either project. Work scoped to this repository uses the StatsPlayground name.

These rules apply to all AI coding clients and human contributors. Read the
[development workflow](docs/standards/development-workflow.md) before editing.

- Start from a GitHub issue in `ashton2914/StatsPlayground`. When assigned an
  Azure DevOps (ADO) work item, synchronize it to a GitHub issue first using
  the workflow's ADO intake steps. GitHub tracks the implementation and PR.
- Develop in an isolated worktree from `origin/dev`. Target `dev` with
  development PRs and use a release PR for promotion to `main`.
- Record decisions, plans, and acceptance evidence on the GitHub issue as work
  progresses. For ADO-originated work, mirror shareable milestones to the linked
  work item when authorized.
- Use Conventional Commits. Run and report the relevant verification gates.
  Obtain native desktop evidence for changes that affect desktop behavior.

## Product consistency

Follow the [UI and interaction standard](docs/standards/ui-ux-standard.md) for
user-facing changes. Name the closest existing StatsPlayground screen in the
issue plan, reuse its shared UI and interaction patterns, and record the
comparison in the PR. Review intentional departures as part of the issue.

## Engineering conventions

StatsPlayground uses Tauri v2, Rust and DuckDB, with Vite, React, TypeScript,
Zustand, and ECharts. The TypeScript alias `@/` maps to `src/`.

- **Rust errors**: return `Result<T, AppError>`; never `unwrap()`/`expect()` in
  non-test code. Map into an `AppError` variant (`Database`, `FileIO`, `Stats`,
  `InvalidParam`).
- **SQL**: parameterized/prepared statements only. Never build SQL by string
  concatenation of user input; type-check input before it reaches DuckDB.
- **File paths**: validate paths stay within allowed dirs; never expose absolute
  filesystem paths to the frontend.
- **IPC boundary**: a new Tauri command must be (1) delegated to a service,
  (2) registered in `tauri::generate_handler![...]` in `src-tauri/src/lib.rs`,
  and (3) wrapped in a `src/services/*.ts` object via `invoke<T>()`. Rust models
  use `#[serde(rename_all = "camelCase")]`; TS types mirror them in camelCase.
- **State**: use Zustand stores for shared state; keep components thin (no prop
  drilling beyond ~2 layers).

## Naming
- Rust: types PascalCase, fns/vars snake_case, consts SCREAMING_SNAKE_CASE.
- TS: components `PascalCase.tsx`, services/utils `camelCase.ts`, consts
  SCREAMING_SNAKE_CASE. Import order: React → third-party → `@/` internal →
  sibling → styles.

## Area-specific instructions

- [Development setup](docs/development.md)
- [Analysis development standard](docs/analysis-development-standard.md) and
  [scoped Analysis instructions](.github/instructions/analysis-development.instructions.md)
- [End-to-end feature guidance](.github/skills/statsplayground-dev/SKILL.md)
- [GraphCore chart guidance](.github/skills/graphcore-echarts/SKILL.md)
