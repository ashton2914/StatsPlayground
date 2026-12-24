# Multivariate analysis

Select a worksheet and open **Analyze > Multivariate**. Choose the method by the question you need to answer:

| Question | Method | Inputs |
| --- | --- | --- |
| Which variables move together? | [Correlation Analysis](multivariate-correlation.md) | Two or more continuous variables |
| Can fewer components summarize the observed variation? | [Principal Component Analysis](principal-components.md) | Continuous variables; correlation or covariance basis |
| Can correlated predictors predict continuous responses? | [Partial Least Squares](partial-least-squares.md) | Separate continuous X and Y columns |
| Which group is most likely? | [Discriminant Analysis](discriminant-analysis.md) | Continuous predictors and a categorical group |
| What latent structure explains shared variation? | [Factor Analysis](factor-analysis.md) | At least three continuous variables and an explicit factor count |

Use **Edit inputs** to change the study. Saving a project retains column identities and settings, not computed results. A live report embed recomputes from the source worksheet. If a column was replaced, reselect it; matching its name alone is not enough. Plots are report views, not editable Graph Builder documents.

The worksheet snapshot accepts at most 64 numeric columns, 100,000 rows and 2,000,000 numeric cells. Larger inputs require explicitly selecting a smaller study. No fitting subsample or imputation is applied. Check excluded rows, prediction-only rows and validation status before interpreting a result. Training accuracy and error are not estimates of held-out performance.

Analysis uses the source worksheet, not the Table or Graph Builder view filter. To restrict the population, create a worksheet containing only the desired rows before fitting.

These workflows cover core methods, not every option or default of other statistical packages. See the linked guides for numerical conventions and limitations.
