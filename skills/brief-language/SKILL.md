---
name: brief-language
description: Reference for the autoground brief language (*.brief files and fenced brief blocks in Markdown) and the autoground check CLI. Use whenever reading, writing, editing, or checking .brief files, Markdown files containing brief fences, or running autoground check.
user-invocable: false
license: MIT
---

## The `brief` language

Informal proof is a dynamic process where proof author and verifier iteratively align their
respective mental models and expose implicit assumptions. Aligning mental models requires
using the same name for things that relate in the same way. brief is a language with two
goals: 1) help establish shared terminology, and 2) support gradual decomposition of a
complicated argument into increasingly atomic claims.

> **[brief](https://www.merriam-webster.com/dictionary/brief)**<br/>
> *"a formal written presentation of an argument that sets forth the main points with
> supporting precedents and evidence"*

Briefs are written to `*.brief` files. Wherever a `*.brief` file is accepted, a `.md` file
is too: every fenced `brief` block is taken, in order, and the rest of the document is left
out.

## Grammar

A brief is a sequence of forms. `ns`, when present, is the first form and the only one. The
ordering of all other top-level forms is irrelevant.

```
program      ::= [ns] form*
ns           ::= "(" "ns" namespace [require] ")"
namespace    ::= segments separated by ".", no empty segment, no "/"
require      ::= "(" ":require" libspec+ ")"
libspec      ::= "[" namespace [":as" ident-name] [":refer" refer] "]"
refer        ::= ":all" | "[" ident-name* "]"
form         ::= name | term | sense | requirement | define | certify | ground
               | assume | detail | claim | and | or | not | implies
name         ::= "(" "name" (ident-name | "$" ident-name) ")"
term         ::= "(" "term" ident-name string ")"
sense        ::= "(" "sense" ident-name string ")"
sense-head   ::= "(" ident ident-name* ")"
requirement  ::= "(" "requirement" ident-name (spec | expr) ")"
               | "(" "requirement" expr ")"
define       ::= "(" "define" sense-head (spec | expr) ")"
spec         ::= "(" "spec" string+ ")"
certify      ::= "(" "certify" expr support ")"
ground       ::= "(" "ground" contract support ")"
contract     ::= "(" "implies" witness (sense-head | "(" "not" sense-head ")") ")"
               | "(" "iff" witness sense-head ")"
assume       ::= "(" "assume" (sentence | exists | forall) ")"
detail       ::= "(" "detail" form+ ")"
formula      ::= claim | and | or | not | implies | exists | forall | sentence
expr         ::= formula without claim
claim        ::= "(" "claim" (sentence | exists | forall) support ")"
support      ::= witness | formula
witness      ::= "(" "witness" path+ ")"
and          ::= "(" "and" formula* ")"
or           ::= "(" "or" formula* ")"
not          ::= "(" "not" formula ")"
implies      ::= "(" "implies" formula formula ")"
exists       ::= "(" "exists" "[" ident-name+ "]" expr ")"
forall       ::= "(" "forall" "[" ident-name+ "]" expr ")"
sentence     ::= string | "(" ident arg* ")" | "(" string arg+ ")"
arg          ::= ident | "$" ident-name | string
ident        ::= [qualifier "/"] ident-name
path         ::= string | "$" | "$" ident-name ["/" rel-path]
```

`ident-name` is an unqualified identifier. A comma is whitespace. `;;` comments through the
end of the line.

A scope is the file, or one `detail`. A `detail` contains a claim, assumption, `certify`, or
`ground`, walking into nested details and into `and`, `or`, `not`, and `implies`. `ns` stays
at the top of the file, and runtime parameter names `(name $foo)` are top-level only (not
allowed inside `detail` and not exported across `:require`). The file
is accepted when every top-level form is true. An `or` form is true when any operand is true
and false when every operand is false. A `not` form is true when its operand is false and
false when its operand is true. An `implies` form at ground level evaluates as `(or (not A) B)`.

`witness` is only the support of a `claim`, `certify`, or `ground`, or the left side of a
`ground` contract. A string path is relative to the brief. The symbol `$` is the positional
file a check was given; `$name` is a bound file and `$name/rel/path` is a relative path
(without `..`) inside a bound directory, supplied via `--bind` or `--params`. One sentence is
defined once in the file, by a `claim` or an `assume`. A claim whose support reaches its own
sentence is rejected. Names, terms, and senses declared inside a `detail` stay there. Names,
terms, and senses declared outside gain the sentences validated inside.

## Constructs

### Namespaces

An optional namespace at the beginning of a brief disambiguates its contents from others and
can `:require` other namespaces discovered in the workspace.

```brief
(ns com.example)
```

### Names and Parameters

Names declare signs that are already grounded in the domain — identifiers, components, data
structures, or concepts that appear in the codebase or witness files.

```brief
(name Frontend)
(name Backend)
(name AST)
(name User)
(name Server)
```

A `$`-prefixed name declares a top-level runtime parameter whose value is substituted when
`autoground check` runs (via `--bind KEY=VALUE` or `--params file.json`).

```brief
(name $customer)
(name $run_date)
```

### Terms

Terms stipulate abbreviations for phrases that have no single identifier in the source. A
`term` can be used wherever a `name` can:

```brief
(term FrontTarget "the AST produced by the compiler frontend")

(claim (is_data FrontTarget)
  (is_data AST))
```

In reports and citations, the sentence keeps the term's short name (`FrontTarget is a data
structure`). When judging the claim, the oracle sees the expanded form (`the AST produced by
the compiler frontend is a data structure`). When a claim containing a term fails (`unknown`
or `false`), `autoground check` prints `;; expanded: ...` so the exact text judged by the
oracle is visible.

Terms are purely stipulative abbreviations — they add no assumptions and cannot be called as
claims. Keep term readings short and free of ungrounded claims: for identifiers that already
exist in the codebase, declare a `name` and prove what it does in grounded claims instead of
packing properties into a `term`.

### Senses

Senses define templates for relations and propositions. A sense can have any arity,
including zero holes (a standalone proposition).

```brief
(sense invariant "All traffic is encrypted")        ;; standalone proposition (0 holes)

(sense is_data "{Name} is a data structure")        ;; single free variable
(sense is_component "{X} is a component")           ;; single free variable
(sense returns "{Name} returns {Name}")             ;; two free variables

;; Note how the variables can be named as well, to disambiguate roles in a relationship.
(sense property "{object} has a {property}")
(sense borrowed_from "{borrower} borrowed from {lender}")

;; Ternary relationship with three different named roles.
(sense has_permission "{subject} is granted {permission} on {object}")
```

Applying names or terms to a sense constructs a fully formed sentence:

```
   (returns Frontend AST)
=> ("{Name} returns {Name}" Frontend AST)
=> "Frontend returns AST"
```

Nullary senses are standalone propositions — they appear in claim or premise position (like
`(claim (invariant) (witness ...))` or `(assume (invariant))`). Useful to refer to lemmas,
theorems, invariants, or principles. To introduce abbreviations or abstract identifiers, use
`term` instead.

Backticks are not allowed in readings or string arguments. Rely on `{role}` braces to
delineate holes and write code identifiers in plain text — `autoground` reserves backticks
so it stays in control of how field and role references are formatted for the oracle.
`{role}` holes are parsed only in `sense` declarations and inline applied templates
(`("..." arg+)`). Bare string sentences, `term` readings, and string arguments treat
`{...}` braces as literal text.

### Claims and Witnesses

Claims make testable propositions, by combining a fully formed sentence with a *witness*
that grounds the statement in the reality of the codebase.

```brief
(claim (is_component Frontend)
  (witness "src/frontend/mod.rs"))

(claim "The server accepts compressed payloads"
  (witness "src/server/request.rs"))

(claim "The buy button is rendered"
  (witness "screenshots/main.png"))
```

Witness paths are relative to the brief location. Typically source files should be used as
witnesses. It is possible to use PNG or JPEG images as witnesses, for example when tying a
claim to a screenshot of the live application. Briefs are not accepted as witnesses for
other briefs, to make sure unvalidated claims are never treated as evidence.

Runtime witness paths use `$`:
- `(witness $)` reads the positional file passed to `autoground check <brief> <file>` (or `-`
  for stdin).
- `(witness $diff)` reads the file bound with `--bind diff=path/to/file`.
- `(witness $run/out.csv)` reads `out.csv` inside the directory bound with `--bind run=path/to/dir`
  (and presents the witness path as `out.csv`).

Claims can be supported by other claims as well, connected via `and`, `or`, `not`, or `implies`.

```brief
(claim (returns Frontend AST)
  (and
    (is_component Frontend)
    (is_data AST)
    (claim "Frontend parses the program and returns AST"
      (witness "src/frontend/parser.rs"))))

(claim (is_component Backend)
  (not (is_data Backend)))

(claim (related Frontend Backend)
  (or
    (depends_on Frontend Backend)
    (depends_on Backend Frontend)))
```

By default, a brief is accepted by `autoground check` if all of its claims validate. `and`,
`or`, `not`, and `implies` may also appear at the top-level, which allows expressing a brief
that is accepted if _any_ or _none_ of its claims validate.

```brief
(not (claim (depends_on Backend Frontend) (witness "src/backend/mod.rs")))

(or
  (claim "An incoming request enters the queue"
   (witness "src/server/mod.rs"))
  (claim "An incoming request is rejected if the queue is at capacity"
   (witness "src/server/queue.rs")))
```

### Assumptions

`assume` takes a sentence as true, with no witness.

```brief
(sense axiom "The square of an even whole number is even.")
(assume (axiom))
```

### Details

A `detail` hides part of an argument. Names, terms, and senses declared inside it stay there.
A claim inside it about a name or term from outside becomes visible outside. The claim still
needs its own support.

```brief
(name Frontend)
(name Backend)

(sense feeds_into "{Producer} feeds into {Consumer}")

(detail
  (name AST)
  (sense produces "{Component} produces {Representation}")
  (sense consumes "{Component} accepts {Representation} as input")

  (claim (produces Frontend AST) (witness "src/frontend/mod.rs"))
  (claim (consumes Backend AST) (witness "src/backend/mod.rs"))

  (claim (feeds_into Frontend Backend)
    (and
      (produces Frontend AST)
      (consumes Backend AST))))
```

### Requirements, Definitions, Quantifiers, and Specs (`requirement`, `define`)

`requirement` introduces closed proof obligations that every conforming implementation must
satisfy, and `define` makes the meaning of a sense more precise, leaving less up to
interpretation by the oracle.

- **Requirements (unnamed or named):**
  - `(requirement <expr>)` states an unnamed closed fact or constraint (e.g.
    `(requirement (is_a EnterpriseCustomer Customer))`) that holds in the ontology and is
    certified and referenced directly by its sentence.
  - `(requirement <name> <body>)` attaches a handle to a closed invariant so it is exported
    across namespaces and can be certified as `(certify (<name>) ...)` or cited as `(<name>)`
    without repeating the formula.
- **Sense definitions (`define`):** `(define (<sense> <params>...) <body>)` introduces a
  *definitional* obligation (`head ⇔ body`) and gives the compiler directed ownership of
  `<sense>`. That ownership checks acyclicity, lets `certify` check each definition one layer
  at a time while tracking upstream dependencies automatically, and unfolds ungrounded uses.
- **Quantifiers and implication:** inside `requirement` and `define` bodies you can use
  `and`, `or`, `not`, `implies`, `(exists [v ...] <body>)`, and `(forall [v ...] <body>)`.
- **External formal specs:** `(requirement <name> (spec "specs/model.lean"))` or
  `(define (<sense> <params>...) (spec "specs/model.lean"))` delegates complex invariants or
  algorithmic semantics to an external formal specification file.

```brief
(name Customer)
(name EnterpriseCustomer)
(sense is_a "{Sub} is a sub-type of {Super}")
(sense active_customer "{c} is an active customer")
(sense placed_order "{c} placed order {o}")
(sense paid "{o} is paid")
(sense high_value_customer "{c} is a high-value customer")

(requirement (is_a EnterpriseCustomer Customer))

(define (active_customer c)
  (exists [o]
    (and
      (placed_order c o)
      (paid o))))

(define (high_value_customer c)
  (and
    (active_customer c)
    ("{c} has lifetime sales > $25 million" c)))

(requirement hv_implies_active
  (forall [c]
    (implies
      (high_value_customer c)
      (active_customer c))))
```

### Implementation Certification (`certify`)

`(certify <expr> <support>)` proves that an implementation satisfies a `requirement` or
`define` without needing runtime data. `<support>` is either a `(witness ...)` or a `formula`
decomposing the proof into smaller lemmas:

- **Unnamed requirement** `(requirement <expr>)`: `(certify <expr> <support>)` checks the
  closed sentence directly.
- **Named requirement** `(requirement inv <body>)`: `(certify (inv) <support>)` checks the
  requirement body (or against its `(spec ...)` file) and automatically tracks any `define`d
  senses used inside it as prerequisite certificates.
- **Sense definition** `(define (p x) <body>)`: `(certify (p x) <support>)` checks
  `"For all x, <head> if and only if <body>."` (or against its `(spec ...)` file) one layer at
  a time, automatically tracking upstream `define`d senses used in `<body>` as prerequisite
  certificates.
- For `(spec ...)` definitions and requirements, a `(witness ...)` support automatically
  receives the spec file(s) alongside the implementation files as a joint witness.
- When `autoground check cert.brief --against ontology.brief [--assumptions allow.brief]` is
  run, `autoground` pins the ontology namespace, verifies every `requirement` is certified and
  every `define` is realized (directly via `certify` or `ground`, or by unfolding through
  `and`, `or`, `not`, and `implies` to realized senses), and checks that every used assumption
  appears in the allowlist before making any oracle calls.

```brief
(certify (is_a EnterpriseCustomer Customer)
  (witness "impl/types.py"))

(certify (active_customer c)
  (witness "impl/views.sql"))

(certify (high_value_customer c)
  (witness "impl/views.sql"))

(certify (hv_implies_active)
  (witness "impl/views.sql"))
```

### Grounding Derived Artifacts (`ground`)

`ground` connects a sense (either `define`d or a leaf `sense`) to a materialized data artifact
(such as a CSV view or JSON summary) by certifying a collector/provenance proof once, so
downstream claims like `(high_value_customer $customer)` can be checked directly against the
artifact:

- **Positive soundness (`implies`):**
  `(ground (implies (witness $run/out.csv) (high_value_customer c)) <proof>)` proves
  `If out.csv shows that <head>, then <head>.` (or `... then <conjunct>.` for an uncertified
  `define`). At use sites, a passing certificate yields `True` when the witness entails the
  claim, and `Unknown` otherwise.
- **Negative soundness / refutation (`implies ... (not ...)`):**
  `(ground (implies (witness $run/anchors.json) (not (high_value_customer c))) <proof>)`
  proves `If <head>, then anchors.json shows it.` (or `If <body>, then anchors.json shows that
  <head>.` for an uncertified `define`). Yields `False` when the witness contradicts the claim,
  and `Unknown` otherwise.
- **Two-sided completeness (`iff`):**
  `(ground (iff (witness $run/out.csv) (high_value_customer c)) <proof>)` proves **both**
  directions, unlocking full 3-valued evaluation (`True`, `False`, or `Unknown`) at use sites.

If a sense is already certified via `certify`, `ground` checks only data provenance and
transitively bundles the upstream `certify` chain; if it has an uncertified `define`, `ground`
synthesizes obligations directly from `define`; if it is a leaf `sense` without a `define`,
`ground` checks provenance directly against the sense reading. Any failing certificate fails
closed to `Unknown`.

```brief
(assume ("out.csv was exported from impl/views.sql on {date}" $run_date))
(assume "Every high-value customer qualifies for dedicated support")

(ground (iff (witness $run/out.csv) (high_value_customer c))
  (and
    ("out.csv was exported from impl/views.sql on {date}" $run_date)
    (claim "impl/views.sql exports all and only high-value customers to out.csv with an exhaustiveness header"
      (witness "impl/views.sql"))))

(claim ("{c} qualifies for dedicated support" $customer)
  (and
    (high_value_customer $customer)
    "Every high-value customer qualifies for dedicated support"))
```

## Running `autoground check`

If `autoground` is not on `PATH` or `TYPESAFE_API_KEY` is not set, follow the `setup-autoground` skill first.

- `autoground check <brief> [file]` — checks a `.brief`, `.md`, or directory.
- `--bind KEY=VALUE` — binds a `(name $KEY)` parameter or `$KEY` witness (repeatable; overrides
  `--params`; unused explicit bindings are rejected).
- `--params <file.json>` — loads bindings from a JSON object (tolerating extra collector-only
  keys so collectors and `autoground check` can share one `params.json`).
- `--against <ontology>` and `--assumptions <file>` — audits a certificate brief so every
  `requirement` is certified, every `define` is realized, and every used assumption is
  allowlisted before calling the oracle.
- `--json` — emits structured JSON (`verdict`, `claims` — including `oracle` verdict/probabilities
  and `expanded` text when terms are substituted — `assumptions`, `usage`, `duration_ms`,
  `trace`) to stdout.
- `--budget <cents>` and `--out <dir>` — configures the per-run cost cap and trace directory.
