# stats

Gauge R&R, process capability and full-factorial experiments (spec 109).

| | |
|---|---|
| Edition | community (the core's since spec 207 step 3.B) |
| Group | quality |
| Depends on | nothing |
| Schema version | 3 |

It came from the old commercial tier with amendment 1 of spec 207 ("what two
or more verticals can use belongs to the core"): measurement system analysis,
capability and designed experiments serve manufacturing as much as any
vertical.

## What is kept, and what is read

A study keeps what it was opened with: the readings, the limits, the factors,
the levels and the responses. Every figure (%GRR, ndc, repeatability,
reproducibility, Cp, Cpk, Pp, Ppk, the histogram, the mean and the effects)
is worked out when the study is read, in decimals, never as a float, and is
never written back. `a_gauge_figure_is_not_a_column` holds the schema to it.

- **Gauge study** (`stats.open`, `MSA-0001`): crossed ANOVA. The
  operator-by-part interaction is pooled when its F is below the 5% critical
  value, as the AIAG MSA manual does; ndc is the truncation of 1.41 × part
  variation / GRR. A missing or repeated cell is refused before a number is
  taken.
- **Capability** (`stats.open_capability`, `CAP-0001`): Cp and Cpk from the
  pooled within-subgroup spread, Pp and Ppk from the overall spread, ten
  equal-width bins. At least one limit, and the lower below the upper.
- **Experiment** (`stats.open_experiment`, `EXP-0001`): a full 2^k from two
  factors to six, every combination the same number of times. The run order
  is a permutation chosen once from the new id and kept on the row.

There is no admin verb: `stats.read` reads, `stats.write` opens.

## Tested

The printed examples, in the unit tests and through the actions in
`tests/it.rs`: the AIAG MSA example (`tests/aiag.txt`, %GRR 27.9, ndc 4, the
sums of squares of Table A 4), the NIST/SEMATECH capability example (Cpk
0.6667) and the DTU 2^3 textbook example (the seven effects). An unbalanced
study or experiment is refused and leaves no hole in its number series.
