---
name: prevent
description: Use when I correct you, repeat myself, or show that something went wrong or slowed us down for no reason; when the same mistake shows up a second time, in the work or in how an agent behaved; when I ask, in any words, how we could have done better or lost less time; and at the end of a long session, to look back at what got in the way.
---

# prevent

A mistake that happened twice will happen again unless something makes it hard. A note asking to be careful is the weakest fix.

Find where the mistake became possible, then pick the strongest fix that fits, in this order:

1. **Shape**: change the structure so the mistake cannot be expressed.
2. **Types**: make the wrong state unrepresentable.
3. **A check that runs by itself**: a lint, a test, a validation, a guard that blocks the action.
4. **Text**: a rule in the project's documents, or in a skill when the mistake is in how agents work.

Go down the list only when the stronger fix costs more than the mistake does, and say why.

Fix for the agent that will come next: it sees only the files it opened, copies the nearest example, and takes the shortest path that works. Remove the old ways and dead code it would copy. A new check proves itself by failing on a real past instance of the mistake.

When the fix is text, write the behavior wanted, not the mistake: naming the wrong behavior makes it more likely. Put it where the agent will read it at the moment the mistake would happen.

## Look back

When I ask how we could have done better, and at the end of a long session, look back at what got in the way: where I corrected you, repeated myself or had to steer, and where we lost time for nothing. Most of it does not deserve a fix. Pick the few that cost the most and are likely to come back, and propose a fix for each.

## Prune

A rule that no longer prevents anything still costs reading. When I move to a newer model, go through the agent setup and propose cutting each rule the model now follows without being told. Test a doubtful rule by running the model without it on the situation it was written for.

Changes to my agent setup, its skills and instructions, are an answer I judge: propose them and wait for my word.
