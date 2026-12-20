---
id: overview-focus
status: task
tags: [collab]
parent: "[[adoption]]"
created: 2026-12-17T17:24:32+01:00
by: claude-code
sessions: [e2f8bc0a-3c6e-47ff-95ab-8aa0a4f5ecbb, 3486ed8a-03dc-4296-9221-40e3c64ba253]
assignee: sevenuz
owner: sevenuz
prio: 4
---
# Overview: fold notes, show what comes next

Context: this store has 88 open items, about half of them notes (design docs, docs under finished plans), and all of them show in every `cake ls` and the form tree. There is no view that answers "what is going on and what is next".

Why: as items pile up, cake stops giving an overview and new users lose track.

Change (proposal, to design): plain `ls` and the form tree show open tasks with their goals; notes fold under their parent as a count and open on demand. Docs under a closed plan are archived with it. The dashboard gets a focus view: per goal the open count and the next ready item. Related: [[dot-items]], [[design-questions]] (notes in the tree).

Done when: a design is agreed with the user; then tasks to build it.
