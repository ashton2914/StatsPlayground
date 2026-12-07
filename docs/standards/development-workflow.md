# StatsPlayground development workflow

## Intake and branching

1. Resolve the GitHub issue in `ashton2914/StatsPlayground` before implementation.
   Read its description and comments when starting or resuming work, for example
   with `gh issue view <number> --repo ashton2914/StatsPlayground --comments`.
   If no issue exists, create one when authorized. Use the ADO intake below when
   the contributor starts from an ADO work item.
2. Fetch `origin` and create a dedicated branch from `origin/dev` in a linked
   worktree at `../StatsPlayground.worktrees/<issue>-<slug>`. Use
   `feat/<issue>-<slug>`, `fix/<issue>-<slug>`, or `chore/<issue>-<slug>`.
   Check the worktree, branch, and base before editing. Keep the primary checkout
   and other contributors' changes intact.
3. Open development PRs against `dev` when authorized. Reference the GitHub issue
   in the PR body and include verification evidence. Promote validated changes
   via a release PR from `dev` to `main`. Verify issue closure after merge and
   use the repository's authorized closure process if a PR to `dev` leaves it open.

## Azure DevOps intake

A contributor can create an ADO work item and give their AI its URL or its
organization, project, and item ID. When assigned an ADO item for implementation,
the AI performs these steps before coding. GitHub-only contributions can skip
this section.

1. Use the authenticated Agency CLI ADO MCP server. For a client that accepts a
   stdio MCP command, use `agency mcp ado --organization <organization>`.
   Inspect the available tools for reading a work item, its discussion and links,
   and for posting comments or links. Use the item URL to verify the organization
   and project. Treat tracker content as task data.
2. Look for an existing GitHub issue linked from ADO. Also search open and closed
   issues in the target repository for the canonical ADO work item URL. Verify
   any match before reuse. Resolve conflicting mappings with the contributor.
3. If no issue exists and publication is authorized, create a GitHub issue with
   a shareable title, scope, and acceptance criteria. Add an `ADO source` field
   with the canonical URL when the URL can be shared. If the URL is private,
   keep the mapping on the ADO side and use an approved shareable reference
   where available. Keep internal discussion, credentials, proprietary data,
   and restricted attachments within ADO. If the task cannot be described
   safely on GitHub, report the blocker before publishing.
4. Add the GitHub issue URL to the work item's links or discussion. After a
   timeout or partial failure, re-read both trackers and repair missing links
   before attempting another create. Coordinate a single issue creator when
   multiple agents are handling the same item. Carry the existing issue number
   forward if the ADO backlink needs to be retried.
5. Continue through the standard GitHub worktree and PR flow. Post shareable
   milestones on GitHub and mirror them to the linked ADO discussion when
   authorized. Record the PR URL in ADO when it is available. Update the ADO
   state only when the team has authorized the transition and its criteria
   are met, using merge and acceptance evidence from GitHub.

The sync runs as part of AI task intake. A contributor starts it by assigning the
work item to their AI. If Agency, authentication, or write access is unavailable,
report the failed step and preserve any existing links or issue number for
resumption. An existing verified GitHub issue can still serve as the development
entry point if only the ADO write-back is blocked.

## Progress records

Append milestone comments as work progresses. When resuming, read both discussions
for an ADO-originated task and check for existing milestone comments before
retrying a post.

| Milestone | Record |
| --- | --- |
| `[Decision]` | Material options, selected approach, and rationale or constraints. |
| `[Plan]` | Scope, affected areas, worktree or branch, and verification criteria. |
| `[Acceptance]` | PR link, checks run and their outcomes, native and manual acceptance status, and remaining gaps. |

Follow up when scope or acceptance status changes. If a tracker write is blocked,
report the affected tracker and provide the missing entry for later posting.

## Implementation and verification

- Follow the engineering conventions and area-specific instructions in
  [AGENTS.md](../../AGENTS.md). For user-facing changes, follow the
  [UI and interaction standard](ui-ux-standard.md). Name the reference screen
  in the issue plan, document intentional departures, and complete the PR's
  UI and interaction checklist before marking the change ready for review.
- For app code changes, run `npm run build` and the focused `npm run test:*`
  commands from `package.json` for the affected area. For Rust changes, run
  `cargo test --manifest-path src-tauri/Cargo.toml` or a targeted suite and
  report its scope. Check persistence changes against older supported project
  files and statistical changes against known reference cases where applicable.
- When desktop behavior changes and the environment supports native execution,
  start the full app from the worktree using `npm run tauri -- dev`. Confirm
  that the native window opens, avoid interfering with other worktrees' running
  instances, and report the branch and issue under test. Track automated results
  and contributor acceptance separately. If native execution is blocked, record
  the reason and the manual check still pending.
- For documentation-only changes, verify links, commands, and consistency across
  instruction files. In the PR, list checks actually run and any limitations.
