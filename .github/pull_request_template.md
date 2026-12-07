## Summary

<!-- Describe the user-visible or architectural change. -->

## Verification

<!-- List the commands and manual checks run. -->

## UI and Interaction Checklist

Complete for user-facing changes using the
[UI and interaction standard](../docs/standards/ui-ux-standard.md).

- [ ] Named the reference screen or component and described any intentional departures.
- [ ] Reused the relevant layout, controls, theme, and terminology.
- [ ] Checked light and dark themes, a constrained window, and locale expansion.
- [ ] Checked affected keyboard and pointer interactions, state transitions, and error recovery.
- [ ] Included evidence for visible changes and recorded native desktop checks or pending checks.

## Analysis Checklist

Complete when this pull request changes an Analysis kind:

- [ ] Manifest, TypeScript document union, and Rust validator identities match.
- [ ] Descriptor, executor, view, editor, graph, and report registries are exhaustive.
- [ ] Persisted documents contain definitions/presentation only; Rust owns statistics.
- [ ] Stale fencing and shared Analysis store/Workspace lifecycle are preserved.
- [ ] Unsupported capabilities are explicit and focused kind/contract/UI gates pass.
