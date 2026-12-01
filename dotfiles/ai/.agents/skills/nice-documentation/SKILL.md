---
name: nice-documentation
description: Use before writing, changing or removing any documentation, code comments included, and after any change to something documentation describes. Also use it whenever you feel like writing a document.
---

# Nice documentation

This skill decides whether a document should exist at all, and when it should, where it lives and how it is written.

## Documentation is a liability

Documentation is not a feature, it is a liability. Every document has to be kept true as the thing it describes changes, and it is the first thing forgotten, because attention goes to the thing itself. A false document is the worst outcome: an imprecise one does little harm, a false one misleads everyone who trusts it. So a statement that stays true beats a precise one that the next change makes false, and no statement at all beats both.

## The code comes first

Most of the time no document is needed: the best documentation is the code itself, with names that say what things are and comments that say what the code cannot. The urge to write a document is usually wrong: most documents written on that urge say worse what the code already says. Write a document only for what the code cannot show, and when in doubt, write none.

## Documentation, not a blog

You write documentation, not a blog: the story of what you did does not belong in it, and neither does the reasoning behind a choice, unless that reason binds how the code must be worked on, which is rare. A document earns its place when a system is too complex to understand and keep in mind from its code alone. It then gives the reader what they need to hold that system in mind, and every word of it must stay true.

## What a document says

A document shows the shape of a system: how it is cut into parts and how one works in it. It starts with what the system lets people do, seen from a distance. It does not describe behavior at the level of calls.

It keeps the rules that stop someone from breaking the system. Such a rule comes after the facts it follows from, as a direct instruction in its own sentence.

It leaves out implementation details, even true ones. They can be read in the code, and they change without the shape changing.

It is flat and factual. Each sentence states one fact, with few logical links between sentences. Nothing is sold, only explained.

## Keep to the scope

A document's scope is an area the thing already delimits by itself, such as a repository, a module or a function. A good scope follows such a boundary. A document that cuts across boundaries, or that covers one part from a place made for the whole, has a bad scope.

A broad document says only what holds across its whole area, and names the parts so the reader can find them. What is true of one part only belongs to that part.

A part gets its own document only when it holds something its code cannot show. That document says in its first sentence which part it covers.

A fact lives in exactly one scope. When it belongs to a part that has no document and does not earn one, it goes nowhere.

## Describe the present

Every document, comment included, describes what is true now. History belongs to version control. Plans belong to my issue tracker or notes. A constraint the outside world puts on the code is part of the present. A document written this way stays true as time passes: as long as nobody touches the code, what it says stays true of the code and of the world around it.

## Examples

State the principle directly. An example is rare: give one only when the statement alone cannot be understood, and mark it as one, with "for example" before it or "etc." after it.

## After a change

The code is the reference. The documentation follows it. After a change, read each document whose scope covers the changed area. Rewrite each statement that no longer matches the code so that it matches the code as it now is. The document keeps its scope and its size. Nothing is added, and nothing else is removed.

## Reworking documentation

When I ask to rework documentation, start by telling me, for each document, whether you think it should still exist. Removing a document is a normal outcome. Work from the small documents up to the ones that sum them up. Before removing a document, move what only it says to where it belongs, and update everything that points to it.

## Comments

A comment never stands in for a fix. A comment that explains a workaround, a temporary state or a surprise in our own code means the code should change until it needs no comment.

A comment says what the code cannot show, for example a constraint from something outside that we cannot change. When a test, a type or a lint can enforce the constraint, it goes there instead of in a comment.

A short summary of what a function does is allowed, for a reader who sees it without the code. It stays very short and is kept true with the code. A comment does not tell how the code came to be.
