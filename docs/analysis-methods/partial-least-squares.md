# Partial Least Squares

Use **Analyze > Multivariate > Partial Least Squares** for continuous responses. Assign distinct continuous columns to X and Y. Only complete X/Y rows train the model. Complete X with any missing Y gets predictions only. Incomplete X rows are excluded. A non-finite value is treated as unavailable.

NIPALS centers each block and optionally divides each column by its sample SD. It finds successive unit X weights from the dominant direction of the residual X–Y cross-product, then deflates both blocks by regression on the X score. Coefficients and intercepts predict in original units. VIP is the square root of the predictor count times the weighted mean of squared unit weights, weighted by the Y sum of squares explained per component. It is not a significance test.

Choose a fixed count or the smallest count minimizing cross-validation MSE up to the specified maximum. Use seeded K-fold or leave-one-out validation. Each fold fits all preprocessing and factors on training rows only. Scaling Y weights errors in training-fold SD units; otherwise large-unit responses can dominate. RMSECV always uses original units. Selection and evaluation on the same folds describe tuning performance, not independent validation. Training R² and RMSE are in-sample.

Reduce the component limit when training rank or covariance is exhausted. Constant training columns and nonconvergence stop the fit. Validation is limited to four million row-fold entries and PLS to 80 million weighted operations (rows × total columns × (folds + 1) × maximum components²). No rows are silently sampled. PLS-DA, SIMPLS, nested CV and prediction intervals are not included.
