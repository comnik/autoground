# ⏚ autoground

autoground is an <ins>informal</ins> proof assistant that helps your agents ground
explanations in the reality of your codebase.

At the speed agents are moving, any dormant misunderstandings you have with your human or
machine collaborators get amplified much more quickly than before. LLMs also happily juggle
different names for the same concept, even if one is given in the codebase. Before you know
it, your mental model is drifting further and further from what is actually implemented, and
the explanations your agents are supplying no longer seem to *click*.

autoground gives you a language to (re-)establish shared terminology and an informal proof
checker that helps build and maintain trust in any statement you or your agents make about
the codebase.

Unlike formal proof assistants like Lean or Rocq, autoground uses a [system one
model](https://typesafe.ai/blog/introducing-system-one-models-and-jev) as its proof kernel,
which has all kinds of wacky implications. The kernel accepts any deductive step that a
capable LLM can follow *intuitively*, meaning without the use of reasoning tokens. The trust
boundary shifts: it becomes easier for you to verify assumptions and claims made throughout
the proof, but the informal and non-deterministic nature of the approach admits both false
positives and negatives.

We think that once the [uneasy feeling
passes](https://en.wikipedia.org/wiki/Proofs_and_Refutations), this opens up some
interesting possibilities to explore over time.


## Installation prompt

```
Please install the `autoground` plugin from https://github.com/comnik/autoground (or, if your environment does not support plugins directly, install the skills from its `skills/` directory).

Once installed, follow the `setup-autoground` skill to install the `autoground` CLI binary, configure `TYPESAFE_API_KEY` if it is not already set (explaining that autoground calls the TypeSafe API and caps each run at 1 cent by default), and run its verification check.

Conclude by briefly listing the installed skills and letting me know we're ready to run `/brief`, `/briefmode`, or `/link`.
```

To install the plugin yourself, e.g. in Claude Code:
```
/plugin marketplace add comnik/autoground
/plugin install autoground@autoground
/setup-autoground
```

The `setup-autoground` skill will instruct your agent to install (or build) the `autoground`
binary and work with you to set up your TypeSafe API key.

> [!NOTE]
> Using autoground requires a [TypeSafe API key](https://console.typesafe.ai/keys) to
> be available as `TYPESAFE_API_KEY` in your environment. Every use of autoground incurs API
> usage. By default, all commands are capped at a budget of 1 cent.


<!--
```brief
(ns readme)

(claim "check runs with the default budget cap by default"
  (witness "src/main.rs"))

(claim "the default budget cap is 1 cent"
  (witness "src/oracle/jev.rs"))
```
-->


## Get started

With the autoground CLI and skills installed, you're all set to build up a grounded mental
model for any codebase, using the `/brief` skill. If you don't have a more specific question
yet, just start a session and ask

```
/brief me on the architecture of this codebase.
```

If you're not familiar with the codebase, then what your agent will produce in response to
this likely won't help you much. The resulting brief and accompanying prose or diagrams will
put key concepts next to random function names, or include elaborate networks of
relationships that describe a secondary mechanism like pretty printing.

This is expected! You didn't have the vocabulary to ask a precise question yet, and so the
agent is working on behalf of a superposition of possible audiences. Creating a `/brief`
that is useful to you is an iterative process:

1. Establish shared terminology: what concepts are we talking about?
2. Validate relationships: how do these concepts relate in the codebase?
3. Detect mis-alignment: where do nominally identical concepts relate in different ways?
4. Take corrective action, either by updating your mental model or by instructing your
agents to change the code to match it.
5. Shift or refine focus, then rinse and repeat.

Here is what that process could look like on the autoground codebase itself
([YouTube](https://www.youtube.com/watch?v=lJeqCtzWWmo)):

[![Watch the video](/docs/assets/architecture-brief-evolution.gif)](https://www.youtube.com/watch?v=lJeqCtzWWmo)

As boring as it may sound, getting to an accurate mental model requires consistent names and
precise relationships. Just think of your last whiteboarding session with a human colleague:
first you agree on how to label the boxes, then you debate every arrow. This
human-in-the-loop process takes time (and tokens). autoground is meant to increase trust in
the outcome, by enforcing precise and verifiable claims.

Once created, a brief can be re-verified cheaply via `autoground check`, so you won't have
to redo the entire exercise anytime someone lands a change to the repository. See for
example [`briefs/features/`](/briefs/features/README.md), which we run in CI to maintain
claims about all user-facing behaviour of autoground. Set up your own verifiable feature map
by running:

```
/create-grounded-feature-map
```

The resulting markdown files back up each bit of prose with hidden `brief` code fences.

![Grounded feature map](/docs/assets/grounded-feature-map-light.png)


## Skills

**[`/brief`](/skills/brief/SKILL.md) creates grounded explanations.**

**[`/briefmode`](/skills/briefmode/SKILL.md) compiles your agent's judgement into an executable decision framework.**

**[`/link`](/skills/link/SKILL.md) establishes a verified link between a derived artifact and ground truth.**

**[`/create-grounded-feature-map`](/skills/create-grounded-feature-map/SKILL.md) & [`/ground-feature-map`](/skills/ground-feature-map/SKILL.md) create and maintain a verifiable map of your codebase.**


## The `brief` language

Informal proof is a dynamic process where proof author and verifier iteratively align their
respective mental models and expose implicit assumptions. Aligning mental models requires
using the same name for things that relate in the same way. brief is a language with two
goals: 1) help establish shared terminology, and 2) support gradual decomposition of a
complicated argument into increasingly atomic claims.

> **[brief](https://www.merriam-webster.com/dictionary/brief)**<br/>
> *"a formal written presentation of an argument that sets forth the main points with
> supporting precedents and evidence"*

The language grammar and constructs are [explained in the `brief-language`
skill](/skills/brief-language/SKILL.md).

I suspect you'll rarely deal with the raw syntax without an agent intermediating, but take a
look at the autoground [architecture brief](/briefs/architecture/architecture.brief) if you
like. Most of the time, your agent should be handing you your preferred visual
representation to look at, see below.


## Verification with `check`

```
autoground check briefs/architecture/architecture.brief
```

Briefs compile to a set of inter-dependent claims, which `check` then validates starting
from the referenced witnesses.

`check` can also be called on markdown files with `brief` code fences, like the README in
this repository:

![README Demo](docs/assets/vhs/readme.gif)

At every step in the proof the oracle is provided with the collected support (witnesses or
other claims) and is asked to judge the proposed conclusion as "supported", "contradicted",
or "neutral". Every `claim` is a deductive step. Only logical operators are resolved
deterministically, without involving the oracle. Each unique claim is only proved once, no
matter how often it is referred to.

Exit status is 0 when every top-level claim is discharged, 1 otherwise, and 3 on a compile,
IO, or oracle failure. Each check writes a detailed trace of all proof steps along with the
requests sent to the oracle.

To illustrate this flow, an agent created the below diagram based on the [architecture
brief](/briefs/architecture/architecture.brief). Each node and each arrow is backed by
witnesses from the autoground source code. All briefs are checked in CI, so any
drift between implementation and diagram will be caught automatically.

![autoground architecture](/briefs/architecture/architecture.svg)