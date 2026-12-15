# StatsPlayground UI and interaction standard

This standard applies to changes that affect what users see or how they work in
StatsPlayground, including dialogs, charts, reports, data tables, and desktop
interactions. Apply it to new and changed surfaces. Keep unrelated legacy
cleanup outside the feature unless the agreed scope includes it.

## Choose a reference before implementing

In the issue plan, name the closest shipped StatsPlayground screen that serves
the same user intent. Prefer a screen built with the shared components below.
Check its entry point, layout, action order, terminology, and completion
behavior. Use the same patterns for the new flow. If no equivalent exists,
identify where the new pattern will be reused and agree on the design in the
issue before introducing a new navigation pattern, theme, or component family.

| Surface | Repository reference | What to reuse |
| --- | --- | --- |
| Workspace and resizable panels | [WorkspaceFrame and PanelSplitter](../../src/components/layout/) | Existing shell, panel placement, keyboard and pointer resizing, and persisted sizes |
| Forms and actions | [Shared form controls](../../src/components/ui/) | `Button`, `Field`, `TextField`, `NumberField`, `Select`, and `Checkbox` |
| Dialogs | [PreferencesDialog](../../src/components/PreferencesDialog.tsx), [TableOpsDialog](../../src/components/TableOpsDialog.tsx), and [App.css](../../src/App.css) | Established `sp-dialog-*` layout for title, body, footer, and action hierarchy. Use the closest dialog for behavior |
| Context menus | [App.css](../../src/App.css) and [ctxMenu.ts](../../src/utils/ctxMenu.ts) | Existing `sp-ctx-menu` styling and viewport positioning for equivalent menus |
| Analysis and reports | [Analysis presentation](../../src/components/analysis/presentation/), [Analysis development standard](../analysis-development-standard.md), and [report components](../../src/components/report/) | Shared analysis shell and report presentation, including graph and table primitives |
| Charts | [GraphCore theme](../../src/graphCore/theme.ts) and the [GraphCore guidance](../../.github/skills/graphcore-echarts/SKILL.md) | Existing theme, axis conventions, palette, and interactions for the chart engine the feature uses |

## Visual design and terminology

- Use the semantic CSS variables in [index.css](../../src/index.css) for
  backgrounds, text, borders, shadows, focus, and status. Follow the existing
  light, dark, and system appearance settings. Reuse the comparable screen's
  typography, density, icon family, and action emphasis. Add shared tokens only
  when the current ones cannot represent the required role, and define their
  values for both themes.
- Follow the app's existing navigation hierarchy. Put comparable actions in
  comparable menus or toolbars, keep related controls together, and give the
  intended primary action the same emphasis as in the reference flow.
- Route visible labels, tooltips, validation, and accessibility text through
  i18next. Reuse existing terms and add new keys across the four shipped
  [locale files](../../src/i18n/locales/). Allow labels to expand. Use the same
  numeric precision, units, and missing-value display as the corresponding
  table, chart, or analysis.
- Extend a shared component when the change represents a reusable behavior.
  Keep domain-specific CSS in the owning feature and scope its selectors.
  Propose app-wide visual changes separately in the issue before adopting a
  new UI library, font, or styling system.
- Keep explanatory **Method and assumptions** content collapsed by default near
  the bottom, after the associated results or at the end of an independent
  subreport. Use the shared `AnalysisMethods` disclosure for existing and future
  analysis features, including explicit assumption notes in input dialogs.
  Leave operational errors, unavailable reasons, data-dependent warnings,
  diagnostic evidence and necessary input guidance visible; do not hide results
  or add empty methods sections.

## Interaction and desktop behavior

- Preserve the familiar path from opening the feature through editing, applying
  or cancelling changes, and returning to the workspace. Preserve unrelated
  selection, scroll position, and view state when the user returns. Keep user
  preferences and project data in their existing persistence paths.
- Provide visible keyboard focus and accessible names for icon-only controls.
  For modal dialogs, move focus inside on open, keep it within the dialog, and
  restore it to the opener on close. Follow the reference flow for Escape and
  outside clicks while protecting unsaved work. Keep global shortcuts out of
  text editing and IME composition. Reuse existing pointer handling for resize
  or drag interactions, including cancellation.
- Keep the same semantics for validation, busy, empty, error, and read-only
  states as equivalent screens. Keep input when a recoverable operation fails
  and prevent duplicate submissions while it runs. Follow the existing native
  dialog or in-app confirmation pattern for the same class of destructive or
  discard action.
- For charts and tables, preserve established selection, zoom, pan, scrolling,
  and formatting behaviors where those interactions apply. Review the display
  with representative data as well as empty or invalid input.

## Review evidence

In the PR, link the reference screen or source component and explain any
intentional departure. Compare the reference and changed flows in light and
dark themes. Check a constrained desktop window and at least one additional
supported locale for clipping and overflow. Verify the affected keyboard,
pointer, and state transitions. Use focused Playwright component tests for
repeatable regressions and the full Tauri app for desktop-specific behavior.
Attach before/after evidence for visible changes using shareable fixtures.
Report the OS, checks run, and any pending manual checks in the PR.
