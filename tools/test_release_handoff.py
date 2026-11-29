"""Exercise handoff policy against real Git objects in disposable repositories."""

import copy
import io
import json
import os
import subprocess
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import release_control as control
import release_handoff as policy


class GitFixture(unittest.TestCase):
    def setUp(self):
        self.directory = tempfile.TemporaryDirectory()
        self.addCleanup(self.directory.cleanup)
        self.previous = os.getcwd()
        self.addCleanup(os.chdir, self.previous)
        os.chdir(self.directory.name)
        self.git("init", "--bare", "remote.git")
        self.git("--git-dir=remote.git", "config", "gc.auto", "0")
        self.git("--git-dir=remote.git", "config", "maintenance.auto", "false")
        self.git("init", "-b", "main", "work")
        os.chdir("work")
        # Detached Git housekeeping can outlive a command and race temp cleanup (#4993).
        self.git("config", "gc.auto", "0")
        self.git("config", "maintenance.auto", "false")
        self.git("config", "user.name", "Release test")
        self.git("config", "user.email", "release@example.test")
        self.git("remote", "add", "origin", "../remote.git")
        self.write(
            policy.PACKAGE,
            json.dumps(
                {
                    "name": "@justmaple/maple",
                    "version": "1.2.3",
                    "optionalDependencies": {"@justmaple/maple-test": "1.2.3"},
                },
                indent=2,
            )
            + "\n",
        )
        self.write(
            "src/maple/npm/test/package.json",
            json.dumps({"name": "@justmaple/maple-test", "version": "1.2.3"}, indent=2)
            + "\n",
        )
        self.write(
            policy.APPLE, "MARKETING_VERSION = 1.2.3;\nMARKETING_VERSION = 1.2.3;\n"
        )
        self.write(
            "src/maple/src/version.ts", "export const MAPLE_VERSION = '1.2.3';\n"
        )
        self.write(
            "src/maple/dist/index.js",
            'var MAPLE_VERSION = "1.2.3";\nconst unrelated = 42;\n',
        )
        self.write(
            "src/maple/dist/version.d.ts",
            'export declare const MAPLE_VERSION = "1.2.3";\n',
        )
        self.main = self.commit("Initial release fixture")
        self.git("push", "origin", "main")
        self.prs = []
        self.statuses = []
        self.api_patch = patch.object(control, "api", side_effect=self.api)
        self.api_patch.start()
        self.addCleanup(self.api_patch.stop)
        self.pr_patch = patch.object(
            control, "open_prs", side_effect=lambda _: copy.deepcopy(self.prs)
        )
        self.pr_patch.start()
        self.addCleanup(self.pr_patch.stop)

    def git(self, *args):
        return subprocess.check_output(
            ["git", *args], text=True, stderr=subprocess.DEVNULL
        ).strip()

    def write(self, path, value):
        target = Path(path)
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(value)

    def commit(self, message):
        self.git("add", ".")
        self.git("commit", "-m", message)
        return self.git("rev-parse", "HEAD")

    def bump(self, new="1.2.4"):
        for path, value in policy.expected_files(self.main, new).items():
            self.write(path, value)
        return self.commit(f"Start {new}")

    def handoff(self, tagged=True):
        head = self.bump()
        self.git("push", "origin", f"{head}:refs/heads/{policy.branch('1.2.3')}")
        if tagged:
            self.git("tag", "-a", "v1.2.3", self.main, "-m", "Release")
            self.git("push", "origin", "refs/tags/v1.2.3")
        return head

    def pr(self, sha, name="feature", repo="owner/repo", number=1, draft=False):
        return {
            "number": number,
            "draft": draft,
            "head": {"sha": sha, "ref": name, "repo": {"full_name": repo}},
            "html_url": "https://example.test/pr/1",
        }

    def api(self, repo, endpoint, payload=None):
        if endpoint.startswith("commits/") and "/statuses?" in endpoint:
            sha = endpoint.split("/")[1]
            previous = next(
                (item for head, item in reversed(self.statuses) if head == sha), None
            )
            return (
                [{**previous, "creator": {"login": "github-actions[bot]"}}]
                if previous
                else []
            )
        if endpoint.startswith("statuses/"):
            self.statuses.append((endpoint.split("/")[1], payload))
            return {}
        if endpoint == "git/ref/heads/main":
            return {"object": {"sha": self.git("rev-parse", "origin/main")}}
        if endpoint == "rules/branches/main":
            return [
                {
                    "type": "required_status_checks",
                    "parameters": {
                        "strict_required_status_checks_policy": False,
                        "required_status_checks": [
                            {"context": policy.CONTEXT},
                            {"context": "Release readiness"},
                        ],
                    },
                }
            ]
        raise AssertionError(endpoint)


class VersionTests(GitFixture):
    def test_default_and_explicit_next_version(self):
        self.assertEqual(policy.next_version("1.2.9"), "1.2.10")
        self.assertEqual(policy.next_version("1.2.9", "v2.0.0"), "2.0.0")
        for value in ["1.2.9", "1.0.0", "1.3.0-beta", "01.3.0", "oops"]:
            with self.subTest(value=value), self.assertRaises(ValueError):
                policy.next_version("1.2.9", value)

    def test_complete_version_only_bump(self):
        policy.validate_versions(self.main)
        policy.validate_bump(self.main, self.bump())

    def test_inconsistent_apple_version_rejected(self):
        self.write(policy.APPLE, "MARKETING_VERSION = 1.2.2;\n")
        with self.assertRaises(ValueError):
            policy.validate_versions(self.commit("Broken Apple version"))

    def test_missing_source_constant_rejected(self):
        self.write("src/maple/src/version.ts", "export const OTHER = '1.2.3';\n")
        with self.assertRaises(ValueError):
            policy.validate_versions(self.commit("Missing constant"))

    def test_unrelated_file_rejected(self):
        self.bump()
        self.write("unexpected.txt", "Do not ship this\n")
        with self.assertRaises(ValueError):
            policy.validate_bump(self.main, self.commit("Extra file"))

    def test_smuggled_bundle_code_rejected(self):
        self.bump()
        with Path("src/maple/dist/index.js").open("a") as output:
            output.write("stealToken();\n")
        with self.assertRaises(ValueError):
            policy.validate_bump(self.main, self.commit("Extra executable code"))

    def test_file_mode_change_rejected(self):
        self.bump()
        Path("src/maple/src/version.ts").chmod(0o755)
        with self.assertRaises(ValueError):
            policy.validate_bump(self.main, self.commit("Mode change"))

    def test_incomplete_bump_rejected(self):
        self.bump()
        self.write(policy.APPLE, policy.blob(self.main, policy.APPLE))
        with self.assertRaises(ValueError):
            policy.validate_bump(self.main, self.commit("Missing Apple bump"))


class GateTests(GitFixture):
    def test_group_status_is_on_group_sha_and_only_exact_bump_passes(self):
        bump = self.handoff()
        self.git("checkout", "--detach", self.main)
        self.git("merge", "--no-ff", "--no-edit", bump)
        group = self.git("rev-parse", "HEAD")
        self.prs = [self.pr(self.main)]
        control.refresh_gate("owner/repo", group_sha=group)
        self.assertEqual(self.statuses[-1][0], group)
        self.assertEqual(self.statuses[-1][1]["state"], "success")
        self.write("extra.txt", "Other source change\n")
        changed = self.commit("Extra group change")
        control.refresh_gate("owner/repo", group_sha=changed)
        self.assertEqual(self.statuses[-1][0], changed)
        self.assertEqual(self.statuses[-1][1]["state"], "pending")

    def test_group_with_active_handoff_blocks_other_change(self):
        self.handoff()
        self.git("checkout", "--detach", self.main)
        self.write("feature.txt", "Unrelated PR\n")
        group = self.commit("Group candidate")
        control.refresh_gate("owner/repo", group_sha=group)
        self.assertEqual(self.statuses[-1][1]["state"], "pending")

    def test_group_without_handoff_passes_and_untagged_bump_blocks(self):
        self.git("checkout", "--detach", self.main)
        self.write("feature.txt", "Ordinary PR\n")
        group = self.commit("Group candidate")
        control.refresh_gate("owner/repo", group_sha=group)
        self.assertEqual(self.statuses[-1][1]["state"], "success")
        self.git("checkout", "--detach", self.main)
        bump = self.handoff(tagged=False)
        control.refresh_gate("owner/repo", group_sha=bump)
        self.assertEqual(self.statuses[-1][1]["state"], "pending")

    def test_unchanged_status_is_not_posted_again(self):
        self.prs = [self.pr(self.main)]
        control.refresh_gate("owner/repo")
        control.refresh_gate("owner/repo")
        self.assertEqual(len(self.statuses), 1)

    def test_failed_head_does_not_prevent_later_updates_but_fails_release(self):
        self.prs = [self.pr("a" * 40), self.pr(self.main)]
        real_status = control.status

        def sometimes_fails(repo, pr, state, description):
            if pr["head"]["sha"] == "a" * 40:
                raise RuntimeError("GitHub status limit")
            real_status(repo, pr, state, description)

        with (
            patch.object(control, "status", side_effect=sometimes_fails),
            self.assertRaisesRegex(RuntimeError, "incomplete"),
        ):
            control.refresh_gate("owner/repo")
        self.assertEqual(self.statuses[-1][0], self.main)

    def exhaust_status_limit(self, sha):
        real_api = self.api

        def limited(repo, endpoint, payload=None):
            if endpoint == f"statuses/{sha}":
                raise subprocess.CalledProcessError(
                    1,
                    ["gh", "api"],
                    stderr="gh: Validation failed: This SHA and context has reached the maximum number of statuses.",
                )
            return real_api(repo, endpoint, payload)

        return patch.object(control, "api", side_effect=limited)

    def stuck_commit(self):
        self.git("checkout", "--detach", self.main)
        self.write("stuck.txt", "Head at the limit\n")
        return self.commit("Head at the limit")

    def test_draft_at_the_status_limit_is_skipped_and_others_refresh(self):
        stuck = self.stuck_commit()
        self.prs = [self.pr(stuck, number=4239, draft=True), self.pr(self.main)]
        with (
            self.exhaust_status_limit(stuck),
            patch("sys.stdout", new_callable=io.StringIO) as output,
        ):
            control.refresh_gate("owner/repo")
        self.assertEqual([sha for sha, _ in self.statuses], [self.main])
        self.assertIn(f"Skipping draft PR #4239 ({stuck})", output.getvalue())

    def seed_status(self, sha, state, description):
        self.statuses.append(
            (
                sha,
                {"context": policy.CONTEXT, "state": state, "description": description},
            )
        )

    def test_draft_failing_for_another_reason_still_fails_the_refresh(self):
        stuck = self.stuck_commit()
        for failure in (
            RuntimeError("GitHub 502"),
            subprocess.CalledProcessError(1, ["gh"], stderr="gh: Validation failed"),
        ):
            with self.subTest(failure=failure):
                self.prs = [self.pr(stuck, number=9, draft=True)]
                with (
                    patch.object(control, "status", side_effect=failure),
                    self.assertRaisesRegex(RuntimeError, r"incomplete: PR #9 "),
                ):
                    control.refresh_gate("owner/repo")

    def test_draft_at_the_limit_with_a_stale_success_during_a_handoff_is_skipped(self):
        self.handoff()
        stuck = self.stuck_commit()
        self.seed_status(stuck, "success", "Handoff complete or approved version bump")
        self.prs = [self.pr(stuck, number=4239, draft=True), self.pr(self.main)]
        with (
            self.exhaust_status_limit(stuck),
            patch("sys.stdout", new_callable=io.StringIO) as output,
        ):
            control.refresh_gate("owner/repo")
        self.assertIn(f"Skipping draft PR #4239 ({stuck})", output.getvalue())
        self.assertEqual(
            [(sha, status["state"]) for sha, status in self.statuses[1:]],
            [(self.main, "pending")],
        )

    def test_head_at_the_limit_with_the_desired_status_is_a_no_op(self):
        self.handoff()
        stuck = self.stuck_commit()
        self.seed_status(
            stuck, "pending", "Waiting for the next-version PR after v1.2.3"
        )
        for draft in (True, False):
            with (
                self.subTest(draft=draft),
                self.exhaust_status_limit(stuck),
                patch("sys.stdout", new_callable=io.StringIO) as output,
            ):
                self.prs = [self.pr(stuck, number=3, draft=draft)]
                control.refresh_gate("owner/repo")
            self.assertNotIn("Skipping", output.getvalue())
            self.assertEqual(len(self.statuses), 1)

    def test_ready_at_the_status_limit_fails_naming_the_pr(self):
        stuck = self.stuck_commit()
        self.prs = [self.pr(stuck, number=77), self.pr(self.main, number=78)]
        with (
            self.exhaust_status_limit(stuck),
            self.assertRaisesRegex(
                RuntimeError, r"incomplete: PR #77 .*push a new commit"
            ) as raised,
        ):
            control.refresh_gate("owner/repo")
        self.assertNotIn("#78", str(raised.exception))
        self.assertEqual([sha for sha, _ in self.statuses], [self.main])

    def test_shared_head_at_the_status_limit_fails_for_its_ready_pr(self):
        stuck = self.stuck_commit()
        for order in ([2, 1], [1, 2]):
            with self.subTest(order=order):
                self.prs = [
                    self.pr(stuck, number=number, draft=number == 2)
                    for number in order
                ]
                with (
                    self.exhaust_status_limit(stuck),
                    self.assertRaisesRegex(RuntimeError, r"incomplete: PR #1 "),
                ):
                    control.refresh_gate("owner/repo")

    def test_shared_head_of_only_drafts_at_the_status_limit_is_skipped(self):
        stuck = self.stuck_commit()
        self.prs = [self.pr(stuck, number=n, draft=True) for n in (1, 2)]
        with self.exhaust_status_limit(stuck):
            control.refresh_gate("owner/repo")
        self.assertEqual(self.statuses, [])

    def test_other_status_failures_also_name_the_pr(self):
        self.prs = [self.pr(self.main, number=91)]
        with (
            patch.object(control, "status", side_effect=RuntimeError("API outage")),
            self.assertRaisesRegex(RuntimeError, r"PR #91 \(" + self.main),
        ):
            control.refresh_gate("owner/repo")

    def test_failures_are_listed_with_an_unambiguous_separator(self):
        first, second = self.stuck_commit(), self.main
        self.prs = [self.pr(first, number=1), self.pr(second, number=2)]
        with (
            patch.object(control, "status", side_effect=RuntimeError("API outage")),
            self.assertRaisesRegex(RuntimeError, r"\) \| PR #2 "),
        ):
            control.refresh_gate("owner/repo")

    def test_draft_with_a_stale_success_is_locked_during_a_handoff(self):
        ready = self.pr(self.main, number=5)
        self.prs = [ready]
        control.refresh_gate("owner/repo")
        self.assertEqual(self.statuses[-1][1]["state"], "success")
        self.handoff()
        self.prs = [{**ready, "draft": True}]
        control.refresh_gate("owner/repo")
        self.assertEqual(
            [(sha, status["state"]) for sha, status in self.statuses[1:]],
            [(self.main, "pending")],
        )

    def test_draft_sharing_a_head_with_a_ready_pr_does_not_change_the_lock(self):
        head = self.handoff()
        self.prs = [
            self.pr(head, policy.branch("1.2.3"), number=1),
            self.pr(head, number=2, draft=True),
        ]
        control.refresh_gate("owner/repo")
        self.assertEqual(
            [(sha, status["state"]) for sha, status in self.statuses],
            [(head, "success")],
        )

    def test_status_lookup_paginates_and_ignores_other_contexts(self):
        matching = {
            "context": policy.CONTEXT,
            "state": "success",
            "description": "ready",
            "creator": {"login": "github-actions[bot]"},
        }
        pages = [
            [{"context": f"check-{index}"} for index in range(100)],
            [matching],
        ]
        with patch.object(control, "api", side_effect=pages) as request:
            control.status("owner/repo", self.pr(self.main), "success", "ready")
        self.assertEqual(request.call_count, 2)
        self.assertIn("page=2", request.call_args.args[1])

    def test_status_history_preserves_creator_and_avoids_exhausted_status_writes(self):
        matching = {
            "context": policy.CONTEXT,
            "state": "success",
            "description": "ready",
            "creator": {"login": "github-actions[bot]"},
        }

        def history_only(repo, endpoint, payload=None):
            self.assertEqual(repo, "owner/repo")
            self.assertEqual(
                endpoint, f"commits/{self.main}/statuses?per_page=100&page=1"
            )
            self.assertIsNone(payload, "Unchanged status must never be posted again")
            return [matching]

        with patch.object(control, "api", side_effect=history_only) as request:
            control.status("owner/repo", self.pr(self.main), "success", "ready")
        self.assertEqual(request.call_count, 1)

    def test_latest_status_is_not_hidden_by_older_matching_status(self):
        older = {
            "context": policy.CONTEXT,
            "state": "success",
            "description": "ready",
            "creator": {"login": "github-actions[bot]"},
        }
        for latest in (
            {**older, "state": "pending"},
            {**older, "creator": {"login": "some-user"}},
        ):
            with (
                self.subTest(latest=latest),
                patch.object(
                    control, "api", side_effect=[[latest, older], {}]
                ) as request,
            ):
                control.status("owner/repo", self.pr(self.main), "success", "ready")
            self.assertEqual(request.call_count, 2)
            self.assertEqual(request.call_args.args[1], f"statuses/{self.main}")

    def test_status_from_another_actor_is_replaced(self):
        matching = {
            "context": policy.CONTEXT,
            "state": "success",
            "description": "ready",
            "creator": {"login": "some-user"},
        }
        with patch.object(control, "api", side_effect=[[matching], {}]) as request:
            control.status("owner/repo", self.pr(self.main), "success", "ready")
        self.assertEqual(request.call_count, 2)

    def test_no_handoff_all_prs_pass_including_forks(self):
        self.prs = [self.pr(self.main), self.pr(self.main, repo="fork/repo")]
        control.refresh_gate("owner/repo")
        self.assertEqual([p["state"] for _, p in self.statuses], ["success"])

    def test_ordinary_pr_behind_main_passes_without_handoff(self):
        self.prs = [self.pr(self.main)]
        self.write("new.txt", "Another merge\n")
        moved = self.commit("Main moved")
        self.git("push", "origin", f"{moved}:refs/heads/main")
        control.refresh_gate("owner/repo")
        self.assertEqual(self.statuses[-1][1]["state"], "success")

    def test_before_tag_all_prs_blocked(self):
        head = self.handoff(tagged=False)
        self.prs = [self.pr(head, policy.branch("1.2.3")), self.pr(self.main)]
        control.refresh_gate("owner/repo")
        self.assertEqual([p["state"] for _, p in self.statuses], ["pending", "pending"])

    def test_only_exact_bump_head_passes_after_tag(self):
        head = self.handoff()
        self.prs = [
            self.pr(head, policy.branch("1.2.3")),
            self.pr(self.main),
            self.pr("a" * 40, policy.branch("1.2.3"), "fork/repo"),
        ]
        control.refresh_gate("owner/repo")
        self.assertEqual(
            [p["state"] for _, p in self.statuses], ["success", "pending", "pending"]
        )

    def test_same_sha_fork_cannot_veto_validated_bump_status(self):
        # The identical Git commit carries the same validated version-only tree.
        head = self.handoff()
        self.prs = [
            self.pr(head, policy.branch("1.2.3"), "fork/repo"),
            self.pr(head, policy.branch("1.2.3")),
        ]
        control.refresh_gate("owner/repo")
        self.assertEqual(self.statuses[-1][1]["state"], "success")

    def test_local_only_tag_cannot_unblock_bump(self):
        head = self.handoff(tagged=False)
        self.git("tag", "v1.2.3", self.main)
        self.prs = [self.pr(head, policy.branch("1.2.3"))]
        control.refresh_gate("owner/repo")
        self.assertEqual(self.statuses[-1][1]["state"], "pending")

    def test_changed_bump_head_is_blocked(self):
        self.handoff()
        self.write("extra.txt", "extra\n")
        changed = self.commit("Unexpected edit")
        self.prs = [self.pr(changed, policy.branch("1.2.3"))]
        control.refresh_gate("owner/repo")
        self.assertEqual(self.statuses[-1][1]["state"], "pending")

    def test_main_bump_unblocks_without_next_tag(self):
        head = self.handoff()
        self.prs = [self.pr(self.main)]
        control.refresh_gate("owner/repo")
        self.assertEqual(self.statuses[-1][1]["state"], "pending")
        self.git("push", "origin", f"{head}:refs/heads/main")
        control.refresh_gate("owner/repo")
        self.assertEqual(self.statuses[-1][1]["state"], "success")
        self.assertFalse(control.ref_exists("refs/tags/v1.2.4"))

    def test_main_movement_blocks_stale_bump(self):
        head = self.handoff()
        self.git("checkout", "--detach", self.main)
        self.write("new.txt", "Another merge\n")
        moved = self.commit("Main moved")
        self.git("push", "origin", f"{moved}:refs/heads/main")
        self.prs = [self.pr(head, policy.branch("1.2.3"))]
        control.refresh_gate("owner/repo")
        self.assertEqual(self.statuses[-1][1]["state"], "pending")

    def test_main_movement_revokes_green_release_even_with_identical_tree(self):
        head = self.handoff()
        self.prs = [self.pr(head, policy.branch("1.2.3"))]
        control.refresh_gate("owner/repo")
        self.assertEqual(self.statuses[-1][1]["state"], "success")

        self.git("checkout", "--detach", self.main)
        self.git("commit", "--allow-empty", "-m", "Main moved without file changes")
        moved = self.git("rev-parse", "HEAD")
        self.git("push", "origin", f"{moved}:refs/heads/main")
        policy.validate_bump(moved, head)
        control.refresh_gate("owner/repo")
        self.assertEqual(self.statuses[-1][1]["state"], "pending")

    def test_tag_alone_fails_closed(self):
        self.git("tag", "v1.2.3", self.main)
        self.git("push", "origin", "refs/tags/v1.2.3")
        self.prs = [self.pr(self.main)]
        control.refresh_gate("owner/repo")
        self.assertEqual(self.statuses[-1][1]["state"], "pending")


if __name__ == "__main__":
    unittest.main()
