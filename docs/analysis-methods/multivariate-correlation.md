# Correlation Analysis

Open **Analyze > Multivariate > Correlation Analysis** and choose 2–64 distinct continuous variables. Read the scatterplots alongside the coefficients: outliers or curved relationships can make a single coefficient misleading. Association does not establish causation.

New studies preselect the first two eligible measurements, skipping likely identifiers named `ID`, `Sample`, `Row_ID` or `Sample_ID` (including case and separator variants). The dialog lists these candidates. Select one explicitly if it represents a meaningful variable such as run order. Editing a saved study preserves its selections. A perfect correlation alone never marks a column as an ID.

Read Pearson r with its confidence interval and pair count. Pairwise inference shows two-sided p-values, with a separate adjusted column only for Holm. Very small positive p-values below 0.0001 use scientific notation. For clamping force per N·m, use **Fit Y by X** with force as Y and torque as X. The linear slope estimates the change in mean force per unit torque; r is unitless.

**Complete pairs** omits missing and non-finite values separately for each pair. Check the count matrix before comparing coefficients: different rows can contribute to each cell, and the matrix need not be positive semidefinite. **Complete rows** uses only rows valid across all selected variables. Neither option imputes data.

| Method | Association | Two-sided inference for zero association |
| --- | --- | --- |
| Pearson r | Linear | Student t with N − 2 degrees of freedom under independent bivariate normal observations |
| Spearman ρ | Monotonic | Pearson on average ranks, approximate t test |
| Kendall τ-b | Concordance adjusted for ties | Tie-corrected normal approximation without continuity correction |

Coefficients need at least two valid pairs and variation in both variables. Tests need at least three pairs. Rank approximations can be unreliable with few observations or many ties. Pearson intervals use Fisher's z for N > 3; perfect correlations display the limiting endpoint. Rank intervals are not provided.

The decision threshold is one minus the confidence level as a fraction. Holm adjusts across all distinct planned pairs, including unavailable comparisons in the family size. Intervals are individual, not simultaneous. A statistically significant result need not matter in practice.

Scatterplots use up to 500 systematically selected rows, then omit invalid pairs. Changing the displayed variables does not change the analysis. Statistics use all eligible observations. Requests exceeding 100,000 rows, 2 million numeric cells or 20 million rows × variables² are rejected rather than silently sampled.
