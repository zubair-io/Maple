# Stable releases and the next development version

`main` carries the version currently being tested. Every push to `main`
continues to start TestFlight; no TestFlight trigger is disabled by this flow.

## Create a release

Run **Actions → version-sync → Run workflow** on **main**. Leave `next_version`
empty for a patch increment, or supply a higher stable `X.Y.Z` version. Leave
`advance_only` false for a normal release.

For example, when main contains `0.1.3`:

1. Run Apple compile/regression gates and the complete native-package build,
   test, packaging and Node acceptance workflow on the pinned release commit.
   Package validation is dry-run only. Both must return that exact validated
   commit ID before the tagging job can run. Also validate that committed
   package, source, distribution, and Apple versions all say `0.1.3`, and that
   main's remaining CI is successful.
2. Create/reuse the tracking issue, then prepare `release/next-v0.1.3` with only the version changes for `0.1.4`.
   This branch is also the durable handoff marker. It does not change main.
3. Refresh `release-handoff-complete` on **all** open PR heads (except a draft
   whose head is out of statuses, see below) to hold merges.
   Verify main has not moved.
4. Create annotated tag `v0.1.3` on that exact main commit. The existing release,
   npm, and Xcode Cloud production workflows consume the tag independently.
5. Open a ready next-version PR, linked to the tracking issue. Only this exact
   version-only commit passes the handoff gate (statuses are per commit, so
   another PR with the identical commit receives the same status); it must also pass Release
   readiness, which waits for the complete release PR CI suite.
6. The dispatcher enables **rebase auto-merge** on that exact PR head. GitHub merges only after
   required checks and review requirements pass against up-to-date main.
   Main now contains `0.1.4`, TestFlight
   builds that version, and other PRs are unblocked. This merge creates no tag.

The source release is a tag, not a second mutable release branch. The
`release/next-v…` branch is for the next development cycle, not store builds.
The bump PR auto-merges independently of the tagged Apple/store builds; those
continue building the immutable release tag, not the updated main branch.

Release readiness and the main release controller share the workflow policy in
`tools/release_ci.py`. Android and every required workflow must complete with
`success`; `neutral` and `skipped` do not pass. Apple and native packages run as
pinned reusable validations before tagging main and as direct workflows on the
release PR. Linux and raw-pipeline use path filters that exclude the version-only
handoff, so absent runs are allowed; any present run must succeed. The main
controller also rejects unsuccessful additional push workflows, except its own
release-handoff run.

In a rebase merge queue, both required contexts evaluate the queue's exact
merge-group commit. Release readiness waits for all twelve CI workflows that
run on `merge_group`; missing, running, stale-head, and unsuccessful runs hold
the group. It excludes itself and `release-handoff` from that wait. The handoff
controller reads trusted main code and inspects the group commit as Git data.
During an active handoff, only a group whose complete tree matches the approved
version-only bump may pass. The queue must be configured for one PR per group.

## One-time rollout

The workflow and controller must land on main before requiring their status.
Keep the existing **Main** ruleset, rebase-only rule, and `Release readiness`
check. Leave **Require branches to be up to date before merging** off so ordinary
PRs can auto-merge after their required checks without updating to every main
change. Add **release-handoff-complete** as another required status check, issued
by GitHub Actions. Do not replace existing rules.

First run **release-handoff** manually to seed statuses on open PR heads, then
add the requirement. The release dispatcher refuses to create a release if
the handoff or Release readiness requirement is absent. Repository auto-merge
must be enabled. A fine-grained PAT or GitHub App credential in the `release`
environment's `VERSION_SYNC_TOKEN` needs contents, PRs, issues and statuses
write, Actions/rules read. Project-board assignment is not part of release orchestration
and requires no Projects permission. The credential must trigger
downstream workflows; the ordinary `GITHUB_TOKEN` is not used for release pushes.

### Protected environments for signing and release secrets (#4751)

Create these environments before merging a workflow that references them, and
move (do not copy) the named secrets into them, then delete the repo-level
copies and rotate any credential that was ever repo-level:

- `release` — deployment branches: `main` and tags matching `v*`. Holds
  `VERSION_SYNC_TOKEN` and the Azure Trusted Signing set used by
  `release.yml` (`AZURE_TENANT_ID`, `AZURE_CLIENT_ID`, `AZURE_CLIENT_SECRET`,
  `AZURE_TS_ENDPOINT`, `AZURE_TS_ACCOUNT`, `AZURE_TS_PROFILE`). The
  `create-release` job in `version-sync.yml` and the `windows-app` job in
  `release.yml` declare `environment: release`, so a branch workflow cannot
  read these secrets.
- `apple-signing` — deployment branches: `main` and tags matching `v*`. Holds
  the Apple signing set (`MACOS_CERT_P12_*`, `APPSTORE_PRIVATE_KEY`). No
  in-repo workflow consumes these today (Xcode Cloud signs externally); any
  future workflow that does must declare `environment: apple-signing`, which
  `tools/test_ci_secret_environments.py` enforces for these and the
  `release`/`android-signing` sets.

`publish-package.yml` holds no long-lived secret (npm uses OIDC provenance
via `id-token`), so it needs no environment. Remove the repo-level `JULES_GH`
owner PAT entirely — `version-sync` no longer falls back to it — and revoke
the old PAT when rotating `VERSION_SYNC_TOKEN`. Bot accounts (Codex)
must not hold a token with the `workflow` scope, so a bot push cannot add or
modify a workflow under `.github/workflows/`.

At rollout, main still says `0.1.2` and `v0.1.2` already exists on an older
commit. Run **version-sync** with **advance_only = true** once. This explicitly
opens the `0.1.3` migration PR without releasing anything or moving `v0.1.2`.
Merge it after CI. Normal releases can then use the default mode. Activating
the gate before this migration deliberately holds all other PRs until it lands.

## Release-only freshness

Release creation still validates a pinned revision and refuses to tag if main
has moved. The required `release-handoff-complete` check allows the next-version
PR only when its exact version-only commit is a direct child of current main.
Every push to main refreshes that check for all open PR heads (except a draft
whose head is out of statuses, see the draft note under recovery), revoking success
for a stale release PR until the handoff is repaired. `Release readiness` still
waits for the complete release CI suite. Ordinary PRs need no freshness check
when no release handoff is active.

Land the controller change that removes its branch-wide strict-check requirement
before turning off the setting in the Main ruleset. Keep both release checks
required throughout the transition.

## Failure and retry behavior

Re-run a failed version-sync run to reuse its original release commit, existing
branch, tag and open PR. A rerun after handoff completion is a no-op; it never
releases the next version. A **new dispatch** after the bump is merged means a
**new release**, not a retry of the previous one. Each dispatch is pinned to its
original main SHA and refuses to silently select newer main commits.

- A tag on another commit is never moved or overwritten. Use advance-only only
  for an already-released version whose tag is in main's history.
- If enabling auto-merge fails, fix the repository setting or credential and
  rerun the failed run. It reuses the existing tag, branch, issue and PR, and
  retries auto-merge without bypassing protections.
- After a successful status refresh, a failure creating the tag or PR leaves
  other merges blocked. Fix the credential/build/PR failure and retry. Reopen a closed unmerged bump
  PR before retrying; do not merge unrelated changes to get around the gate.
- If main moved during setup before tagging, inspect the new main CI and start
  a **new dispatch** on main. It regenerates the version-only handoff branch
  with an explicit force-with-lease. If main raced the final check and the tag
  was already published, dispatch with **advance_only = true** to repair the
  bump branch on new main without moving the tag. Changes merged after the
  pinned tag are not part of that release. The gate rejects added source edits,
  mode changes, different PR heads, and stale parents.
- A cancelled status refresh can be recovered with **release-handoff → Run
  workflow**. Every refresh reads current main and updates every open PR (a draft
  whose head is out of statuses is the one exception), so
  coalesced events do not leave only the event's PR updated.
  Unchanged statuses are not reposted. A failed update does not prevent other
  PRs from being refreshed, but the overall refresh still fails and prevents
  the release dispatcher from publishing a new tag.
- Draft PRs are refreshed like any other: a draft that held a green status
  before it was converted to draft must not stay mergeable once it is marked
  ready. GitHub allows 1000 statuses per commit and context. A **ready** PR
  whose head has used them all fails the refresh naming that PR, which stops
  the release before it tags; push a new commit to its branch (an empty commit
  is enough) and rerun. A **draft** whose head has used them all is skipped
  with a log line so it cannot block every release. The skip means that draft
  **keeps its old status, including a stale green**. When it is marked ready
  for review, **release-handoff** runs and fails naming it, but that failure
  does not hold merging: the "Refresh release handoff statuses" job is not a
  required check. Unless merges go through the merge queue described above,
  nothing else holds the PR, so it can merge in that window until someone
  pushes a commit to it, which runs the refresh and locks it. A skipped draft
  never stops a release, so before releasing, push a commit to such a draft or
  close it.

This is an asynchronous merge guard, not an atomic branch lock. An already
in-flight merge can race the first status refresh; the final main-SHA check
detects movement up to that check. A failed status API call may leave some
old green statuses intact, but aborts setup before publishing a new tag; the
one exception is a draft whose head is at the status limit, which is skipped
as described above. Retry
the refresh after the API recovers. Avoid starting a release while merging
other PRs. No workflow dynamically locks or relaxes branch protection.

The trusted `pull_request_target` workflow checks out main only. PR code is
never run with its write token. Git objects are inspected as data, and the
allowed bump is checked against exact, narrowly scoped version substitutions.

## Local verification

```bash
python3 -m unittest discover -s tools -p 'test_release_*.py'
actionlint .github/workflows/version-sync.yml .github/workflows/release-handoff.yml
```

Tests use disposable Git repositories and fake GitHub responses. They never
push to Maple, publish artifacts, or create real release tags.
