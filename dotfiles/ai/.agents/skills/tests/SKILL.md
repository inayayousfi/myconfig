---
name: tests
description: Use whenever testing comes up, before deciding whether to write a test, while writing, changing or judging one, and when a test fails.
---

# tests

A test exists to show that a real behavior holds, and to keep showing it while the code changes. Tests need a firm frame: a bad test costs as much as a missing one, because it passes while the code is wrong or fails while the code is right.

## No tautological tests

A tautological test passes because of how it is written, not because the code is right. It computes the expected result the same way the code does, checks that a mock returns what it was given, or asserts whatever the code returns today. It cannot fail on a real defect. Never write one.

The expected result comes from outside the code, for example from what I need, a requirement, a reference or a property that must hold. Code shows what happens now, not what should happen.

## Test whole pieces of logic

Test a piece of logic that matters, as a whole. The unit is what a behavior needs: not the nearest function, and not always the whole program. A calculation that stands on its own is tested directly. A behavior that spans several steps is tested through those steps, because steps that pass apart do not show that they work together. A helper that matters to no behavior on its own gets no test of its own.

Test through the path the behavior really takes. When loading, wiring, startup or deployment is part of the behavior, go through it.

## Without mocks

Prefer tests that run the real code with no mock. They check what really happens. A mock is a last resort for what cannot run in a test, and the test says what the mock leaves unchecked.

A test without mocks can take generated inputs. State a property that holds for every valid input and let the inputs be generated: fuzzing finds the cases nobody thought of. Hand-picked cases come in addition, for the behaviors that matter most and for the bugs already met.

## Decide whether a test is worth it

Decide before writing test code. A code change is not by itself a reason for a test. Say in one sentence what behavior each test protects that nothing else already protects. When no test is worth writing, say why and stop: no test is as valid an outcome as a good one, and "no test needed" is not "verified".

A check that was useful once is not a test worth keeping. Keep a test when the behavior it protects is worth maintaining it.

## Write it

Valid inputs and their results come first. Errors and edge cases come with a reason in the behavior or in real use.

Assert the result and the lasting state where they matter, not internal calls or intermediate values: changing the inside while keeping the behavior must not break the test.

Isolate the test's state before it starts. A test never changes my live configuration or my work, and its cleanup removes only what it created.

## When a test fails

A failing test is a finding about the code until shown otherwise. Fix the code, or show that the expectation was wrong. Never weaken a test to make it pass.

## Report

Say which behaviors the tests exercised, the results and the limits. When a test cannot run, name the behavior left unchecked instead of reporting an easier check that passed. Counts, coverage or compiling say nothing about what was verified.
