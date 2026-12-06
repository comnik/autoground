# The `brief` language and namespaces

`brief` is an S-expression language for declaring shared terminology, composing claims into structured arguments, embedding verifiable proofs in Markdown documents, and sharing vocabulary across files via namespaces.

## Sub-features

- **Terminology declarations:** declare codebase identifiers with `(name ...)`, runtime parameters with `(name $key)`, stipulative abbreviations with `(term ...)`, and parameterized sentence templates with `(sense ...)`.
- **Structured arguments:** combine `(claim ...)`, `(assume ...)`, and scoped `(detail ...)` blocks with `and`, `or`, `not`, and `implies`.
- **Markdown embedding:** embed one or more fenced `brief` blocks (including inside HTML comments) in any `.md` file; all blocks are concatenated in document order into a single brief program.
- **Namespaces and demand-driven linking:** organize shared definitions under `(ns ...)` and import them with `(:require [ns :as alias :refer :all | [sym ...]])` without coupling namespace names to directory paths.

<!--
```brief
(ns autoground.features.brief-language-and-namespaces)

(claim "Form represents name, term, sense, define, requirement, certify, ground, assume, detail, and formula forms"
  (witness "../../src/syntax/ast.rs"))

(claim "Require supports Refer::Nothing, Refer::All, and Refer::Only with an optional alias"
  (witness "../../src/syntax/ast.rs"))
```
-->

## How to reach it

Write standalone `.brief` files or embed fenced `brief` blocks in `.md` files:

```text
(ns acme.service
  (:require [acme.vocab :as v :refer [User]]))

(term ActiveUser "user with a valid session")
(sense owns "{owner} owns {resource}")

(detail
  (claim (owns ActiveUser "profile")
    (witness "src/profile.rs")))
```

In Markdown, any fence of 3+ backticks (```` ```brief ````) or 3+ tildes (`~~~brief`) is extracted; longer fences can wrap shorter fences. Comments start with `;;`, and commas are treated as whitespace.

<!--
```brief
(claim "the lexer treats commas as whitespace and double semicolons as line comments"
  (witness "../../src/syntax/parse.rs"))

(claim "extract_briefs recognizes fences of at least three backticks or tildes whose first info word is brief case-insensitively"
  (witness "../../src/syntax/markdown.rs"))
```
-->

## Behavior & invariants

- **Markdown concatenation & indentation stripping:** `brief_source` concatenates every extracted `brief` block in document order into one program (so `(ns ...)` belongs at the top of the first block). Leading spaces matching the opening fence's indentation (up to 3 spaces) are stripped from body lines.
- **Terms vs. names:** `Sentence` keeps a display `text` (using a `term`'s short name) separate from `grounded` (where the `term`'s reading is substituted for the oracle). On failed claims, reports print `;; expanded: ...` showing the grounded sentence.
- **Positional template filling:** `apply` fills `{hole}` placeholders in readings strictly left-to-right regardless of repeated or distinct hole labels, and returns an error if the argument count does not match the hole count.
- **Workspace namespace discovery:** `namespace_root` anchors scanning at the nearest ancestor containing `.git`, falling back to the current working directory when it is an ancestor of the brief directory, or the brief directory itself.
- **Demand-driven scanning:** `scan_required_namespaces` parses only files declaring namespaces transitively required by the entry program, ignoring unrelated malformed or duplicate briefs in the repository.
- **Isolated dependency claims:** `link` compiles required namespaces to resolve vocabulary and exports, while keeping required namespaces' own top-level claims out of the entry program's compiled claims.

<!--
```brief
(claim "brief_source concatenates all extracted brief blocks in document order"
  (witness "../../src/syntax/markdown.rs"))

(claim "Sentence has separate text and grounded fields"
  (witness "../../src/syntax/ast.rs"))

(claim "template::apply fills holes left to right and errors when argument count differs from hole count"
  (witness "../../src/syntax/template.rs"))

(claim "namespace_root searches ancestors for a .git directory before falling back to the current directory or base"
  (witness "../../src/main.rs"))

(claim "scan_required_namespaces loads namespaces transitively required by seeds"
  (witness "../../src/compiler/scan.rs"))

(claim "scan_required_namespaces does not load namespaces that are not transitively required by seeds"
  (witness "../../src/compiler/scan.rs"))

(claim "link resolves required namespaces while keeping their claims out of the returned model"
  (witness "../../src/compiler/link.rs"))
```
-->

## Gotchas & boundaries

- **`ns` must come first:** placing `(ns ...)` anywhere after another form is a parse error (`ns` must be the first form).
- **No backticks in readings or string arguments:** the parser explicitly rejects backticks inside readings and string arguments so `autoground` controls how identifiers are formatted for the oracle.
- **`detail` is a scope, not a formula:** `(detail ...)` requires a non-empty body and cannot appear inside a formula such as `and` or `claim`.
- **Self-requires, duplicate requires, and duplicate namespaces:** a namespace cannot require itself or list the same required namespace twice. If two files declare a required namespace, linking fails and names both paths. (Mutual cycles between two distinct namespaces are permitted.)
- **Markdown files with no `brief` blocks:** checking a `.md` file directly with no `brief` fences fails with `no brief blocks` (`MarkdownError`), whereas directory checks skip such files silently.

<!--
```brief
(claim "parse returns an error if ns is not the first form"
  (witness "../../src/syntax/parse.rs"))

(claim "reject_backticks rejects backticks in readings and string arguments"
  (witness "../../src/syntax/parse.rs"))

(claim "parse rejects detail inside a formula and rejects an empty detail body"
  (witness "../../src/syntax/parse.rs"))

(claim "visit rejects a namespace requiring itself or requiring the same namespace twice"
  (witness "../../src/compiler/link.rs"))

(claim "lookup fails when more than one file declares a required namespace and includes both paths in the error message"
  (witness "../../src/compiler/link.rs"))

(claim "brief_source returns MarkdownError when no brief blocks are found"
  (witness "../../src/syntax/markdown.rs"))
```
-->
