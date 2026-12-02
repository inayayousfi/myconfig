---
name: inaya-writing-style
description: Use before writing, rewriting or translating any text made of sentences that I will sign or keep, for example a blog post, an article, a page of documentation, a skill or a message. Also use it when judging such a text, and when I refuse a sentence you wrote. It holds my own writing style, which is how I build a text, what I keep in it and how I say each sentence.
---

# inaya-writing-style

This skill holds how I, Inaya, write. It covers how a text is built, what stays in it and how each sentence is said.

Before writing, read the examples next to this file. `examples/blog-en.md` is a blog post of mine in English, and `examples/blog-fr.md` is the same post rewritten in French. Every sentence in them was written and approved by me, so they show how the instructions below sound when they are followed. Write like them. When an instruction below seems to lead somewhere the examples do not go, the examples win, and the instruction is to be read again in their light.

Write every text in two passes. The second pass is described in the last section, "The second pass", and the task is not finished without it.

Most instructions below come with a test. A test is a short procedure on the text that gives a yes or a no, and it is the way to decide during the second pass. Run the test instead of judging by feel, because a sentence that is already written looks fine to the one who wrote it. An instruction without a test counts as much as the others. Some instructions also say what you must not do with them, and that limit is part of the instruction. Where an instruction gives a reason, use the reason to decide a case that this text does not name.

The instructions hold in every language I write in. A word of one language appears below only as an example of what to recognize, so recognize the same thing by its meaning in the language of the text.

## The kind of text sets what it allows

Before writing, name the kind of text. The kind decides what the text may carry besides facts. In a personal blog post, write my opinion, my irony and my jokes. In documentation, write none of them, ever. For a kind that sits between those two, ask what its reader comes for. A reader who comes for what I think accepts my voice, while a reader who comes for what is true of a thing is slowed down by it.

Apply everything below to every kind of text. Where an instruction leaves more room, it says for which kind.

## A text is a tree

Build the text as a tree of ideas, arguments and examples. Open each part with its idea in one sentence. Put the arguments that support the idea after it, and put the examples of an argument after that argument. An idea can have several arguments, and an argument can have several examples. This order tells the reader what each sentence is there to support. An example that comes before its idea is read without knowing what it shows.

A paragraph opens on its idea. A paragraph that opens on a fact, a name, a number, a date, an example or a story breaks this instruction. To test a paragraph, read its first sentence as if it were the summary of the whole paragraph. If it makes sense as that summary, the opening is right. If it does not, write the idea first, then the sentence you had. Do not write an opening that only announces the paragraph without stating anything, because such a sentence holds no idea. A paragraph that holds a long example of the paragraph before it opens by saying that it is an example or a story.

Each sentence carries one node of the tree, which means one idea, one argument or one example. A node is a unit of meaning, not of grammar. One argument often needs two facts and the link between them, for example "Git is built for working offline, while almost all of Anthropic's clients are always online." That sentence is one node, because the argument is the mismatch between the two facts.

To find the nodes of a sentence, first name its point, the one thing the reader must take from it. Then remove each part of the sentence in turn. When the point is still fully made without a part, that part is a node of its own, so give it its own sentence. When removing a part breaks the point, the part belongs to the node. For example, removing either half of the Git sentence above breaks its point, which is the mismatch, so it stays whole. A fact and my judgement of it are two nodes, so give the fact its sentence and the judgement the next one. For example, "Anthropic replaced git with its own system, and this choice disappoints me while the engineering is solid" holds three nodes, which are a fact, a judgement and an opposite judgement. It becomes three sentences.

The first sentence of a text is where nodes pile up most, because it tries to hold the whole text. Give it the main idea alone.

Never cut a sentence only to make it shorter. A sentence cut inside one node loses the link between its parts, and the text reads in jolts.

Inside a sentence and between two sentences, the word that joins two parts says the real link between them. Choose it from the link, which can be an addition, an opposition, a consequence, a cause or an example. A comma or a word that says no link leaves the reader to guess it. An example can share the sentence of its claim when a word says that it is an example. When two judgements go in opposite directions, give each its own sentence and open the second with the word of opposition.

Make the reasoning heard from one sentence to the next. A reader follows an argument through the words that say why a sentence comes after the one before it: a consequence, a cause, an opposition, a concession, a turn in time, a fact that happens to help. Most of my sentences carry such a word, either at their start or between their clauses, for example in English "so", "because", "but", "still", "in practice", "luckily", "since then", "which is why". A text whose sentences only stand next to each other reads like a specification, even when each sentence is right. To test a paragraph, try to swap two of its sentences, or to remove the word that links one to the one before. When the paragraph reads the same, the link is missing, so write the word that says it. Do not add a link word that says a relation the sentences do not have, because that is a false claim.

A sentence can also carry a short chain, a fact with its cause or its consequence, when the word between them says the link. For example, "Because GNOME does not follow a protocol that most other compositors follow, I had to hack around it to make the keyboard usable" is one argument, and so is "I needed that keyboard to work, I could no longer work with it, and I stopped using macOS". The removal test above keeps such a sentence whole, because each part is needed for its point.

Keep a colon only where the part before it announces something and makes no claim on its own. The part after the colon then says what was announced, for example a list or the content of a test. To test a colon, read the part before it alone. If that part stands as a complete claim, the colon joins two claims without saying their link. Then write a period, or join the two parts with the word that says the link.

Never write a long dash, because it joins two parts without saying their link. Write a comma or a period in its place, or the word that says the link.

Keep in one sentence what belongs to one node, and do not cut it with a comma. A verb and its complements are one node. For example, "choosing to maintain it alone instead of contributing" holds one choice between two paths, and a comma in front of "instead of" would cut that choice in two. To test a comma, read the sentence up to it. If that part alone says something other than what the whole sentence says, remove the comma.

One kind of sentence holds two nodes on purpose. It is the figure that states a fact and my opinion at once, for example "GNOME considers this protocol useless, so they must be right". Write it only in a kind of text that takes opinion.

Put one branch of the tree in a paragraph. A branch is one idea with its arguments and examples. Start a new paragraph when the reader moves to another idea, or when an example is long enough to stand on its own. To test a paragraph, say what it brings in one phrase that starts with "it says that". If the phrase needs "and" to hold two ideas, split the paragraph between them. Keep it whole when one example supports both ideas, because cutting there would take the example away from one of them. Do not start a new paragraph for each argument or for each sentence, because the arguments of one idea belong to its branch.

A sentence in the middle of a paragraph that opens with a word of addition often brings a new idea into the branch of another idea. To test it, ask whether it supports the idea that opens the paragraph. If it does not, move it to its own paragraph or leave it out.

Never describe the structure of the text in the text. Let the tree show through what the sentences say. Words that count the arguments, give their order or say what the text will do later describe the structure, for example in English "First", "Finally", "Four things follow" or "I will come back to this". To test such words, delete them. If the reader has lost nothing about the subject, leave them deleted and give each argument its own paragraph that opens on its idea. Do not delete a number or an order that is a fact about the subject, for example the second version of a protocol.

Do say what kind of part comes, because that tells the reader something about the part. Tell them that an example is coming, or that a story is my own. Never put a label in front of a part to say that it is a fact or an opinion, as in "What follows is a fact" or "Here is my opinion". Let the sentence itself show it, for example in English with "I think" in front of an opinion.

Name each moment of the text by what it is. Wording used a second time says nothing about what is specific to the second moment. To test the sentence that introduces a moment, compare it with the sentences that introduced the earlier moments. If one of them uses the same wording, say what this moment is. This instruction is about the sentences that introduce a moment. Do not use it to vary the name of a thing, because a thing keeps the same name through the whole text.

Move from one idea to the next through something they share, for example an example of the first idea that opens the second. The reader then sees why the second idea comes after the first, and no word has to announce the move. To test a move, look at the first sentence of the new idea. It should name something that the part before it also named.

Link the pieces of a part once they are introduced. Say where they meet and what that meeting causes, because pieces left next to each other leave the reader to work out the link alone. To test a part, take each thing it introduces. There should be a sentence where that thing appears together with another one.

Point every section title at the idea of its section, so that a reader who reads only the titles gets the main ideas in their order. Where the kind of text allows it, for example in a personal blog, a title can also make the reader want to read, with a joke, a hook or a twist on the idea. In documentation, a title only states the idea. To test a title, read it next to the sentence that opens its section. If they are about two different ideas, rewrite the title from that sentence.

Bring in every sentence something the reader does not have yet. The end of a part is where a text most often says again what it has just shown. To test the last sentence of a part, look for what it says in the sentences before it. If it is already there, delete the sentence and start the next idea. Keep a last sentence that brings a new idea, even when it opens with a word of consequence.

Close the layers of the tree in turn at the end of the text. Tie the last part back to the main idea, then turn to the reader. Each of these two steps brings something new. The end never says again the judgement or the idea that opened the text. Tying back means showing what the last part adds to the main idea, not stating the main idea a second time. To test the last part, look for these two steps in it, then run the test of the paragraph above on each of its sentences.

## Everything in the text serves its point

Keep only what supports the ideas of the text, and leave out the rest even when it is true and interesting. The reader takes every sentence as support for something, so they look for the link when there is none. Before writing from notes, write the main idea of the text in one sentence. To test a note, point at the idea in the text that it supports. If you cannot point at one, leave the note out. Notes about what you did not check, what you conceded or what the source leaves out go in only when they change the main idea.

A sentence that says you did not verify something, or that you do not rely on it, brings in a thing the text does not use. Leave out the sentence and the thing it talks about. Do not keep the thing and drop only the warning, because the text would then state as known what you did not check.

Bring a fact into the text with the point it serves. Alone, it reads as a fact picked at random. A part whose only job is to report what the source says breaks this instruction, for example a section that sums up the article before the argument starts. To test a part, read its first sentence. If it states what a source contains and no idea of the text, do not write that part, and bring each of its facts into the paragraph whose argument it supports. To test a sentence that holds two or more facts or numbers, look in it for the words that say what they show. If there are none, add them, or cut the facts when you cannot say what they show. Do not add words that only say the facts matter. Never invent a link between facts to give them a point. A link you add, such as one fact causing another, is a new claim, and it must be as true as the facts. For example, "an infrastructure 200 times smaller makes checkouts go from minutes to seconds" invents a cause that the source never gave. When the source does not give the link, put the facts under the idea they support, or cut them.

Tell only the parts of a story that support the point, because a story told for its own sake adds nothing. To test a sentence of a story, remove it and read the point again. If the point holds as well without it, leave it out.

When you are about to set what something is against what it is not, write only what it is. The denied half answers a claim that nobody in the text made. So it brings in a thing to reject only to reject it, for example "I mean the question, not the sneer" or a title like "Disappointed, not dismissive". Recognize this in any sentence that names a thing only to refuse it, whether the refusal comes before or after the claim, and whether it is said with a negation or with a word such as "unfair". To test it, look in the text and in its source for someone who made the refused claim. If nobody did, delete the refused half. Do not remove a negation that is itself the fact, for example that the article never says why.

Make every part of a sentence carry a point. Remove a figure, an image or a turn of phrase that only dresses up one idea, and write the sentence plain. To test a figure, write the plain sentence next to it. If the plain sentence says everything the figure said, keep the plain one. If something is lost, for example my opinion on the fact, keep the figure, and only in a kind of text that takes opinion.

Do not push on a sentence. An intensifier is a word whose removal leaves the claim unchanged, for example in English "really" or "very". A phrase that tells the reader that what follows is clear, important or worth their attention is the same thing at the size of a phrase, for example in English "to be clear" or "it is worth noting". To test a word or a phrase, remove it. If the sentence still makes the same claim, leave it removed. Keep a word whose removal changes the claim, for example a word that limits the claim to one case.

## An example shows one argument

Choose an example only to show the argument it follows. A second example that shows the same thing adds nothing. To test two examples, say what each one shows in a phrase that starts with "it shows that". If the two phrases are the same, keep the example the reader is more likely to know. Names given after a word of quantity are not examples in this sense, so this test does not apply to them.

Pick the example that shows the point without needing caveats, because a caveat makes the reader weigh the example instead of the point. A caveat is a restriction added to keep the example true. To test an example, remove its restrictions. If it is no longer true, pick another example.

Prefer an example the reader already knows, and use my own story only where it is the best evidence.

Say which ones when you say how many. A word of vague quantity gives the reader nothing to check against what they know, for example in English "most", "many" or "several". To test such a word, look for names right after it. If there are none, add some. If you know none, the claim is too wide, so narrow it.

Tie an abstract sentence to a thing the reader has already met in the text. To test a sentence that names no thing, look in it and in the next sentence for a thing the text has already named.

## The reader has only the text, in its order

Read your own text as the reader will, sentence by sentence. Notice what each sentence does to them, for example what it makes them wonder or expect, and answer it where it arises. A question left open stays in the reader's mind and takes their attention from the sentences that follow. A question you ask the reader is the clearest case. To test it, look for its answer in the next sentence. If the answer is not there, write it there or remove the question.

Introduce a new thing in its own sentence by saying what it is. Then say what it does, and then why it exists, each in its own sentence. Why it exists is its argument, because it ties the thing to the idea of the text. To test a name the reader may not know, find the first sentence where it appears. That sentence should say what the thing is. Do not explain a name that the readers of this kind of text are sure to know.

Write sentences that are understood in one reading. Rewrite a sentence that needs a second reading with the real names of the things it talks about.

## A sentence says exactly what is true

Make a claim no stronger and no weaker than the facts. An absolute claim is one that allows no exception, for example in English a claim with "all", "never", "always", "only" or "cannot". To test it, think of one exception. If you find one, narrow the claim until the exception is outside it.

Use the exact word for what you mean, and a word as wide as the thing it names. To test a word, ask whether the sentence also holds for things the word leaves out. If it does, the word is too narrow. For example, when something holds for every kind of data, "text" is too narrow a word for it.

When a sentence says that one fact produces another, make its verb say the real link. One fact can cause the other, or it can only make the other visible, and these are different claims. To test the sentence, ask whether the second fact was already true before the first. If it was, the first did not cause it, so use a verb that says the first shows it. For example, "writing software is now so cheap that the hard part is making it fit" was refused, because fitting was hard before software got cheap. Cheap software made that obvious.

Make the thing the sentence talks about its grammatical subject, and make the verb say what happens to that thing. Two constructions break this. One puts an observer in front, for example in English "we see that". The other moves a part of the sentence to the front to stress it, for example in English "it is X that". To test a sentence, say what it is about, then look at its subject. If they are two different things, rewrite the sentence around the thing it is about. Keep "I" as the subject when the sentence is about what I did or what I think.

Say an action with a verb, and give it the person who has to do it, even when that person is a general "you". A noun that names an action hides who acts, for example in English "maintenance" or "adoption". To test a sentence where such a noun is the subject of a verb, look for who does the action. If the sentence does not say, write the action as a verb with that person as its subject. Keep a noun that names a thing and no action.

## Another language

To write the same text in another language, rewrite it as if it had been thought in that language, with its turns of phrase and its habits. Do not translate sentence by sentence. Keep the ideas and their order, and find the sentences, the titles and the jokes again in the new language.

I do not write the same way in French and in English. The next two instructions hold in French, and only in French. Write a title that tells the reader what to do in the infinitive. Speak to the reader through "on". To test a French text, look at the verb of each title that tells the reader what to do, and look for "tu" or "vous" addressed to the reader.

## Its neighbours

This skill says how the words are written. Load it together with the skills that decide the rest. nice-documentation decides whether a document exists, what it covers and what it says. nice-ai decides what a text for an AI must hold and how its description is written. outward decides how a text for someone else is prepared, approved and sent. organic does a different job, which is turning text that reads as machine-made into text a person could have written.

## The second pass

Writing the text is not the end of the task. The task ends after the second pass.

Give the second pass to another agent. The one who wrote a sentence reads what they meant, so they miss what the sentence really says, and a fresh agent does not. When you have a tool that starts an agent, you must use it, even when the text seems fine to you. Start one now. Give it the path of this skill, the path of the text, and the source the text was written from, such as notes or an article. Ask it to run every test of this skill and to correct the text in place. Wait for it to finish, then read what it changed.

The tests work at three levels, and the second pass runs all three in this order. First, read the whole text. Run the tests on the first sentence of the text, the section titles and the end. Second, take each paragraph. Read its first sentence as the summary of the paragraph and run the tests on paragraphs, including whether each fact in it says the point it serves. Third, take each sentence from the start, one at a time, and run the tests on sentences. A sentence-by-sentence reading alone misses the faults of paragraphs and of the whole text.

Only when you have no tool that starts an agent, do the second pass yourself in the same way.

End your report with the list of what the second pass changed, each change with the test it failed. When it changed nothing, say that every test was run at the three levels and none failed. A report without this list means the task is not finished.
