+++
id = "stats.studies"
module = "stats"
lang = "en"
title = "Gauge studies, capability and experiments"
screens = ["stats.studies", "stats.msa", "stats.capabilities", "stats.capability", "stats.experiments", "stats.experiment"]
asks = ["open a gauge study", "read a capability index", "read a factorial's effects"]
+++
A **gauge study** measures the same parts, by the same operators, more than once. A **capability study** compares a characteristic with its limits. An **experiment** is a full factorial: every combination of the factors, the same number of times.

## How to do it
1. Press **Open a study**. Write one reading on each line: operator, part, repeat, value. Such as `A, 1, 1, 0.29`.
2. Open the study. Read %GRR and the number of distinct categories. Under 10 is acceptable, up to 30 is conditional, and above that is not.
3. For capability, write the limits and one value on each line. Read Cp, Cpk, Pp, Ppk and the histogram.
4. For an experiment, write the factors, such as `A, B, C`, and one run on each line: the response, then −1 or 1 for each factor. Read the mean and the effects.

## Good to know
- The figures are worked out when you open the study. They are not stored.
- The runs of an experiment are put into an order once, when it is opened, and that order stays.
- A factorial here is a full 2^k, from two factors up to six. A missing combination is refused.
