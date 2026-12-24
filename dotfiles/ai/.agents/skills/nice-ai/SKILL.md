---
name: nice-ai
description: Use before writing, changing or judging any text meant to be read by an AI, for example a skill, an instruction file or a brief for another agent. Also use when a skill did not load when it should have, or loaded when it should not.
---

# nice-ai

In a text for an AI, say what to do and how to do it. Spell out what can never reach its reader's context by itself: the wishes on how things should be done and shaped, the nuances and preferences. What the reader can find in the thing itself, its documents or its tools' help stays out.

Write in general terms that hold for every situation the text covers, never for the case that brought it up.

## Goals and reasons

Leave out the goal of the text, the reasons for its rules and the reasoning that led to them, except a goal or a reason that serves. A goal or a reason serves when you can name a situation where an agent that has the text without it would do something other than what I want.

To test a goal or a reason, remove it and name such a situation. If you cannot name one, leave it removed. If you can, look for an instruction that would cover that situation and all those like it. If you find one, write it in place of the goal or the reason. If you find none, put the goal or the reason back.

## Principles, not lists of cases

State the principle rather than listing its cases. When a skill is a list of cases to maintain, rewrite it around the principle that its cases share.

To test a list, picture a situation it does not name. If the text gives its reader no way to decide that situation without a new line in the list, replace the list with the principle.

When an example earns its place, mark it as one, with "for example" before it or "etc." after it.

## The description

Name the moments that call for the skill by what is going on, not by the words someone might use to ask for it. Phrases in a description are examples of the intent, not a list to match.

Name every moment the skill is needed, including those where nobody asks for it and the work alone calls for it.

Give a skill one job, and its description the moments of that job only.

Promise nothing the body does not hold, and leave out no moment the body covers.

The description holds the moments that call for the skill and nothing else. What the skill does or holds stays in its body. Instead of naming a moment when the skill must not load, narrow the moments that call for it.

To test a description, take each part of it and ask whether it names a moment when the skill is needed. If it does not, remove it.

## The body

Check every sentence against what I actually want.

Write the behaviour you want as an instruction to follow, not as a description of that behaviour.

Remove a rule nobody can explain. Give me the explanation of a rule when I judge the text.

Keep out what changes often. The current state of something is not a rule: the text holds what stays true while the details move.

A rule a tool can enforce, such as a linter or a check, goes into that tool rather than into the text.

A rule that stays in the text gets a test the agent runs on what it wrote or did, whenever an agent could follow the rule and still be unsure whether its work obeys it. A test is a short procedure in words that ends in a yes or a no, for example "remove the word; if the sentence still says the same thing, leave it removed". To test a rule, picture an agent that has just followed it and wonders whether its work obeys. If the text gives it no procedure that settles the question, write one.

Bring nothing of your own into the text without saying so. A rule I did not ask for is marked as yours until I settle it.

## Its place among the others

A text sits among others. Look at what happens at its borders. Give a need that falls between two texts to one of them. Write a fact in one text only.

What an agent must follow lives where it is sure to be read, not in a document beside it.

A text covers one area. Its name says which, and its first lines say so when the area is narrower than the name suggests.

A text meant for all my work stays free of what belongs to one kind of work. A text others can read does not depend on texts only I have.

## Writing it with me

Show me the whole text when I judge it, never an excerpt. Keep what I chose word for word, and do not change what I settled unless I ask.
