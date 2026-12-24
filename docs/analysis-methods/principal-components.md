# Principal Component Analysis

In **Analyze > Multivariate > Principal Component Analysis**, choose at least two continuous variables. Only complete, finite rows are fitted. Row IDs link scores back to the worksheet. Constant variables must be removed explicitly.

The count beside **Run PCA** covers the full worksheet before incomplete rows are excluded. Table filters do not apply. Under **Scaling**, **Standardize variables** (correlation PCA) subtracts the mean and divides by sample standard deviation. Use it when units differ. **Center only** (covariance PCA) keeps original units, so larger-scale variables can dominate. For the resulting matrix Z = U D Vᵀ, each eigenvalue is d²/(N−1). Open **Details** for numerical rank, eigenvalues and the scree chart.

**Findings** distinguishes components retained in the model from the two shown on screen. The shared X and Y selectors change both plots and the summary, not the fit. For each displayed component the summary lists up to two nonzero correlations with the largest absolute values, retaining their signs. These are clues to interpretation, not automatic labels for underlying factors. Hover over a score for the worksheet row ID or a loading for the full variable name. Enable **Show symmetric biplot** to combine both views on symmetric coordinates.

By default, retain the smallest number of components explaining at least 95% of variance. This is a descriptive target, not evidence that the retained count is optimal. A fixed count cannot exceed numerical rank. Collinear inputs remain in the analysis; zero directions cannot be retained.

Coefficients V define the scores ZV. Correlation loadings measure each original variable's correlation with those scores. The symmetric biplot uses U√D for rows and V√D for variables; their product reconstructs the retained approximation. Joint sign flips do not change the fit. Equal eigenvalues can yield different bases of the same subspace. Two-axis plots require two retained components.
