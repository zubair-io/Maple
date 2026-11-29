"""The handoff status refresh at GitHub's per-commit status limit, for drafts and ready PRs."""

import io
import subprocess
from unittest.mock import patch

import release_control as control
import release_handoff as policy
from test_release_handoff import GitFixture


class StatusLimitTests(GitFixture):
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
