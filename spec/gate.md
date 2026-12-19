---
code: [src/gate.rs]
tests: [tests/gate.rs]
---
# Gates

Decide from a comparison with a baseline whether a check in CI passes.

## How it works
A gate lists what a comparison has to show. By default every scorer has to compare every case,
have no errors in the report and not get worse. An error budget lets a share of runs fail, a margin
lets the mean drop by a set amount, and uncompared cases can be allowed. Checking returns every way
a scorer fell short, one per line when printed. Exit codes are up to the caller.

## Rules
- Metadata keys the gate is told must be the same are checked first, in the order given. A key
  that differs from the baseline's, or that only one of them has, fails.
- Each scorer of the comparison is checked, in its order. Metrics aren't.
- A scorer that compared no case fails, even when uncompared cases are allowed.
- Without a margin, a scorer fails when its verdict is worse.
- With a margin, a scorer fails when the low end of its difference's interval is below minus the
  margin, whatever its verdict.
- A scorer fails when any case wasn't compared, unless that is allowed.
- A scorer fails when more than the budget's share of the report's runs ended in errors for it,
  counting all its cases. The budget is 0 by default.
- Every breach is listed, so a scorer can fail in several ways at once.

## Not obvious
- A judge's model changes its verdicts a great deal: the same outputs can go from 42 of 42 to 11 of
  41 passing. Requiring its metadata to be the same keeps that from reading as a regression.
- Errors are left out of the comparison, so a gate that only looked for worse would pass an outage.
  That is why errors and uncompared cases fail by default.
- A margin is stricter as well as looser. A drop that is surely real but smaller than the margin
  passes. A comparison of too few cases fails even if nothing changed, because it can't show that
  any drop is small. This is a non-inferiority test.
- The field's CI gates are thresholds on a mean, a pass rate or a share of failed cases. None of the
  ones surveyed test the change or count errors apart.
