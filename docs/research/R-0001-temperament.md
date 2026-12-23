# R-0001 — Does deference change the offered tools?

Status Concluded. [Results](../experiments/E-0001-temperament.md). Related decisions [0015](../decisions/0015-temperament.md) and [0010](../decisions/0010-preference-crate.md).

## Question and hypothesis

With one eligible tool in a fixture corpus, deference 1 should offer only that tool. Deference 0 should preserve normal discovery. The style block should remain independent of selection.

## Method

Use the same prompt twice via replay on thread 2 in a disposable state. Hold the style, endpoint, model, grants, trace file and input constant. Compare tool names sent to the scripted Responses endpoint, recorded choice, style digest and context digest. Request dataset_catalog in both arms and inspect actual attempt counts. Use one run per endpoint setting because both extremes and the singleton choice are deterministic. The preceding sampler test and single-arm smoke check were exploratory.

## What would change our minds

Fail if a digest that should be held constant changes, if the sampled tool is absent, if other tools remain available in that arm or if the neutral arm is restricted.

## Threats to validity

A scripted responder cannot establish model compliance, usefulness, transfer, or effects on claim accuracy. A singleton corpus does not test competitive selection.
