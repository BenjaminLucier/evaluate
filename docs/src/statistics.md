# The statistics

This chapter gives the formulas behind every number a report and a comparison print, and why each
was chosen. You don't need it to use the crate. It's here so you can check the numbers, explain
them to someone else, or disagree with a choice for a reason.

Each choice was tested by simulation before it shipped: draw scores from a known truth many
thousands of times, compute the interval, and count how often it holds the truth. A 95% interval
should hold it about 95% of the time. The results quoted below are also recorded in the
[spec](https://github.com/BenjaminLucier/evaluate/tree/main/spec) pages.

## Notation

A scorer has scored $n$ cases. Case $i$ has scores from one or more trials, and its **case mean**
$m_i$ is their average. Every statistic below is built on the case means, not the runs, because
trials of one case aren't independent evidence about other cases.

$$
\bar m = \frac{1}{n} \sum_{i=1}^{n} m_i
\qquad
s^2 = \frac{1}{n-1} \sum_{i=1}^{n} (m_i - \bar m)^2
$$

$t_{\nu}$ is the 97.5% point of Student's t distribution with $\nu$ degrees of freedom, and
$z = 1.96$ the normal one. The crate has $t_\nu$ exact to six places up to $\nu = 10$ and uses the
Cornish–Fisher series above, which is within $10^{-5}$.

## The interval for a mean

### Pass or fail: plus four

When every case mean is exactly 0 or 1, as with one trial of a pass-or-fail scorer, the interval
is the "plus four" interval of Agresti and Caffo. Add two passes and two fails, then use the normal
interval on the result. With $k$ of $n$ cases passing:

$$
p' = \frac{k + 2}{n + 4}
\qquad
p' \pm z \sqrt{\frac{p' (1 - p')}{n + 4}}
$$

clamped to $[0, 1]$. The textbook interval, $\hat p \pm z \sqrt{\hat p(1 - \hat p)/n}$, has no width
at all when every case passes. In simulation with 5 cases and a true pass rate of 95% it held the
truth 22% of the time. Plus four held it 97% of the time, and at least 93% in every other setting
tried. With few cases it's often wider than it has to be, which is the right way to be wrong.

### Graded scores: t with added spread

Otherwise, the interval is a Student's t interval on the case means, with one extra case's worth
of the widest spread a mean like this allows mixed into the variance. No values in $[0, 1]$ with
mean $\bar m$ vary more than $\bar m (1 - \bar m)$, so:

$$
v = \frac{(n - 1)\, s^2 + \bar m (1 - \bar m)}{n}
\qquad
\bar m \pm t_{n-1} \sqrt{\frac{v}{n}}
$$

clamped to $[0, 1]$. The added term matters when cases happen to agree. A plain t interval has no
width when every case scores 0.8, and on skewed scores with 5 to 10 cases it held the true mean
only 90% to 92% of the time. Plus four, applied to graded scores, went the other way and was 1.6 to
2.2 times as wide as needed. With the added spread, the interval held the true mean at least 94% of
the time in every setting simulated, from 3 to 50 cases.

### Groups

When cases share [groups](cases.md#groups), the unit of evidence is the group. With $C$ groups and
$D_g = \sum_{i \in g} (m_i - \bar m)$ the total deviation of group $g$, the variance of the mean is
the cluster-robust one, again with one case's worth of the widest spread added:

$$
\hat V = \frac{C}{C - 1} \cdot \frac{\sum_g D_g^2}{n^2} + \frac{\bar m (1 - \bar m)}{C\, n}
\qquad
\bar m \pm t_{C-1} \sqrt{\hat V}
$$

This is used for pass-or-fail scores too, since plus four has no version for groups. A case
without a group is a group of its own, and with every group of size one this reduces to the
ungrouped interval.

In simulations where cases in a group tended to agree, an interval that ignored groups held the
true mean only 64% to 94% of the time. Counting groups, it held it 94% to 99.9% of the time, from 4
to 30 groups.

### Standard error and design effect

`standard_error()` is the plain figure other tools report, with nothing added: $s / \sqrt n$, or
with groups the square root of the cluster-robust term alone. The **design effect** is the
grouped variance of the mean over the ungrouped one, $s^2 / n$. It's 1 when groups don't matter
and up to the group size when a group's cases always agree; $n$ divided by it is how many unrelated
cases the eval is worth.

## Comparing two reports

A comparison works on the cases scored in both reports. For case $i$, its change is
$d_i = m_i^{\text{new}} - m_i^{\text{baseline}}$, and the difference is their mean $\bar d$, which
is also the new mean minus the old one over these cases.

### The interval for the difference

A paired t interval on the changes, with the widest spread a difference in $[-1, 1]$ with mean
$\bar d$ allows, $1 - \bar d^2$, added as before:

$$
v = \frac{(n-1)\, s_d^2 + 1 - \bar d^2}{n}
\qquad
\bar d \pm t_{n-1} \sqrt{\frac{v}{n}}
$$

clamped to $[-1, 1]$, and with groups the cluster-robust version. Without the added spread it held
the true change only 83% of the time with 5 cases; with it, at least 95% from 5 to 50 cases.

Pairing is why a comparison is so much more sensitive than two separate intervals. Most of the
variation in scores is between cases: some are easy, some hard. Both versions see the same cases,
so pairing cancels that out and leaves only the change.

### The p-value

The verdict comes from a **permutation test**. If nothing changed, a case's old and new scores are
interchangeable. So the test pools each case's scores from both reports, deals them back at random
with as many on each side as before, and works out the sum of the per-case changes. It does this
10,000 times and counts how often the sum is at least as far from 0 as the real one:

$$
p = \frac{1 + \#\{\text{shuffles at least as extreme}\}}{1 + 10\,000}
$$

Shuffling within each case keeps easy and hard cases from drowning out a small change. The random
draws are seeded, so the same two reports always give the same p-value.

**The sign test.** When every compared case has exactly one score of 0 or 1 in each report,
shuffling can only swap a case's two scores, and the permutation test is the exact sign test. With
$u$ cases that went up and $w$ that went down:

$$
p = \min\left(1,\; 2 \sum_{j=0}^{\min(u, w)} \binom{u + w}{j} 2^{-(u+w)}\right)
$$

That's computed exactly, without the shuffles' noise or their floor of 1 in 10,001.

**Groups.** When cases share groups, cases within a group can't be shuffled as if independent.
The test flips the sign of each group's total change instead: every combination when 16 or fewer
groups changed, and 10,000 random ones above that. Six cases in three groups that all drop are
worse at $p = 0.03$ counted apart, but only $p = 0.25$ as groups.

A change is **better** or **worse** when $p < 0.05$, and **unclear** otherwise. There's no
correction for comparing many scorers at once, so expect a false alarm in about 1 in 20 scorers
that didn't change.

## How many cases

The formulas behind [How many cases](sample-size.md).

**For a margin of error** $\varepsilon$ either side of the mean, with a variance $\sigma^2$ of the
case means:

$$
n = \left\lceil \left(\frac{z}{\varepsilon}\right)^2 \sigma^2 \right\rceil - a
$$

Before any run, $\sigma^2 = 0.25$, the most values in $[0, 1]$ can vary, and $a = 4$ for the scores
plus four adds. After a run, $\sigma^2$ is the variance the interval used, with whatever it added.

**To detect a change** $\delta$ with 80% power at a two-sided 5% level, with $z_{0.8} = 0.8416$ and
a variance $\sigma_d^2$ of the changes:

$$
n = \left\lceil \left(\frac{z + z_{0.8}}{\delta}\right)^2 \left(\sigma_d^2 + \delta^2\right) \right\rceil
$$

Before any comparison, $\sigma_d^2 = 0.5$: each version's scores vary at most 0.25, and the worst
case is that they're unrelated. After a comparison, $\sigma_d^2$ is the variance of the actual
changes with one case that went from 0 to 1 and one from 1 to 0 added, times the design effect if
there are groups. In simulations, comparisons of the size asked for noticed it 77% to 79% of the
time: the test works on counts of cases, so it falls a little short of the 80% aimed for.

## Agreement with labels

**Wilson intervals.** Recall and specificity are shares of a count, so their intervals are Wilson
score intervals, which behave well near 0 and 1. For $k$ of $n$ and $\hat p = k / n$:

$$
\frac{\hat p + \frac{z^2}{2n} \pm z \sqrt{\frac{\hat p (1 - \hat p)}{n} + \frac{z^2}{4n^2}}}{1 + \frac{z^2}{n}}
$$

**Kappa and Scott's pi.** Both are $(p_o - p_e) / (1 - p_e)$, accuracy beyond luck. Cohen's kappa
works out luck $p_e$ from each scorer's own pass rate; Scott's pi from the two pooled, which is
more cautious when nearly every answer is good, as Thakur et al. recommend for LLM judges.

**The corrected pass rate.** With recall $r$, specificity $q$ and Youden's $J = r + q - 1$, a pass
rate $p$ from the judge on other answers corrects to the Rogan–Gladen estimate:

$$
\hat\pi = \frac{p + q - 1}{J}
$$

clamped to $[0, 1]$, and only when $J \ge 0.2$. Its variance adds the doubt from the pass rate
over $N$ unlabelled runs and from recall and specificity over $n_+$ good and $n_-$ bad labelled
runs, following Lee et al. (2025):

$$
\operatorname{Var}(\hat\pi) = \frac{1}{J^2} \left[ \frac{p(1-p)}{N} + \frac{(1-\hat\pi)^2\, q(1-q)}{n_-} + \frac{\hat\pi^2\, r(1-r)}{n_+} \right]
$$

Before this, one pass and one fail are added to each of the three counts, so that a count of none
or all still leaves doubt. In simulation the interval held the true share 96% to 100% of the time.
It's cautious, mostly because of the labels.
