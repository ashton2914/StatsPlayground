# Design of experiments

Select **DOE** between **Graph** and **Analysis** in the menu bar. Choose **New DOE** to add a file such as `DOE 1.spdoe` to Content and open its editor in the main workspace. Use the pencil beside its name to rename it. Select any design in Content to resume editing. In v5 projects the design files are stored inside the project. Legacy builds without project persistence keep designs only for the current session.

The editor shows settings and a live preview side by side, stacking them in narrow workspaces. **Create table** opens a separate run sheet. Editing or deleting a design leaves previously created tables intact.

Enter one factor per line, for example:

```text
Temperature: 120, 150
Pressure: 2, 4
Material: ABS, PC
```

Use ascending numeric levels or distinct text labels within a factor. The last text level is the reference for effect coding. Use numeric bounds for continuous designs. The preview shows at most 100 rows rounded to six significant digits. **Create table** writes the full design to a new table with numeric and text columns at their original precision. Record measurements in Y. Run is the execution order and Standard records the original order before randomization. Each replicate occupies one block. Reuse the same seed and inputs to reproduce the design.

## Coverage and limits

| Family | Available designs and checks |
| --- | --- |
| Factorial | Mixed-level full factorial and regular two-level fractions with 3–12 factors. Select the smaller or larger catalog plan where available. Resolution describes the base fraction before augmentation. |
| Screening | Numeric definitive screening via projected conference matrices, sign reversal and a center. The starting designs have 13, 17 or 25 runs for 3–6, 7–8 or 9–12 factors. |
| Response surface and mixtures | Full-cube CCD with rotatable or face-centered axial points and Box–Behnken for 3–7 factors. Check physical limits before running a rotatable CCD. Simplex lattices of degree 2–6 use component names only and sum to one. |
| Custom | Candidate grid from user-specified levels. The main-effects D search selects distinct rows with greedy initialization and up to 30 improving point exchanges. This local optimum search has no global guarantee. Limit 256 selected rows and 65,536 candidate-by-run pairs. |
| Restricted randomization and robustness | Randomized complete blocks, split plots with one hard-to-change first factor and Taguchi L8 crossed with one two-level noise factor. Keep Plot groups together. |
| Space filling and special designs | Seeded Latin hypercube and one-factor-at-a-time designs. The seed controls point generation even when run shuffling is off. |
| Evaluation and augmentation | Add centers, replicates or a full or first-factor foldover before creating a table. A warning flags a redundant foldover. Existing tables are left intact. |

Each design supports up to 12 input factors, 16 main-effect columns and 4,096 runs. These tools plan experiments. They do not fit measured responses or augment an imported historical table.

## Reading the diagnostics

The rank and D criterion describe the coded treatment matrix X. D equals det(XᵀX)^(1/p) divided by the run count, where p is the number of columns. Compare only designs with equivalent model and coding. Surface designs use full quadratic models, mixtures use a linear model without an intercept and other families use main effects with an intercept. Block and plot effects are excluded.

The alias list checks absolute correlation one between nonconstant centered main effects and two-factor products. It omits partial aliasing and higher-order words. Power is a two-sided normal test at α = 0.05 for each coded coefficient using the supplied β/σ and the diagonal of (XᵀX)⁻¹. It assumes independent normal errors and known σ. For ±1 coding, the high-minus-low effect is 2β. Power is omitted for singular, split-plot and mixture models.

Run `npm run test:doe`, `npm run test:doe:ui` and `npm run build` to verify the implementation.
