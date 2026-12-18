# Principal Component Analysis

In **Analyze > Multivariate > Principal Component Analysis**, choose at least two continuous variables. Only complete, finite rows are fitted. Row IDs link scores back to the worksheet. Constant variables must be removed explicitly.

**Correlation** subtracts the mean and divides by sample standard deviation. Use it when units differ. **Covariance** centers only, so larger-scale variables can dominate. For the resulting matrix Z = U D Vᵀ, each eigenvalue is d²/(N−1). The scree chart orders these from largest to smallest.

By default, retain the smallest number of components explaining at least 95% of variance. This is a descriptive target, not evidence that the retained count is optimal. A fixed count cannot exceed numerical rank. Collinear inputs remain in the analysis; zero directions cannot be retained.

Coefficients V define the scores ZV. Correlation loadings measure each original variable's correlation with those scores. The symmetric biplot uses U√D for rows and V√D for variables; their product reconstructs the retained approximation. Joint sign flips do not change the fit. Equal eigenvalues can yield different bases of the same subspace. Two-axis plots require two retained components.
