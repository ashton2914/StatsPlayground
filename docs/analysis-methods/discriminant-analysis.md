# Discriminant Analysis

Choose a nominal or ordinal group and continuous predictors in **Analyze > Multivariate > Discriminant Analysis**. This is supervised classification, not clustering. Rows with missing predictors are excluded. Rows with complete predictors but no group receive predictions, never accuracy credit.

LDA uses a common within-class covariance (N − G denominator). QDA estimates each class covariance separately (nᵍ − 1 denominator), requiring more observations than predictors per group. Singular fits are rejected without regularization. The Gaussian log score includes log prior, the log determinant and squared Mahalanobis distance. The common quadratic term cancels for LDA. QDA subtracts half the class-specific quadratic form from the displayed function. The largest posterior wins; exact ties favor the first displayed class.

Equal priors are the default. Empirical priors use training frequencies; custom probabilities must match labels exactly and sum to one. Leave-one-out or seeded stratified K-fold validation refits the model within each training fold. If any fold fails, the full fit remains visible without partial validation metrics. Confusion rows are actual classes, columns are predicted classes.

LDA displays up to two canonical axes with eigenvalues. With only one direction the vertical coordinate is the winning posterior. QDA shows original predictors instead. Colors denote predicted classes and marker size represents the winning posterior.
