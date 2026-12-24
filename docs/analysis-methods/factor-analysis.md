# Exploratory factor analysis

Choose **Analyze > Multivariate > Factor Analysis** and select 3–64 distinct continuous columns. Only complete finite rows enter the sample correlation matrix. More rows than variables and a well-conditioned positive-definite matrix are required. Remove constants or redundant columns rather than substituting a repaired matrix.

Start with one factor. Use the scree bend, eigenvalues above one and subject knowledge to revisit the count. These are not significance tests. With p variables and k factors, degrees of freedom are `((p-k)^2-p-k)/2`; negative values are rejected.

Unlike PCA, this models shared variation separately from variable-specific variance. Initial communalities are squared multiple correlations. Maximum likelihood diagonalizes the uniqueness-whitened correlation matrix, subtracts one from retained roots, and updates uniquenesses from the fitted loadings. Principal axes iterate on the correlation matrix with communalities on its diagonal. Both stop at maximum absolute uniqueness change below 1e-8 or 2,000 iterations. Uniqueness at or below 1e-6 or within 1e-10 of one stops estimation with a boundary warning. Do not interpret provisional scores or loadings as a valid fit.

Positive degrees of freedom alone do not guarantee identification. A converged solution must also have locally identifiable uniquenesses: the elementwise square of the projection onto the complement of the loading space must have full numerical rank (relative tolerance 1e-10).

Only converged interior ML fits with positive degrees of freedom show the Bartlett-corrected approximate chi-square test. It assumes independent multivariate normal observations; small p-values indicate lack of fit. Examine off-diagonal residuals as well.

Kaiser-normalized orthogonal Varimax uses relative tolerance 1e-8 and at most 500 iterations. A single factor needs no rotation. Signs and ordering can differ across tools. Each column's squared loadings sum is divided by summed communalities for common variance and by p for total variance. Regression scores are estimates `Z B`, where `R B = L` uses final loadings. Scores retain source row IDs and are not observed latent values.
