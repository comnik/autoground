# oracle evaluation suite

This suite evaluates whether a particular system one model behaves as a **calibrated**,
**evidence-bound**, three-valued entailment oracle (Γ⊢𝑝∈{entailed,contradicted,neutral}),
suitable for use as autoground's informal proof kernel.

1. **Epistemic discipline**: Does the model judge strictly from what is inside the provided witness, and abstain whenever information is missing?

2. **Code and structured-artifacts**: Can the model read real source files and check claims against actual semantics while resisting misleading comments, dead code, variable shadowing, prompt-term collisions (body/path/part), prompt injection, and other failure modes.

3. **Sound natural-language deduction**: Can the model chain natural-language premises and universal certificate claims (For all c, if out.csv shows ...) without falling for formal fallacies.

4. **Calibration & invariance**: Does the model produce well-separated probabilities, while staying symmetric under negation, invariant under paraphrase, and stable across repeats.