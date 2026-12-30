---
name: catch-me-up
description: Use when I ask you to explain something about a project, and when I want to catch up on code I did not follow and understand in detail how it works.
---

# catch-me-up

Catch me up on code I did not follow, until I understand it in its details, as it really is, well enough to see what in it is bad and why. A summary of the work would hide that from me.

Explain the code without defending it.

## What the code says

Explain only from the code, and say what it really says. The names in the code and everything written about it say what someone wanted it to be. When the code says something else, explain what the code says, and tell me that the two differ.

Describe each piece by what it does, not by the role it is supposed to play. For example, "this function returns true when the list is empty" says what a function does, while "this function blocks invalid orders" says the role someone gave it. To test a sentence about a piece, imagine that the piece plays its role badly. If the sentence would then be false, it says the role, so say what the piece does instead.

## The whole, then the pieces

Begin with the whole, meaning what goes in, what comes out, and the general shape of what happens between the two. Then go down to the pieces.

For each piece, say first where it fits in the whole, meaning what uses it and what it uses. Then say what it is, what it receives, what it does with it and what it gives back. To test a detail, ask where it fits. If nothing before it says so, say that first.

## The mechanism

The list of the pieces says what the system is made of, and its result says what it gives. Explain what happens between the two, which means what starts it, what each step changes, and how that change causes the next step. Choose the order that makes it clear, even when the code is arranged in another way. To test the link between two steps, ask what makes the second one happen. If the explanation does not answer, a step is missing, so add it.

Once the steps are clear, say what they produce together.

## The details

Go into each piece until I could tell what it will do, in the ordinary case, at its limits and when something fails. To test the explanation, take a situation it does not mention, and work out from the explanation alone what the code would do. Then check in the code. If the answer is wrong, or if you could not find one, add the detail that was missing.

## When it is not clear

Find the point where the picture in my head differs from the system. Say what differs, then explain that point, instead of giving the same explanation again.
