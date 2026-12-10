# pg-regex: how it is built

A **regular expression**, or **pattern**, describes a set of strings;
it **matches** a string when some piece of the string, the **match**,
is in that set. In a pattern, `.` stands for any character, and a
**bracket expression** such as `[^/]` for any character but `/`. A
**quantifier** after a part says how many times the part may repeat:
`?` none or once, `*` any number of times, `+` once or more, `{m,n}`
from m to n times. `|` separates **branches**, any of which may match.
A **group** is a part of a pattern in parentheses that **captures**:
the piece of the match it covers is reported, and a replacement can
copy it; `(?:...)` groups without capturing. A **constraint** matches
no character: it looks at a place between two characters. `^` and `$`,
the **anchors**, tie the match to the start and the end of the string,
as `\A` and `\Z` do. The **bounds of a word** look at the characters
beside the place: `\y` matches where one of them is a character of a
word and the other is not, `\Y` where that is not so, `\m` and
`[[:<:]]` at the start of a word, and `\M` and `[[:>:]]` at its end.

PostgreSQL's `regexp_replace` finds the match of a pattern in a string,
divides it among the pattern's groups, and writes a replacement in its
place; with the flag `g` it replaces every match, with a start it
searches from a character inside the string, and with the flag `i` it
reads the pattern without regard to case. The crate `pg-regex` gives
PostgreSQL's answers to the same questions, fast and over many strings
at once, with no PostgreSQL to run.
It is a crate of the workspace meant for use outside Tessera. Its
documentation holds the rules of its API: the forms of a pattern it
takes, its limits, the rules of the match and of the replacement, the
memory a call borrows from its caller and its errors; its page shows the
whole with examples ([README](../../../crates/pg-regex/README.md)). Its
spec says what it promises ([spec.md](spec.md)). This page says how it
is built and why.

## The problem

PostgreSQL's engine of regular expressions is Henry Spencer's. It
compiles a pattern into two things (`src/backend/regex/regcomp.c`). One
is an **automaton** of the whole pattern: a machine that reads a string
and says where a match can end. At each character it is in a **state**,
which records how far the pattern has got. The other is a **tree** of
the pattern's parts, which says how a match is divided among its groups.
A search (`regexec.c`) first finds where the match lies. Then it
**dissects** the match, that is, divides it along the tree.

Three things make it slow for a query over many rows:

- It builds the states of its automata during the search, and starts
  afresh at each call, so every row pays for them again.
- `regexp_replace` turns each row's string into an array of 4-byte
  characters before the search (`replace_text_regexp` in
  `src/backend/utils/adt/varlena.c`).
- It is called once a row, through PostgreSQL's interface of functions.

ClickBench is a benchmark of analytic queries. Its query 29 cuts the
domain out of every value of the column `Referer`. There
`regexp_replace` takes 87 per cent of the query's time, and the
building of states alone half of the query's time.

No ready engine of the Rust ecosystem gives PostgreSQL's answers. Where
a pattern could match a string in several ways, PostgreSQL chooses one
by rules of its own. The `regex` crate follows Perl's rules, and they
give other groups for some patterns. On `abb`, `^a?(?:ab)?(b*)$` gives
the group `b` in PostgreSQL and `bb` in Perl (see "PostgreSQL's tree").

## Goals and what they cost

- **PostgreSQL's answers or none.** The crate gives PostgreSQL's answers
  for the patterns it takes, on the terms of the contract's rule
  "PostgreSQL's answer or a refusal". It refuses every other pattern, so
  that its caller can leave that pattern to PostgreSQL. The cost: the
  crate takes a closed list of forms, and a new form is a change of the
  crate, of its tests, and of the tool that makes the files of
  PostgreSQL's answers they read (see "Tests against PostgreSQL").
- **Answers checked against PostgreSQL itself.** The tests ask a
  running PostgreSQL, with no code of Tessera between it and the crate.
  The cost: a tool that drives a server, files of its answers kept in
  the repository, and jobs of CI on PostgreSQL 18, 19 and master.
- **Fast over many strings.** A compiled pattern serves a batch of
  strings in one call, and walks bytes, not characters. The cost: the
  automata are built in full when the pattern is compiled, which takes
  time and memory, and the crate bounds both.
- **No memory in a call.** Once a pattern is compiled, a call over
  strings takes no memory, as the contract's rule "No memory in a call"
  states: the caller gives it a scratch area, memory it lends the call
  for its work, and the room for its answers. The cost: the caller
  sizes the scratch area for the longest string of the batch.
- **Work bounded by the bytes.** A call's work grows at most as the
  bytes and the number of its strings, times a constant of the
  pattern, whatever the pattern and the strings, as
  [`Regex::find_batch`](../../../crates/pg-regex/src/lib.rs) states;
  all the matches of a string of `n` bytes, at most `n + 1` times a
  constant of the pattern and of the replacement. The cost: where
  PostgreSQL's order of trying would be quadratic, its work growing as
  the square of the length, the crate stops it within a budget and
  finishes another way; and where the walks of a string's matches
  overlap past a budget of the string, the crate gives the string up,
  and its caller leaves it to PostgreSQL.
- **A call its caller can stop.** Every call over strings takes a
  budget of steps and does at most that budget and one unit of work,
  so that a caller inside a database can check for a cancel between
  its calls. The cost: a count of the steps in every build, a check
  before each unit where the budget does not cover the work, and a
  string a call does not finish taken again from its start.
- **Free of Tessera and of PostgreSQL.** The crate builds and packs by
  itself, with the two dependencies its contract allows and no unsafe
  code ([contract.md](contract.md)). The cost: what a caller such as
  Tessera needs around it, a cache of compiled patterns or a C API,
  lives in the caller.
- **PostgreSQL's answers without regard to case under any collation.**
  The crate folds a pattern by the cases its caller gives, as
  PostgreSQL folds it by its collation's. The cost: a caller builds the
  cases of each pattern's characters from its collation, and the
  crate's answers are as right as those cases.
- **PostgreSQL's answers with classes under any collation.** The crate
  reads a class of the collation, as `\w`, by the characters its caller
  gives for it, as PostgreSQL reads it by its collation's test of one
  character. The cost: a caller builds each class it gives by a test of
  every character of Unicode, and the crate's answers are as right as
  those classes; and a class of Unicode's size makes large automata, so
  the crate shrinks some of them and refuses the patterns that would
  take too long to build, by a measure, before any automaton.
- **PostgreSQL's constraints, with no cost to the patterns without
  them.** The crate reads the anchors anywhere and the bounds of a word
  as the assertions of `regex-automata`, and gives each walk the bytes
  beside its piece. The cost: those automata read a bound on bytes, so
  where the collation's class of words may hold characters past ASCII
  the crate gives up a string with a byte past ASCII where its search
  would walk it, and its caller leaves that string to PostgreSQL; and
  the search is kept twice, a copy for the patterns that hold a
  constraint and one for the others, whose machine code stays as it was.
- **A bound of the stack.** Compiling and every call take no more of
  the caller's stack than the crate documents, so that a caller whose
  process cannot catch an overflow can bound what it leaves below its
  own check. The cost: the automata of the engine's tree kept in boxes,
  a pointer away, and a test that holds the bound.

## The whole

A pattern is compiled once. Then a call over a batch finds the match of
each string and divides it among the groups, and two more calls write
the replacements. The picture uses words the sections below explain. A
**literal** is an exact run of characters of the pattern; a string
without the literals a pattern needs has no match. A **concatenation**
joins two parts of a pattern side by side, and its **division** gives
each part its piece of the match.

```
 compile, once                          a call, each string
 -------------                          -------------------
 pattern text                           bytes of the string
     |                                       |
     v                                       v
 parser of the forms ---> refusal       the literals: a string
     |                                  without them has no match,
     v                                  and they give the starts
 PostgreSQL's tree of parts                  |
     |                                       v
     v                                  bounds of a word that may
 the pattern's literals, and            read past ASCII: a string
 the automata of regex-automata,        with a byte past it given up
 a constraint as an assertion:               |
 the whole pattern, and the sides            v
 of each concatenation, with the        the match: the leftmost
 states from which every rest           start, the longest end, each
 matches                                walk given the bytes beside
     |                                  its piece
     v                                       |
 compiled pattern                            v
 (read-only, shared by threads)         the division along the tree
                                        (the left part's ends, the
                                        right part checked from the
                                        last; walks that stop where
                                        every rest matches)
                                             |
                                             v
                                        bounds of the match and of
                                        each group, in bytes
                                             |
                                             v
                                        the replacement, in two
                                        calls of its own, written
                                        into the caller's buffer
```

Query 29's pattern, `^https?://(?:www\.)?([^/]+)/.*$`, becomes this
tree. A **plain part** is a run of the pattern with no group that
captures, matched by an automaton:

```
                 .  concatenation
               /   \
  https?://(?:www\.)?   .  concatenation
     plain part       /   \
              capture 1    /.*
                  |       plain part
                [^/]+
                plain part
```

On `http://www.ex.com/a` the match is the whole string, tied by `^`
and `$`. The upper concatenation gives its left part the longest piece
after which the rest matches `([^/]+)/.*`: `http://www.`, 11 bytes,
since the rest, `ex.com/a`, matches. The lower one gives the group the
longest piece after which `/.*` matches the rest: `ex.com`. The
replacement `\1` writes `ex.com`.

The modules follow the picture: `parse.rs` reads the forms and the
constraints, folds a pattern read without regard to case by its
caller's cases, reads its classes by its caller's ranges and measures
it, `tree.rs`
builds PostgreSQL's tree, `literals.rs` and `automata.rs` build what a
call searches with, `search.rs` finds the match and divides it,
`replace.rs` writes the replacement, and `lib.rs` is the API over them.
The matches after the first are a sequence of searches from a place
inside the string, each the same search of the match from there (see
"The matches of a string one after another").

## A crate of its own

The engine is a crate of its own rather than a module of Tessera's
kernels. Its answers are checked against PostgreSQL directly, with no
node, expression or batch of Tessera between them, so a difference is
the engine's. It can grow forms without a change of Tessera, and other
programs can use it.

Refused: the engine inside `tessera-kernels`. Its tests would run
through the kernels' interfaces, and a crate that others can use is
worth the boundary.

## Automata of regex-automata

A **deterministic automaton** is a table: for a state and a byte, the
next state. A walk starts in the start state and reads a byte at a
time; some states say that a match ends here. The table has a column
for each **class of bytes**, a set of bytes the pattern never tells
apart, so that `[a-z]` costs one column, not 26. The crate builds such
automata with `regex-automata`, the lower layer of the `regex` crate,
and walks them a byte at a time itself. The walk needs nothing but the
table, so it takes no memory.

The crate turns its parsed pattern into the expressions of
`regex-syntax` (its `Hir`). `regex-automata` compiles an expression
first into a **nondeterministic automaton**, a list of states with
several moves for a byte, and builds from it a **dense** automaton, one
whose whole table is built at once, so a walk never stops to build a
state. Each automaton is built:

- to report every position where a match ends (`MatchKind::All`). The
  default, Perl's leftmost-first rule, drops the paths of lower
  priority after a match: on `ab` the automaton of `a|ab` would stop
  at `a`, where PostgreSQL takes `ab`;
- tied to the position it starts from (`StartKind::Anchored`), since
  every walk starts at an end of what it reads: at its start forward,
  at its end backward;
- reversed, only for the walks from an end back to a start
  (`thompson::Config::reverse`). The expressions carry no groups, as
  the tree holds them, and a reverse automaton requires that;
- within the bounds of the nondeterministic automaton it is built
  from, of its own memory and of its building (see "Limits").

A match is seen a byte late in these automata. The state after a byte
says whether a match ended before it, and the walk feeds the end of
the input to see a match that ends at the end.

**Assertions.** `regex-syntax` puts a constraint into an expression as
an **assertion**, a `Look`: `Start` and `End`, of the whole input;
`WordAscii`, a bound of a word, where one of the byte before and the
byte after is a byte of a word, and `WordAsciiNegate`, no bound;
`WordStartAscii`, no byte of a word before and one after, and
`WordEndAscii`, its mirror. Its bytes of a word are `[0-9A-Za-z_]`,
and a missing byte, before the input or after it, is none. A dense
automaton takes them all, each in one of two ways:

- **A look behind** is in the start state, which `regex-automata`
  chooses by the byte before the walk, or by none at the input's start;
  `Start` holds only with none. The start states differ only by the
  looks the nondeterministic automaton reaches from its start before
  any byte, so an automaton whose matches begin with no look has one
  start state for every byte.
- **A look ahead** is in the match seen a byte late: the state after
  the byte past a piece says whether a match ended before that byte, as
  `regex-automata`'s own search reads the byte past its span, and `End`
  holds only on the end of the input.

An automaton built reversed reverses each look, `Start` to `End` and
the start of a word to its end, and its start state takes the byte
after the piece. A look of a word splits the bytes into runs of bytes
of a word and of other bytes, before the pattern's own classes, and
marks the states a byte of a word enters, which can double the states.
Over everyday patterns of bounds, as `\yphoto\y`, `\m[a-z]+\M` and
`\y\w{1,20}\y`, no automaton grew past 1.5 times the states of its twin
without them, and the memory about doubled where a bound splits the
classes of bytes, as `\yphoto\y` from 8 classes to 16; beside `\w`,
which splits there already, a bound adds no class. The bounds of a word
beyond ASCII, `WordUnicode` and its kin, mean Unicode's `\w`, not a
collation's, and a dense automaton takes them only where it quits on
every byte past ASCII anywhere in the input. No setting takes a
caller's characters of a word (see "The bounds of a word: read on
ASCII, the rest given up").

Refused:

- The `regex` crate. Its groups follow Perl's rule, and its searches
  for groups fill caches that grow.
- The lazy automata of `regex-automata` (`hybrid`). They build their
  states during a search, in a cache that takes memory.
- An engine all of our own. Building a deterministic automaton from a
  pattern is the larger part of an engine, and `regex-automata` has it,
  tested. The crate's own code is the parser, the tree and the division.

## The forms taken, the rest refused

The parser takes the forms that
[`Regex::new`](../../../crates/pg-regex/src/lib.rs) lists, those of
query 29's pattern and of patterns like it, and refuses everything
else, PostgreSQL's errors of syntax among them. A pattern it refuses
goes to PostgreSQL, which gives the answer or the error itself. So a
refusal is always safe, and the parser is strict where it is not sure.
The one danger is to take a pattern that PostgreSQL reads otherwise.

The main forms left out, and why; whatever `Regex::new` does not list
is left out too:

- **Back references**, such as `\1` inside a pattern, which matches the
  text group 1 matched. An automaton has a fixed number of states and
  cannot remember any text a group took, so PostgreSQL's engine has a
  matcher of its own for them.
- **Quantifiers that prefer the shortest**, such as `*?`. They change
  the tree and the division (the shortest left part, `crevcondissect`)
  and mix with the greedy ones, which prefer the longest.
- **A quantified group that captures, and `|` over a group that
  captures.** PostgreSQL divides them by rules of their own: nodes of
  iteration and alternation in its tree in the general case
  (`citerdissect`, `caltdissect`), and repetitions it rewrites around
  the group in others.
- **A class of the collation whose characters the caller does not
  give**, such as `\d` and `[[:alpha:]]` read by `Regex::new`. Its
  characters depend on the **collation**, a database's rules for
  classifying characters, which the crate cannot know (see "A class of
  the collation: the caller's classes"). The four classes fixed
  whatever the collation are taken by every reading.
- **Collating elements, equivalence classes and the other escapes
  inside a bracket expression**, such as `[[.a.]]`, `[[=a=]]` and
  `[\n]`, and a `[` as a plain member of one: syntax the parser leaves
  out.
- **Flags other than `i`, embedded options and directors.** Flags are
  the letters of `regexp_replace`'s fourth argument that change how a
  pattern is compiled, such as `n` or `x`. Options and directors, such
  as `***=` and `(?i)`, change how the rest of the pattern is read. All
  of them are rare, and each is a rule of its own. The flag `g` is no
  form of a pattern: it compiles nothing, and its caller reads the
  matches one after another (see "The matches of a string one after
  another"). The flag `i` is a reading of the whole pattern, by the
  cases its caller gives (see "A pattern without regard to case: the
  caller's cases").
- **The constraints that look ahead and behind**, as `(?=...)` and
  `(?<!...)`, each of which holds a pattern of its own: `regex-syntax`
  does not parse them, and `regex-automata` has no such assertion.

**The constraints taken.** PostgreSQL makes a constraint into arcs of
its automaton and no node of its tree (`parseqatom` in `regcomp.c`), so
it is zero-width and changes no rule of preference. In an advanced
expression `^` and `$` are anchors anywhere, also after `|` or `(`
(`regc_lex.c`): PostgreSQL splits a pattern at `|` first, so `^a|b` is
`^a` or `b`, and matches `b` in `/b`. `\A` and `\Z` are the start and
the end of the string. The SQL functions compile a pattern with no
flag `n` or `w`, under which `^` and `$` would also match beside a
newline, so `^` is `\A` and `$` is `\Z`, as the crate reads them. Every
reading takes, as the anchors read no fact of a collation:

- `^`, `$`, `\A` and `\Z` anywhere a part may stand: beside a `|`
  outside every group, as `^\s+|\s+$`; inside a group, as `(^|/)x` and
  `x(,|$)`; alone and around nothing, as `^`, `$` and `^$`; one after
  another, as `^^a`; and where they can never match, as `a^b`, which
  matches nothing in both engines.
- A quantified part that holds a constraint, where the forms take any
  quantified group that does not capture, as `(?:^a)*` and `(?:\y)?`,
  and `(^)+` read without its groups, which is `(?:^)+`. PostgreSQL
  takes them, its own regression output among the proofs: `'a' ~
  '($|^)*'` and `'a' ~ '(^)+^'` are true. They need checks, not code:
  `regex-syntax` repeats at most once a part that matches the empty
  piece alone, as `(?:\y)*`, which is the same language, and the tree
  holds them in a plain part.

And `Regex::with_options` takes the bounds of a word `\y`, `\Y`, `\m`,
`\M`, and `[[:<:]]` and `[[:>:]]` as a whole bracket expression of
seven characters, where the class `alnum` its `Classes` give, whole or
over ASCII alone, holds among the characters of ASCII the letters and
digits and no other (see "The bounds of a word: read on ASCII, the rest
given up").

It refuses, so that the caller leaves the pattern to PostgreSQL:

- a quantifier right after a constraint, as `^*`, `\y+` and `$?`,
  which PostgreSQL rejects as "quantifier operand invalid";
- `(^)+` with its groups, a quantified group that captures, which the
  crate's tree cannot divide, as for any such group;
- `[[:<:]]` inside a larger bracket expression, as `[[:<:]a]`, an
  unknown class to PostgreSQL; and a constraint's escape inside a
  bracket expression, as `[\A]` or `[\y]`, which PostgreSQL rejects
  too, as a bracket expression takes the escapes of a character and of
  a class alone;
- `\b`, a backspace to PostgreSQL, and `\B`, a backslash, as escapes
  the forms leave out; and `\z`, an error to PostgreSQL;
- a bound of a word compiled with no `alnum` given, as by `Regex::new`
  and `Regex::new_without_groups`, or with an `alnum` whose characters
  of ASCII are not the letters and digits.

Each refusal is a form, at the byte of its form: the quantifier for
the first, and the `\` or the `[` of a bound for the last.

Refused, as ways to take the anchors:

- **Every anchor as an assertion, the flags dropped** (see "The
  match"). The comparison of the literals at the string's start, the
  search with no walk for the start, the one match of `^` and the walk
  back from the end with no tail would go, and the automata of every
  anchored pattern taken before would change; query 29's key is one.
- **The flags derived from the expression's properties**, as
  `look_set_prefix` of `regex-syntax` says a pattern is anchored. It
  would also tie `^a|^b` and `(^a)`, but strip an assertion out of an
  expression the parser built, where the flags come from the parsed
  pattern; no query asks `^a|^b`.
- **An engine of constraints of the crate's own**, as a pattern split
  at a `|` on top into branches, each with its flags, searched apart.
  It takes `^\s+|\s+$` alone, not `(^|/)x` or `x(,|$)`, and the
  leftmost and longest of several searches is a rule of its own to
  keep.

## Limits

A pattern of the forms is still refused past the limits that
[`Regex::new`](../../../crates/pg-regex/src/lib.rs) lists: of its
characters, of the depth of its parentheses, of its groups, of the
ranges of its bracket expressions and classes, of its size once its
counts are written out, of the measure of a pattern that names a
class, of the memory of its automata and of their building, and of
the nondeterministic automata they are built from.
A refusal for a limit is an error of its own kind, apart from a
form not taken, so that the tests can tell the two.

The limits keep compiling small, fast and shallow:

- **Memory.** All the automata of a pattern share one bound of memory,
  with the bits of "Walks that stop where every rest matches" and the
  searches of the literals. The automata a pattern needs are built
  first. The searches and the third automaton of each concatenation (see
  "The division") take what is left, and are given up where it does not
  suffice, never the pattern. The nondeterministic automaton each is
  built from has a bound of its own, which `Regex::new` lists. It bounds
  the memory of compiling an expression, which neither the bound of the
  automata kept nor that of their building counts. Its price:
  `(?:.{100}){100}$` is refused, as the nondeterministic automaton read
  backward passes it. Read backward, a class of Unicode's size, `.`
  among them, makes many states, which `regex-automata`'s option
  `shrink` joins: a nondeterministic automaton read backward that stays
  small built as it is is built again shrunk, so that it fits its share
  of building, and a larger one, which shrinking would only slow on its
  way to a refusal, is kept as it is (`SHRINK_WITHIN` in
  `crates/pg-regex/src/automata.rs` holds the bound and its reasons;
  see "The automata of a class of Unicode's size").
- **The measure of a pattern that names a class.** Many copies of a
  class of Unicode's size take long to build or to refuse, so such a
  pattern is refused before any automaton where its measure passes a
  limit (see "The automata of a class of Unicode's size").
- **Building.** The building of an automaton can take far more memory
  than the automaton keeps, as it keeps for each state a set of
  positions of the pattern. A second bound shares that memory out among
  the automata equally. It gives less to an automaton with many classes
  of bytes, as its building walks every state's set once a class.
  Measured in a build that optimizes, the costliest patterns tried
  compile or are refused in about a tenth of a second. The price: a
  pattern of many groups whose parts are costly to build, as 22 groups
  of `(.+.)` joined by `/`, is refused, and PostgreSQL runs it.
- **Depth.** The parser recurses once a level of parentheses. The tree
  (see "PostgreSQL's tree") grows by two concatenations and a capture
  node at most for each group that captures, and deeper for groups
  inside groups. The compiler of `regex-automata` recurses once a level
  of its expression. The limits of parentheses and of groups bound all
  three, and the tests check them with groups side by side as well as
  nested. The stack they take has a bound of its own, which
  [`Regex::new`](../../../crates/pg-regex/src/lib.rs) documents, with
  the shapes a search found to take the most and what they took, and a
  test holds with those shapes, each on a thread under it: the tree's
  recursion, some 80 levels at most, and at its bottom the compiler's
  walk of a part nested 16 deep. So the engine keeps the automata of
  each concatenation of the tree in boxes, built in a function of their
  own: the recursion that builds the tree then holds pointers at each
  level. Held in its frames, the automata took some 18 KB of the stack
  a level in a release build, and 32 groups 16 deep, compiled and
  called through Tessera's entry points in a release build, took some
  1.5 MiB, past the daylight a database keeps below its own check of
  the stack.

PostgreSQL bounds a pattern otherwise. It refuses one whose automaton
needs more room than `REG_MAX_COMPILE_SPACE` in `regguts.h` allows:
"regular expression is too complex". Its removal of empty arcs, the
moves of its automaton that read nothing (`fixempties` in `regc_nfa.c`),
grows as the square of a run of parts that can match the empty string.
So a short pattern such as `(?:(?:a?){50}){50}` may pass that room. The
crate does not copy that measure, which is a detail of PostgreSQL's
automata, and no limit of size could promise that PostgreSQL compiles a
pattern the crate takes. A caller that must give PostgreSQL's errors
compiles each pattern in PostgreSQL as well, as `Regex::new` says.

## A pattern compiled without its groups

PostgreSQL compiles a pattern without its groups whenever its caller
asks for no piece of the match: for `~`, `!~` and `regexp_like`, for
`regexp_count`, for `regexp_instr` and `regexp_substr` without a
subexpression, and for `regexp_split_to_table` and
`regexp_split_to_array`. Its flag `REG_NOSUB` turns every group that
captures into one that does not, but those a back reference names
(`removecaptures` in `regcomp.c`). The answer of such a call does not
depend on how a match would be divided among groups. So the patterns
the crate refuses only for that division, a quantified group that
captures, as `(www\.)?`, and `|` over a group that captures, as
`(a|b)+c` or `(a)|b`, have an answer the crate can give.

[`Regex::new_without_groups`](../../../crates/pg-regex/src/lib.rs) is
the crate's second way to compile, and its documentation holds its
rules. Its parser reads each `(` that does not begin `(?:` as `(?:`, so
the pattern has no group that captures. Its forms are those of
`Regex::new` with every group not capturing; a back reference stays
refused, as PostgreSQL keeps the group it names. The value is an
ordinary `Regex`: its `groups` is 0, `get(0)` holds the bounds of the
match, and a `Replacement` may read it as it reads any pattern without
groups. Its tree is one plain part, so a call divides nothing: the
walks of "The match" answer it.

PostgreSQL decides to drop the groups when it compiles, and the
decision changes which forms a pattern may take. So the crate makes it
where it compiles, in the parser beside its forms. The automata, the
tree and the division do not change: a pattern without groups is a
plain part, which they already serve.

The limits are those of `Regex::new` but the count of groups: of the
characters as written, so `(a)` counts three, of the depth of the
parentheses, and, on the pattern so read, of its size and of the
memory of its automata and of their building. The two ways build
other automata, so near a bound of memory one may take what the other
refuses:

- Without groups, a pattern needs two automata at most, the one of the
  whole pattern and the one that finds the leftmost start, where
  `Regex::new` builds two or three more for each concatenation. So 22
  groups of `(.+.)` joined by `/`, which `Regex::new` refuses, are
  taken.
- With both anchors, `Regex::new` may check a match by the sides of
  its tree's first concatenation, where the second way needs the
  automaton of the whole pattern. So `^(.*)a(?:a|b){20}$` is taken by
  `Regex::new` and refused without its groups, as the automaton of the
  whole pattern read forward needs some 2^21 states; the list written
  by hand holds two more such patterns, `^(.*)(x.{70})$` and
  `^x(.*)(y[a-z]{30})$`.

A caller that compiles a pattern both ways gets each way's answer or a
refusal, and leaves a refused pattern to PostgreSQL, as any other.

Refused:

- **A flag of `Regex::new`**, or a call that skips the division over a
  pattern compiled with its groups. The forms a pattern may take
  depend on the reading, so a pattern compiled with its groups would
  still refuse `(www\.)?`.
- **A type of its own for a test.** The value answers as any pattern
  without groups, and a second type would double the API for no rule
  of its own.
- **A call that answers only whether a string holds a match**, such as
  `is_match_batch`. It would stop at the first proof of a match: the
  first start found walking back from the end, or the first end
  walking forward. Its saving is bounded from above by the find's work
  on the strings that match: counted over a caller's filters, 2 to 10
  per cent of their cycles where a tenth of the strings or fewer
  match, and 61 to 69 per cent where most or all do. Only the call's
  own count would show the saving itself, and it would be one more item
  of the public API.

## PostgreSQL's tree

The crate builds the tree as PostgreSQL's parser does for the forms it
takes (`parse`, `parsebranch` and `parseqatom` in `regcomp.c`):

- A branch gathers its parts into one plain part until it meets a part
  with a group that captures. There it becomes a concatenation of what
  came before and of a second concatenation: that part, then the rest
  of the branch, read the same way. An empty side is dropped. So the
  concatenations nest to the right.
- A group that captures is a capture node over the tree of its
  contents; a group inside a group, `((x))`, is two capture nodes.
- A group that does not capture, with no group that captures inside
  it, is a piece of the plain part around it. With one inside, its tree
  takes that group's place in the branch.
- `|` with no group that captures in its branches is a plain part.

PostgreSQL also keeps a plain node for a `^` with nothing else before
the first group, and for a `$` with nothing else after the last. Each
matches only the empty piece and takes it in every division. So the
crate, which takes those anchors apart as flags (see "The match"),
drops both and divides every match the same.

A constraint elsewhere, as `\y` before a group or `^` after a `|`, is a
part of its branch like any other: PostgreSQL's `parseqatom` puts it in
the plain run of its branch, and the crate keeps it there, a leaf of
zero width. It captures nothing and matches only the empty piece, so the
rules of division and of preference do not change for it:
`regexp_match('ab', '(^|a)(b?)')` is `{a,b}`, the longest match from 0,
and `substring('xab' FROM '(a|^)b')` is `a`.

The shape matters, because the division depends on where the
concatenations are. On `abb`, `^a?(?:ab)?(b*)$` is a concatenation of
the plain part `a?(?:ab)?` and the group. The plain part takes its
longest piece, `ab`, and the group takes `b`. Perl's rule takes `a`
for `a?` first and leaves `bb` to the group.

## Literals before the automata

Most strings a pattern meets do not match it, and many patterns hold
literals that every match must have. The crate takes them from the
pattern when it is compiled. It looks for them before any automaton,
with the **prefilters** of `regex-automata`, its searches for literals,
which run on the vector code of `memchr` and `aho-corasick`: the
processor's instructions that compare many bytes at once. There are two
kinds:

- **The literals a match begins with.** `regex-syntax` gives the set
  of literals of which one begins every match, when the set is finite.
  Without anchors, the places where one of them occurs are the only
  places a match can start, its **possible starts**. Each, from the
  left, is tried by a walk of the whole pattern from it. The first from
  which a match ends is the leftmost start.
- **A literal every match holds.** It is read from the parsed pattern: a
  run of characters that every match passes through once. Such a run is
  made of the plain characters of the pattern's top concatenation,
  through groups and parts repeated exactly once, as `(?:bc){1}`, and
  any other part breaks it. Inside a part repeated at least once, such a
  run of that part counts too, as `ab` in `x(?:ab)+y`. The crate
  searches the first 16 bytes of a run. A run may lie in the common
  start of the literals a match begins with. Then a string that can
  match already has it: with `^` it begins with it, and without anchors,
  where the possible starts are searched, each of them does. Such a run
  is skipped. Of the rest it takes the longest. So `google.*yandex`
  looks for `yandex`. A string without it has no match.

The search of the possible starts and their walks share a budget of
**steps**, a step being a byte read or the end of a piece: the string's
length and one. The first walk that sees a match end gives the leftmost
start, even when the budget runs out before that walk ends; the match's
end then comes from a walk forward. Where the budget runs out before a
start is found, the call finds the start by the walk from the string's
end (see "The match"). It does so too where a literal could begin
before the possible start found and run past the span searched. That
walk goes down to where the search stopped: the possible start whose
walk the budget cut, or else one past the last possible start refused,
as no match starts before it. So a string dense with possible starts
costs at most one walk more than without the literals.

The scan for a literal every match holds is a walk of its own, outside
that budget. A check that refuses nothing costs that scan on every
string. So a batch drops the check once it refused none of the first
sixteen strings it ran on.

The anchors change what is used. With `^`, a string that does not begin
with the common start of the literals a match begins with has no match,
which one comparison tells. The comparison is made only before the check
of a literal every match holds, and spares that check's scan. It is
dropped with that check. Alone it would gain nothing, as the walk from
the start refuses such a string as soon. With `$` and no `^`, no literal
is used: the walk from the end, which comes first, mostly stops in a
byte or two, less than a scan.

A constraint holds no character, and `regex-syntax` reads an
assertion as the empty literal, so the literals pass through it:
`\yphoto\y` begins with `photo`, and `(^|/)x` with `x` or `/x`. A run
every match holds passes through a constraint too. Each literal so
found is held by every match, whatever the characters beside it, and
the walk from a possible start reads the constraint by its neighbours.

A literal search is used only where `regex-automata` calls it fast. A
set of many short literals, such as the ten digits, is not.

Refused: a literal search of the crate's own, without vector code:
several times slower, for a few lines saved.

## The match

PostgreSQL takes the leftmost position where some match starts. For a
pattern whose parts prefer the longest, as all the forms taken do, it
takes the longest match from there (`find` in `regexec.c`). Without
back references the dissection that follows always succeeds, so this is
the match. Where the literals do not give the start, two walks find
the match:

1. A reverse automaton of the pattern followed by any bytes walks from
   the end of the string to its start. It is in a state of match at
   every position where some match starts; the leftmost is the start.
   The tail is any bytes rather than any characters, so that it adds no
   classes of bytes to the automaton. The pattern matches whole
   characters, so a match that is not empty starts at a boundary of
   characters. An empty match may be seen inside a character, but then
   an empty match starts at 0 too, further left, and the leftmost wins.
2. A forward automaton of the pattern walks from that start. It passes
   a state of match at every position where a match from the start
   ends; the last is the end.

With `^` the start is the string's start, and the first walk is not
made. With `$` a match must end at the string's end: the first walk
uses the pattern tied to the end, and the second is not made. With
both, the match, if any, is the whole string. Then the division of the
concatenation on top of the tree says whether the string matches, or,
without one, a forward walk of the pattern.

**The flags of an anchored pattern.** "With `^`" and "with `$`" above
mean two flags of the parsed pattern, `start` and `end`. The parser
reads every anchor as a node of a constraint. Then it takes the first
part of a concatenation on top of the pattern for the flag `start`,
where that part is the start of the string and what is left is not
empty, and then the last part for the flag `end`, where it is the end
of the string and what is left is not empty. So the flags stand where
a `^` or `\A` first and a `$` or `\Z` last stand with no `|` outside a
group, around a pattern that is not empty, and such a pattern builds
automata with no assertion in them; `\Aabc\Z` is `^abc$`. Every other
anchor stays a node, in the automata an assertion. A pattern with a
flag may still hold such nodes, and keeps the fast paths of its flag:
`^^a` is `start` and a node `^` before `a`; `a$$` a node `$` after `a`,
then `end`; `(^|/)x$` a group of a node `^` or `/`, then `x`, then
`end`; and `^$`, by the order above, `start` and a node `$`, as `end`
would leave nothing. Each fast path stays right with nodes inside, as
the walk from 0 starts with no byte before it, and the walk back from
the end with none after it. `^a|b` keeps no flag, a node `^` in its
first branch, and `(^a)` none, its top a group. The model reads the
flags from the parsed pattern it shares with the crate, so a wrong
flag would be wrong in both: PostgreSQL's answers in the corpus are the
checks of the flags.

**Each walk given the bytes beside its piece.** PostgreSQL's walk over
a piece starts with the character before the piece, or the start of
the string, and reads one character past a piece that ends inside the
string (`longest` in `rege_dfa.c`). So every constraint of a part, in
the search and in every division, sees its true neighbours. The
crate's walks receive the whole string and the bounds of their piece,
so each can do the same. A walker learns, when it is built, whether it
looks behind and whether it looks ahead, each by a test that is exact
or wider, never narrower, as a walker taken for one that looks at
nothing feeds the end of the input where the byte beside it decides:

- **Behind**: it asks its automaton for the start states of no byte, of
  a byte of a word and of another byte, the three its assertions can
  tell apart, and looks behind where they differ. That is exact:
  `regex-automata` builds them apart by the looks reached before any
  byte, the looks behind an empty part among them, as `^` in `x*^a`,
  and gives equal states one id. So `photo\y` and `x(,|$)`, whose
  matches begin with no look, keep one start state.
- **Ahead**: it looks ahead where its expression holds `End` or a bound
  anywhere, as `regex-syntax` reports an expression's looks; a walker
  read backward, where it holds `Start` or a bound, as its automaton
  reverses them. That is wider than exact, and safe: where no look is
  pending at the end of a piece, the byte after it gives the match the
  end of the input gives.

A walk over a piece from `begin` to `end`, where its walker looks
behind, starts in the start state of the byte before `begin`, or of
none at the string's start: one of the three states the walker keeps,
chosen by a test of the byte, with no call. Where it looks ahead and
`end` lies inside the string, it ends by the state after the byte at
`end`, a match there being one that ends at `end`; at the string's end
it ends by the end of the input. That is the walk's one step at its
end, as the end of the input is. A walk backward is the mirror. A
walker that looks at no neighbour keeps one start state and the end of
the input.

So every walk sees the bytes beside its piece: the walk back to the
leftmost start, whose end at the place of a search reads the byte
before that place; the walks from the possible starts of the literals;
the walk to the last end and the check of a match tied by both flags;
and the walks of each division, the third automata among them. A
constraint that a part which may be empty precedes or follows meets
its true neighbours too: `regexp_match('abx', '(ab\yc?|a)(b*)')` is
`{a,b}`, as the first branch's bound reads the `x` after `ab`, so the
left side's longest piece is `a`.

**A copy of the search for a pattern that holds a constraint.** The
tests of what a walker looks at cost a pattern without a constraint a
few instructions a walk, and a load from the stack in the loop of a
division's walk within a count; over the patterns of a caller's
queries they took up to 2.7 per cent more instructions. So the search
is generic over whether its pattern holds a constraint, from a call
down to each walk. The engine notes, when it is built, whether its
expression holds an assertion, and each call chooses once, before
anything else it does: `find_batch`, `find_batch_from` and
`Matches::next_match` test the note, and the search of a pattern that
holds a constraint is a call out of line, on a path marked cold. The
walks of the other copy test no field of the walker: they start in its
first start state and end on the end of the input, as they did before
the crate took constraints. The walker keeps three start states, so
that the compiler lays them after the automaton and the first lies
where the one start state lay. Read in the machine code, every function
of the copy for a pattern without a constraint is the one it was,
instruction for instruction; what the choice adds is a test of the note
at the start of each call.

**The starts at a bound of characters.** The walk back for the
leftmost start marks every place where a match starts, and an empty
match seen inside a character means one at 0 too, further left (see
above). With constraints that no longer holds: `\Y` alone of the forms
can match inside a character, as between two bytes of `é` neither is a
byte of a word, while PostgreSQL's places are characters. So for a
pattern that holds `\Y`, the walk back takes a start only where the
byte there begins a character, or at the string's end, in the search
of the first match and in the marks of every match; the other patterns
keep every place. A start inside a character can only be of an empty
match, as every other part reads whole characters, and the divisions
take a place among the ends of their left side, which lie at bounds of
characters.

Refused:

- **The start state asked of `regex-automata` at each walk**: a call, a
  classification and a check of an error a walk, where the walker can
  keep the three states.
- **The next byte fed at the end of every walk**, also of a walker that
  looks at nothing: a load and a branch a walk for every pattern, for
  an answer the end of the input already gives.
- **The looks a match can end with, as `regex-syntax` counts them**
  (`look_set_suffix_any`), for the test ahead. It stops at the first
  part from the end whose longest match is not empty, also where that
  part can match the empty piece, so it misses `\y` in `a\yb?`, `$` in
  `x$a*` and `\y` in `x*\y\w+` read backward; a walker would then take
  `ab\y` over the piece of `ab` in `abx`, whose `x` denies the bound.
  And **the exact test over the built automaton**, a state whose match
  after some byte differs from its match at the end of the input: more
  code for what the wider test costs, a load and a branch at the end of
  a walk of a pattern with a constraint.
- **A tail of any characters in place of any bytes** for the walk back
  of a pattern with `\Y`: more classes of bytes in that automaton, where
  one test of a byte at a mark does.
- **The tests in every walk, with no copy of the search.** Three shapes
  were read in the machine code before the last: the tests as first
  written put two loads from the stack in the loop of a division's walk
  within a count and 6 or 7 instructions before a walk; the code of the
  neighbours out of line changed the form of every loop over the bytes;
  and the start state chosen by an index returned out of line kept that
  change. The last, the step at the end inline, left every loop over
  the bytes as it was but the division's walk within a count, one load
  more, and still passed, in the counts above, the threshold they were
  judged by, at most 2 per cent more instructions than the code before;
  so the copy came.

## The division

A concatenation over a piece from `b` to `e` gives its left part the
longest piece `b..m` that the left part matches and after which the
right part matches `m..e` (`ccondissect` in `regexec.c`). PostgreSQL
tries the left part's ends from the longest down, and checks the right
part from each by a walk to the piece's end. Where the longest end is
right, one check does. Where many ends fail, the work is quadratic, as
`^(.*)a*ba*$` over `b` and many `a` shows. The crate keeps PostgreSQL's
order within a budget, and its walks of the right part stop where every
rest matches (see "Walks that stop where every rest matches"):

```
 piece:   b . . . . . . . . . . . . . . . . . e
 left:    walks forward, marks its ends in the bits
          m1      m2    m3          m4
 right:   from the last end down:   m4 -> fails
                              m3 -> matches to e: m = m3
 budget:  the piece's length and one, with four more for
          the first walk; each walk is charged four. Past
          it, the right part walks back from e and stops
          at the first of its starts that is marked
```

1. A forward automaton of the left part walks from `b` until no match
   can follow or it reaches `e`. It marks each `m` where the left part
   matches `b..m`, a bit a position in the scratch area the caller gives
   (see "Calls over a batch, without memory"). These are the candidates.
2. From the last candidate down, a forward automaton of the right part
   walks from `m` and says whether the right part matches `m..e`. The
   first candidate it accepts is `m`.
3. The walks of step 2 share a budget: the piece's length and one, in
   steps. Each walk is charged four steps more for its start, as a
   walk's call costs about the instructions of four steps; the budget
   holds those four for the first walk.
4. Past the budget, a reverse automaton of the right part walks from
   `e` down. It stops at the first position that is both a start of
   the right part and a candidate: that is `m`, the largest.

Then the left side and the right side are divided the same way, and a
capture node records its piece. Where every rest matches soon after the
right part starts, as after the `/` of `/.*`, step 2 takes a few steps
where a walk of the whole piece would take all of them. Where it does
not, the budget and the walk back bound the right part's cost at two
walks of the piece.

The right part forward is a third automaton of the concatenation, and it
can be far larger than the right part back. Take `^x(.*)(y[a-z]{30})$`.
The right part of its upper concatenation, `(.*)(y[a-z]{30})`, read
forward must keep where each `y` of the last 31 bytes was: some 2^31
states. Read backward, it reads 30 letters and a `y` once. So the third
automaton is built last, from the memory the others left. Where it does
not fit, or its building passes its share, it is given up, and its
concatenation divides by two walks. The right part walks back from `e`
and marks every start of the right part. The left part walks forward and
takes the last of its ends that is marked. The third automata refuse no
pattern the others let pass, and make the memory of building grow by a
third at most.

Refused: PostgreSQL's order alone, which is quadratic; and the two
walks of the whole piece alone, which walk the right part to `b` even
where every rest matches after a few bytes.

## Walks that stop where every rest matches

A walk that asks where the last match from a start ends, or whether a
part matches up to the end of a piece, can stop early. After the `/`
of `/.*`, every rest matches: the answer is yes, and the end is the
piece's end. When an automaton for such walks is built, the crate finds
the **settled** states, from which every rest of valid UTF-8 matches:

- a settled state matches at the end of the input;
- from it, every character, read byte by byte, leads to a settled
  state again.

The crate takes the largest such set. It starts from the states that
match at the end. It refuses each from which some character leads to no
match or to a state refused. It passes each refusal back to the states
that lead there, with a list, until nothing changes. The characters are
walked as `regex-syntax`'s runs of UTF-8 bytes, a class of bytes at a
time. This is done once, when the automaton is built, and the tests
hold its time to a small part of the building. The set is a bit a
state, from the pattern's memory.

A walker that looks ahead (see "The match") adds a third condition: the
state after the first byte of every character is a state of match, so
that a match ends there whatever character follows, also at the end of
a piece inside the string, where the walk reads the byte after the
piece. Without a look ahead the third condition follows from the first,
so the settled states of a pattern without a constraint do not change.
The states searched are those reached from every start state the
walker keeps.

A match is seen a byte late, so a walk that meets a state of match
asks whether the state before was settled, and stops there. That costs
a read of a bit on a step that matches, and nothing on a step that does
not. The walks that look for the last end or the end of a piece stop
so: the whole pattern from its start and from the possible starts of
the literals, and the right parts of the divisions. The left parts'
walks, which must mark every end, and the walks back do not.

`[^/]*$` after a `/` is not settled: a rest with another `/` fails. For
bytes that are not UTF-8 a stop may give another answer than a full
walk, which the crate does not promise anyway; its bounds stay within
the string, and its steps within their bound.

Refused: a special case of a pattern that ends in `.*`, which would
miss `.*.*`, `(?:a|[^a])*` and the like; and a look at the states every
so many bytes, which a tail of characters of several bytes can step
over every time.

## Characters and bytes

PostgreSQL counts the length of a match in characters, and the crate's
automata read bytes of UTF-8. They match whole characters. So a match
that is not empty starts and ends at boundaries of characters, and from
one start a match longer in bytes is longer in characters. The longest
match in bytes is therefore PostgreSQL's longest in characters. The
crate gives its bounds in bytes, which is what a caller that copies
pieces needs.

Bytes that are not UTF-8, and the character U+0000, cannot reach a
server in UTF-8 as text, so PostgreSQL has no answer for them to compare
with; [`Regex::find_batch`](../../../crates/pg-regex/src/lib.rs) says
what the crate promises for them. The **collation**, a database's
rules for comparing and classifying text, changes the answers of a
pattern only through the facts its caller gives: the cases of a
pattern read without regard to case (see the next section), and the
characters of the classes of the collation a pattern reads (see "A
class of the collation: the caller's classes"). A pattern read with
regard to case that reads no such class has the same answers under
every collation.
PostgreSQL refuses regular expressions under a collation that is not
deterministic, one that may call different strings equal
(`regc_pg_locale.c`), and the caller leaves those to it.

## A pattern without regard to case: the caller's cases

PostgreSQL compiles a pattern **without regard to case** under the flag
`i`, which `~*` and `!~*` and the flags of `regexp_replace`,
`regexp_like` and `regexp_match` give. Its compiler folds the pattern,
not the string (`regc_locale.c`), but for a back reference, which the
core compares by the lower case of each character: the text its group
matched with the text at its place (`casecmp`). The crate refuses back
references, so it needs no case of a string's character; a reading of
back references without regard to case would need those cases too. A
plain character of the pattern, and a single member of a bracket
expression, stands for its lower and its upper case (`allcases`). A
range written with `-` stands for itself and the lower and upper case of
each of its characters (`range`). A bracket expression with `^` is
complemented after. Each case comes from the collation's mapping of one
character, and the mapping differs from one collation to another:

- a collation of the C character type, as `C`, maps the letters of
  ASCII alone;
- the builtin provider's `pg_c_utf8` and ICU give Unicode's simple
  mappings, `é` with `É` and `ſ` with `S`;
- libc gives its locale's, so a Turkish locale gives `İ` as the upper
  case of `i`; the database's default collation of libc keeps the
  rules of `C` for ASCII.

So one pattern without regard to case has other answers under other
collations. The pattern `i` matches `I` under `pg_c_utf8`, and `İ`, not
`I`, under a Turkish collation of libc that is not the default. The
mapping gives a lower and an upper case, not always the character
itself: under `pg_c_utf8` the letter `ǅ` gives `ǆ` and `Ǆ`, so the
pattern `ǅ` without regard to case does not match the string `ǅ`.

The crate cannot know a collation's mapping by itself. It depends on no
code of PostgreSQL and on no library of collations, by the contract's
rule "Free of Tessera and of PostgreSQL", and the mapping of a locale of
libc is the system's. A caller inside a database can ask the mapping of
its collation for the few characters a pattern folds. So the crate
compiles a pattern without regard to case by the cases its caller
gives: a row for each character the pattern folds, of the character,
its lower case and its upper case.

**`Cases` and `Options`.** `Cases` is a view of the caller's rows,
checked ascending by the character when `Cases::new` makes it, so that
a lookup is a binary search. `Options` reads a pattern with its groups
or without them, and with regard to case or without it, by a `Cases`;
`Options::new()` is the reading of `Regex::new`, and
`Regex::with_options` compiles by them. `Regex::new` and
`Regex::new_without_groups` stay, the first two readings. The options
borrow the rows while compiling alone: a compiled pattern keeps nothing
of them, and its calls over strings are those of any pattern. The
documentation of `Regex::with_options` and of `Cases` holds the rules of
the reading, its forms and limits, the refusal of a character whose
cases the rows lack, and the collation under which its answers are
PostgreSQL's; this section gives the idea. The rows of the pattern's
characters and of the 128 ASCII characters hold every character the
forms fold, as the ranges they take are of ASCII.

**The folding.** The parser folds as `allcases` and `range` fold. A
plain character and a single member of a bracket expression become the
class of its lower and upper case, which may leave the character itself
out, as `ǅ` does. A written range keeps itself and gains the cases of
each of its characters. A bracket expression with `^` is complemented
after. A character whose cases are itself alone, as a digit or a sign,
stays a plain character, so the runs of literals keep it. A character
the rows lack refuses the pattern as a form, at its place, at the `\`
of its escape, or where a range that holds it begins, so that the
caller leaves the pattern to PostgreSQL. A bracket expression keeps its
members sorted, those that overlap or touch joined: a folded `[a-z]`
holds two ranges for the pattern's life in place of 53. That holds with
regard to case too, where it changes only the parsed pattern and its
memory, as the automata read a class sorted and joined either way. No
code of the caller runs while the crate compiles.

The folded pattern is an ordinary parsed pattern: the tree, the
literals, the automata, the division and the search take it as they
take any bracket expression, with no change of their code. A class
counts one in the size, as the character did, and a refusal keeps its
place, so the forms and the limits are those of the same way with
regard to case. Only the memory of the automata may differ, as the
folded pattern has other states: `aA` reads as `[aA][aA]`, whose walks
from overlapping starts go on where those of `aA` stop, and a pattern
of `σ` and `ς` may pass the bound of memory only without regard to
case. So may the limit of ranges of a pattern with a class, as a
folded member beside the class adds the cases of its characters.
What the folding changes downstream, with no code of its own:

- **The literals a match begins with.** `regex-syntax` reads them from
  the expression, a class of two characters as two literals, of
  different lengths where the cases differ in bytes, as `ſ` of two
  bytes and `S` of one: `google` has 64, from `google` to `GOOGLE`,
  within the crate's bound of 64 literals of up to 16 bytes, and a
  longer run is cut shorter, as `regex-syntax` cuts any set past it.
  Their search is one of many literals, `Teddy` of `aho-corasick`
  through `regex-automata`, in place of `memchr`'s search of one.
- **A literal every match holds.** A run of characters breaks at a
  class, so only the runs of characters without other cases remain, as
  `/` and `://`. Where no such run is worth a search, the check is not
  made.
- **The common start of the literals**, compared at `^`: only the bytes
  before the first character with other cases, often none, as `http`
  is lost to `^HTTPS?://`.
- **Ranges and bracket expressions**: classes of more ranges, of
  characters of several lengths in bytes, the same automata otherwise.

All of these stay within the bounds of a pattern with regard to case:
the literals within their count and length, the automata within their
memory and building, a call's work within the bound that
`Regex::find_batch` documents. A search of many literals costs more
than `memchr`'s search of one: over URLs, `/(?:PHOTO|VIDEO)/` without
regard to case took 1.57 cycles a byte against 1.02 with it, for the
same steps, and `PHOTO` 1.07 against 0.79.

The model, the reference of the property tests, reads the parsed
pattern as it reads any other, so it checks the tree, the automata and
the division over the folded pattern. The folding itself, in the parser
the model shares, is checked by PostgreSQL's answers under several
collations (see "Tests against PostgreSQL").

**The rule "PostgreSQL's answer or a refusal".** It was: the crate
compiled no pattern without regard to case, its forms used no class
that depends on the locale and no folding of case, so the collation
changed no answer, and the rule promised PostgreSQL's answers under
every deterministic collation. It is: for a pattern without regard to
case, the rule promises PostgreSQL's answers under a deterministic
collation whose lower and upper case of each character the pattern
folds are those the caller gives; for a pattern with regard to case its
words are those of before. Why: no one set of answers of a pattern
without regard to case holds under every deterministic collation, as
the pattern `i` shows. A caller that gives each pattern without regard
to case its collation's cases gives PostgreSQL's answers everywhere, as
it did before for the patterns with regard to case.

What it costs: the answers of such a pattern are as right as the cases
its caller gives. Wrong cases give wrong answers, and no check of the
crate can see them, as the crate never sees the collation; so a caller
checks the cases it builds against PostgreSQL under its collations. The
crate's own tests check its answers under the collations whose cases
they derive from PostgreSQL, not under every collation. And a caller
builds rows for each pattern it compiles, two calls of its mapping for
each character.

What is kept: the rule's purpose, PostgreSQL's answer or a refusal, and
its checks, which gained the test of the worlds of case.

Refused:

- **No way to compile without regard to case.** The rule would keep
  its words, but every pattern without regard to case would stay
  PostgreSQL's, at PostgreSQL's price.
- **The cases of the C character type alone**, which the crate could
  hold itself. The promise would cover only the collations of the C
  character type, which map ASCII and no other character, not
  `pg_c_utf8`, ICU or libc for a language: short of every
  deterministic collation.
- **Patterns of ASCII alone under a collation that maps ASCII as `C`.**
  `a` gives `a` and `A` under `pg_c_utf8` and ICU too, so these would
  serve many collations. But not a pattern with a letter beyond ASCII,
  as `é`, nor a collation that maps ASCII otherwise, as a Turkish one
  maps `i`: short of every deterministic collation.
- **Unicode's simple mappings of `regex-syntax`.** They are not the
  mapping of a locale of libc, a Turkish one among them, nor that of the
  C character type; and the crate builds `regex-syntax` without its
  tables of Unicode.
- **A function of the caller that maps a character, called while the
  crate compiles.** The crate promises that no call panics, whatever
  its input, and the caller's code could panic inside the crate's
  compiling; catching it needs the unwinding of panics, which a caller
  built with `panic = "abort"` does not have, and a caller in C would
  run code that must not raise an error across the frames of Rust. So
  the crate takes rows, checked in order when they are made, and reads
  them only while it compiles.
- **Two more constructors**, a reading without regard to case with its
  groups and without them, or **a flag argument of `Regex::new`**: four
  ways to compile for two readings, which each later reading, as the
  classes of a collation, would double; and a change of every caller of
  today. `Options` grows by a field instead.
- **The folding in the building of the automata**, apart from the
  parser, so that the model would fold by its own comparison: it would
  touch the building of the expressions, the literals and the model,
  where PostgreSQL's answers check the parser.
- **A search of literals without regard to case of its own**, or
  `aho-corasick`'s `ascii_case_insensitive` called by the crate: ASCII
  only, and a direct dependency that the contract's rule "Free of
  Tessera and of PostgreSQL" does not allow.

## A class of the collation: the caller's classes

A **class** of characters is named in a pattern by an escape, `\d`,
`\s` and `\w`, the classes `digit`, `space` and `word`, and `\D`, `\S`
and `\W`, their complements, or inside a bracket expression by
`[:name:]`, for fourteen names (`regc_lex.c`, `regc_locale.c`). Four
classes are fixed whatever the collation: `ascii`, `blank`, `cntrl`
and `xdigit`. The nine others hold the characters for which the
collation's test of one character says yes (`regc_pg_locale.c`):
`alnum`, `alpha`, `digit`, `graph`, `lower`, `print`, `punct`, `space`
and `upper`. Which of them each form reads, `\w` and `word` among them,
[`Regex::with_options`](../../../crates/pg-regex/src/lib.rs) states.
The test differs from one collation to another:

- a collation of the C character type, as `C`, accepts characters of
  ASCII alone;
- the builtin provider tests Unicode's properties, with the digits
  `0-9` alone under `pg_c_utf8` and Unicode's under `pg_unicode_fast`;
- ICU and libc give their library's and their locale's tests.

So one pattern with a class has other answers under other collations:
`\w` matches `é` under `pg_c_utf8` and not under `C`. A class of
letters under such a collation holds hundreds of ranges of Unicode.
PostgreSQL asks the test of every character up to U+07FF once a
collation in a backend, and of a character above it at match time, so a
class holds exactly the characters its test accepts, over all of
Unicode. Read without regard to case, PostgreSQL reads some classes by
others and folds no class's characters, as `Regex::with_options`
states.

The crate cannot know a collation's classes by itself. It depends on no
code of PostgreSQL and on no library of collations, by the contract's
rule "Free of Tessera and of PostgreSQL", and a locale's tests are the
system's. A caller inside a database can ask the collation's own test
for every character, as PostgreSQL itself does. So the crate compiles a
pattern with a class by the characters its caller gives for each of the
nine classes the pattern reads, as ranges, read only while it compiles,
and builds the four fixed classes and `word` itself.

**`Class`, `Classes` and `Options`.** `Class` names the nine classes.
`Classes` is a view of the caller's ranges of each class given, checked
ascending and apart when they are added, so that a class given empty
and a class not given read apart; it owns no memory. `Options::classes`
gives them beside `Cases`. `Regex::new` and `Regex::new_without_groups`
give no class: they take the four fixed classes, which hold the same
characters under every collation, and refuse `\d` and `[[:alpha:]]`.
The documentation of `Regex::with_options`, of `Class` and of `Classes`
holds the rules of the reading, its forms and limits, the refusal of a
class not given, and the collation under which its answers are
PostgreSQL's; this section gives the idea.

**The reading.** The parser reads a class into the ranges it holds, a
bracket expression of the ranges of its members. `\d`, `\s` and `\w`
alone are a bracket expression of their class's ranges, `\w` with `_`,
and `\D`, `\S` and `\W` the same complemented. Inside a bracket
expression a class adds its ranges to the members, a complemented one
the ranges between those of its class, and `^` complements the whole
after, as PostgreSQL does, so `[a\D]` is `a` and every character that
is not a digit. Whether a `]` or a `-` is the first member, and so a
member, is told by its place after `[` or `[^`, not by the ranges read
so far: a class given with no character adds none, and the `]` after
`[[:upper:]` must still close the bracket expression, as the `-` of
`[[:upper:]-a]` must still be refused, PostgreSQL's error of a range. A
class of the nine that its caller does not give refuses the pattern as
a form, at the `\` of its escape or the `[` of its name, so that the
caller leaves the pattern to PostgreSQL. No code of the caller runs
while the crate compiles.

A pattern so read is an ordinary parsed pattern: the tree, the
literals, the automata and the division take it as they take any
bracket expression, with no change of their code, as they take a folded
one. A class counts one in the size, as a bracket expression does. The
model, the reference of the property tests, reads the parsed pattern as
it reads any other, so it checks the tree, the automata and the division
over classes; the reading itself, in the parser the model shares, is
checked by PostgreSQL's answers under several collations (see "Tests
against PostgreSQL"). Only the size of the bracket expressions differs,
hundreds of ranges of Unicode in place of a few, which two limits bound:
one of ranges, below, and one of the automata they make (see "The
automata of a class of Unicode's size").

**A limit of ranges.** A compiled pattern keeps its parsed form, and its
tree copies the plain parts. So a class of some 760 ranges written 333
times, as `(?:\w|\w|...)` in 1 000 characters, whose automaton
`regex-syntax` keeps small by joining the classes, would hold some 4 MB,
past the few hundred kilobytes a parsed pattern takes of the memory
`Regex::memory_usage` documents. So the bracket expressions and classes
of a pattern hold a bounded number of ranges in all, as the parser keeps
them, which `Regex::new` lists with its other limits. A pattern without
a class comes nowhere near it: one of 1 000 characters holds some 2 000
ranges at most, folded.

**The rule "PostgreSQL's answer or a refusal".** It was: the crate
refused every class, so the collation changed no answer of a pattern
read with regard to case, and the rule promised such a pattern
PostgreSQL's answers under every deterministic collation. It is: the
rule names the facts of a collation a caller gives, the cases of the
characters a pattern folds and the characters of each class of the
collation the pattern reads, and promises PostgreSQL's answers under a
deterministic collation whose facts are those the caller gives. A
pattern **reads** a class of the collation where its meaning takes that
class's characters, as `Regex::with_options` states for each form; the
four fixed classes are no fact of a collation, the same under all of
them. For a pattern that reads no class of the collation its words
promise what they did.

Why the words changed: no one set of answers of a pattern with a class
of the nine holds under every deterministic collation, as `\w` shows,
so the words of before could not hold once the crate took such a
pattern; and the crate cannot know a collation's classes, as above. So
the promise names the classes the caller gives, as it names the cases:
a caller that gives each pattern its collation's facts gives
PostgreSQL's answers everywhere.

What it costs: the answers of such a pattern are as right as the
classes its caller gives. Wrong classes give wrong answers, and no
check of the crate can see them, as the crate never sees the
collation; so a caller checks the classes it builds against
PostgreSQL's whole class under its collations. The crate's own tests
check its answers under the collations whose classes they derive from
PostgreSQL, not under every collation. And a caller builds each class
it gives by a test of every character of Unicode.

What is kept: the rule's purpose, PostgreSQL's answer or a refusal, and
its checks, which gained the test of the worlds of classes.

A compiled pattern keeps, in its bracket expressions and its automata,
the ranges of the classes its pattern names, joined with its other
members: the meaning of the pattern under the collation, as a pattern
folded by `Cases` keeps `[aA]` for `a`. It keeps nothing of `Classes`:
not a class the pattern does not name, nor which class a range came
from, so no fact of a collation outlives the compiling.

Refused:

- **The classes of the C character type alone**, which the crate could
  hold itself: the promise would cover only the collations of the C
  character type, not `pg_c_utf8`, ICU or libc for a language, short
  of every deterministic collation.
- **Unicode's tables of `regex-syntax`.** They are not a locale's of
  libc nor ICU's, nor the builtin provider's digits under `pg_c_utf8`,
  and they follow the crate's version of Unicode, not the server's; the
  crate builds `regex-syntax` without them.
- **A function of the caller that tests a character, called while the
  crate compiles**: called a million times a class, its panic would
  break the crate's promise that no call panics, as for the cases. The
  crate takes ranges, checked in order when they are made.
- **The classes of `C` for a class the caller does not give.** They
  would give other answers than PostgreSQL's under every other
  collation, against the rule.
- **One table of rows of a class and a range**, as `Cases` holds rows:
  shorter, but a class given with no character and a class not given
  would read alike without a second argument.
- **Nine slices by position**, a slice for each class in a fixed order:
  a slice put in the wrong place compiles.
- **The four fixed classes given by the caller too**: they are
  PostgreSQL's rules, as the folding by `allcases` is, and every caller
  would write them alike for every collation.
- **The parsed classes shared among their uses** by a count of
  references: less memory for a pattern that repeats a class, more
  code, where the limit of ranges keeps the documented bound.

## The automata of a class of Unicode's size

A class beyond ASCII becomes, in `regex-automata`, an automaton over the
bytes of UTF-8: a range of characters is a few sequences of ranges of
bytes, so a class of hundreds of ranges makes hundreds of states, and
its ranges of bytes split the alphabet into a hundred classes of bytes
and more. Two bounds of "Limits" bite on that size: the memory of all
the automata of a pattern, and the share of building each automaton
gets, which falls as its classes of bytes grow.

A first measure built thirty patterns of classes, with their groups and
as filters, by stand-in classes from Unicode's tables for three
readings of a provider, by four ways. The automata as they were, (a),
take every pattern under `C`, and under Unicode's classes `\s+`, `\d+`,
their complements, `[[:upper:]]+`, `[[:lower:]]+`, `[[:punct:]]+` and
the patterns tied by an anchor that were tried, as `^\W*(\w+)`. They
refuse the everyday `\w+`, `[[:alpha:]]+`, `[\w.-]+@[\w.-]+` and the
e-mail `(\w+)@(\w+)\.(\w+)`, by the share of building of the automaton
that finds the leftmost start, read backward. `regex-automata`'s option
`shrink`, which it documents for a large class of Unicode read
backward, takes most of them: applied to every backward automaton, (b1);
to the one that finds the leftmost start alone, (b2); or as a second
try of a backward automaton its share refused, (b3). (b1) built each of
the thirty it took within 59 ms on a quiet machine. But shrinking a
large backward automaton costs more than the refusal it mostly ends in:
(b1) and (b2) refused `\w{1,20}` in 133 ms and (b3) in 138, past the
tenth of a second "Limits" keeps for a compiling or a refusal.

**Shrunk where small.** So the crate builds the nondeterministic
automaton of each walk backward first as it is, and builds it again
shrunk only where it stays within a bound of 192 KiB; `SHRINK_WITHIN`
in `crates/pg-regex/src/automata.rs` holds the bound and why no other
bound parts the cases better. One class of letters makes 32 to 111 KiB
there, and a bounded repetition of one 134 to 738 KiB, refused by its
share as fast as before. Over the bounded repetitions `{1,n}`, `{n}`
and `{1,n}$` of large classes, for n up to 20, this way, (b4), passed
the tenth 9 times, where (a) passed it 13 times and (b1) 68: each of
the 9 a `\w{1,n}$` of 8 to 12 copies, built or refused unshrunk.

**A measure before any automaton.** What (b4) left past the tenth is
many copies of a large class written out. So the crate measures a
pattern that names a class before it builds any automaton, and refuses
it as past a limit, at place 0, where the measure passes the limit
[`Regex::new`](../../../crates/pg-regex/src/lib.rs) states with the
other limits. The measure is the size, its counts written out, with
each class weighed by what its automaton holds. It counts the copies
wherever they stand, so `\w{1,4}\w{0,4}$`, `\w\w?\w?\w?\w?\w?\w?\w?$`
and `\w\w\w\w\w\w\w\w$` measure eight copies of `\w`, as `\w{1,8}$`
does; and branches of `|` add up, so a large class cut into small
ones joined by `|`, which `regex-syntax` joins back, measures at least
what the class measures. A pattern that names no class keeps the limit
of size alone, so the measure refuses nothing the crate took before
it. The measure is a walk of the parsed pattern, some microseconds.

**The calibration.** The weights and the limit were set on the classes
PostgreSQL gives under `pg_c_utf8`, `pg_unicode_fast` and `und-x-icu`,
by a timed run of the gate (see "Tests against PostgreSQL") over 1 182
cases, a case a pattern under a collation with its groups or as a
filter, each the median of nine on a quiet machine, so that no
compiling and no refusal passes 90 ms, a tenth short of the tenth of a
second. A class weighed by its ranges, the starting setting, left
twelve cases past 90 ms: `[^[:upper:]]{1,7}` and `[^[:lower:]]{1,7}`,
refused by their share in 108 to 118 ms at measures of 4 585 to 4 739,
as a class of letters weighs too little by its ranges beside a negated
class of middle size. Four weights were set each at the highest limit
that leaves no case past 90 ms: a class by its ranges or by the
sequences of UTF-8 bytes it compiles to, and `+`, `*` and `{n,}` as the
size counts them or as the copies their automaton holds. The last of
the four refuses the fewest cases that (b4) builds fast, 89 at a limit
of 5 060 and 91 at 5 000, against 114 by ranges alone; its least
measure of a case past 90 ms is 5 061, `[^[:upper:]]{1,7}` by ICU's
classes. Chosen: that weight, the limit kept at 5 000, below it, and
(b4)'s bound kept at 192 KiB. Against the starting setting it refuses
more, as `\w{1,6}$`, `\W{1,6}$`, `[^[:alpha:]]{1,6}$` and six fields of
`\w*` as filters, and no longer refuses, as filters, four fields of
`\w+`, anchored and not, and five anchored, which the automata then
build or refuse. Under `C` it refuses nothing the forms take:
`\w{1,20}$` measures 80.

The slowest case left is a refusal once shrunk: `[^[:alpha:]]{1,4}`,
`[^[:alnum:]]{1,4}` and `\W{1,4}` take 87 to 89.5 ms under every
setting but a limit near 3 200, which refuses 257 fast cases; a later
run, some 4 per cent slower, took 89.9 to 92.0 ms for them. They are
accepted as a risk: on another run or machine they may pass 90 ms,
though not the tenth of a second. So the crate leaves to PostgreSQL,
under Unicode's classes, the e-mail with its groups, four fields of
`\w+` with their groups, and bounded repetitions of a class of letters
past a few, as `\w{1,5}` and `\w{1,6}$`; it takes `\w+`,
`[\w.-]+@[\w.-]+`, the e-mail as a filter and the three fields of
`^(\w+)\s+(\w+)\s+(\w+)` with their groups. The pins of the gate say
for each pattern what the crate does. The times are of one machine,
Apple's M5 Pro; the target, Linux on x86-64, may build slower.

Refused:

- **(a), the automata as they were**: the everyday `\w+` and `[\w.-]+`
  left to PostgreSQL under every collation but those of the C character
  type, and 13 bounded repetitions past the tenth.
- **(b1), (b2) and (b3)**: (b1) passes the tenth 68 times; (b2) refuses
  `^(\w+)\s+(\w+)\s+(\w+)` with its groups; (b3) keeps (a)'s slow
  builds, as `[[:punct:]]+` in 91 ms, and builds those three fields in
  121.
- **A larger share of building**: every pattern's building would run
  longer, and with no bound the backward automaton of `\w+` alone took
  0.8 to 2.5 s.
- **The classes under the C character type alone**: `\s` and `\d`
  under `pg_c_utf8` and libc would go to PostgreSQL too.
- **No class of more than 128 ranges given**: the classes of letters
  under Unicode's collations, and the patterns of `\w` there, would go
  to PostgreSQL too.
- **A count by class**, the product of the counts over one class of
  more than 128 ranges: it misses the copies written apart and the
  branches joined. **Joining the branches as `regex-syntax` joins them**
  first: an exact count where a bound serves, for patterns no log held.
- **The measure over every pattern**: it would refuse patterns taken
  before, whose size is between 5 000 and 10 000, and some read without
  regard to case, whose letters count two.
- **A bound of the unshrunk nondeterministic automaton alone**, or
  (b4)'s bound moved lower or higher: the first is built in
  milliseconds, not microseconds, and no bound parts the slow refusals
  once shrunk from the cases that must be shrunk.
- **(b1) behind the measure**: its refusals stay within the tenth only
  under a limit of 3 790, which refuses `^(\w+)\s+(\w+)\s+(\w+)`,
  with its groups and as a filter, and the e-mail as a filter.

## The bounds of a word: read on ASCII, the rest given up

PostgreSQL's characters of a word are the class `alnum` of the call's
collation and `_` (`wordchrs` in `regcomp.c`). Under the C character
type `alnum` is the letters and digits of ASCII; under the builtin
provider, ICU and libc for a language it holds letters and digits past
ASCII too. Without regard to case the class does not change. The start
and the end of the string count as no character of a word, so `\y`
never matches the empty string, and `\Y` does.

The automata of `regex-automata` know only bytes of a word, ASCII's
(see "Automata of regex-automata"). A bound read on bytes is therefore
the bound PostgreSQL reads on characters where every character beside
it is of ASCII, and under a collation whose words hold no character
past ASCII: there every byte of a character past ASCII is no byte of a
word, as such a character is no character of a word, so the bytes
agree with the characters, but for `\Y` inside a character (see "The
match"). Under another collation, a bound beside a character past ASCII
could be read wrong. So the crate takes the bounds under every
collation, and gives up the strings it cannot read exactly, which its
caller leaves to PostgreSQL.

```
 a string, under a pattern whose bounds read words past ASCII
   │
   ├─ the steps that read no bound: a count to a start, the
   │  comparison at the start, the held literal, the literals a
   │  match begins with ──────────► no match, PostgreSQL's answer
   │
   ├─ a check of its bytes, up to the first byte past ASCII
   │     a byte past ASCII ──────► given up: CallError::GaveUp,
   │                                and the caller asks PostgreSQL
   │
   └─ ASCII alone: the walks, every bound between characters of
      ASCII, read exactly
```

**The test of `alnum`.** The crate learns `alnum` from the `Classes`
its caller gives: whole, as for `\w`, or over ASCII alone, by
[`Classes::with_ascii`](../../../crates/pg-regex/src/lib.rs). It takes
a bound only where the class agrees on ASCII with PostgreSQL's words,
and refuses it otherwise, so that the caller leaves the pattern to
PostgreSQL; every provider's `alnum` agrees with ASCII's on ASCII, so
the refusal is for a collation no known core has. A class given over
ASCII alone serves the bounds alone, and is never read as a whole
class. [`Regex::with_options`](../../../crates/pg-regex/src/lib.rs)
states the test and the forms it refuses. A caller that knows `alnum`
only over ASCII, as one that spares the test of every character of
Unicode for a bound, gives it so.

**Which strings are given up.** Where `alnum` holds or may hold
characters past ASCII, one rule decides: a string that holds a byte
past ASCII is given up where its search would walk it. The check of its
bytes stands just before the first walk of an automaton over the
string, the first step that can read a bound. It stands there, not
before every step, because the steps before it read no bound: the
count of the characters to a start, and the searches of the literals
every match needs (see "Literals before the automata"). Each answers
"no match" exactly under any class of words, as a constraint is the
empty literal to `regex-syntax`, so each literal they search is held by
every match whatever the characters of a word. So a filter by
`\yphoto\y` over a column in another script gives up only the strings
that hold `photo`, and the walks need no change of their own: every
bound they read has neighbours of ASCII, and the automata of a bound
are the same under every collation. Not every step is made for every
string, as a batch drops the check of the held literal and a pattern
tied to the end alone searches no literal, so which strings with such a
byte are answered before a walk is not fixed by the string alone, and
the crate does not promise it.
[`Regex::find_batch`](../../../crates/pg-regex/src/lib.rs) states the
steps and what is promised, under "The strings given up".

The cost: a string with a character past ASCII far from any bound that
holds the literals is given up too, as `фото photo` is for
`\yphoto\y`, and so is every such string of a pattern with no literal
the crate searches, as `\y[0-9]+\y`; and the check of each string's
bytes, a unit of the budget of a call (see "The budget of a call").

**An answer given up.** A string given up is a state of its answer,
not a mask of the call: its slot holds an answer given up, which
[`Captures::matched`](../../../crates/pg-regex/src/search.rs) gives as
the error `CallError::GaveUp`, not as a `bool`, so that no caller can
read it as no match. The calls of every match give the same error, as
for a string past its own budget: a caller does the same for both
reasons and leaves the string to PostgreSQL, so one error serves both.
An answer given up is told by its first span, so `Captures` keeps its
size. `matched`,
[`Captures::get`](../../../crates/pg-regex/src/search.rs),
[`Replacement::length`](../../../crates/pg-regex/src/replace.rs) and
[`Replacement::write`](../../../crates/pg-regex/src/replace.rs) state
what each does with such an answer.

**The rule "PostgreSQL's answer or a refusal"** keeps its words: no
pattern the crate takes has a match or a group other than PostgreSQL's,
as an answer given up is an error to every caller of `matched`, which
must handle it as it handles a string past its own budget. A caller
that reads `Captures::get` alone, against its documentation, meets the
debug assertion in its tests.

**What a compiled pattern keeps.** The automata of a bound read
ASCII's bytes of a word. Of `alnum`, a compiled pattern keeps one bit,
whether its bounds read words it cannot see past ASCII, which is its
rule of strings given up; not the ranges, their class or the collation.

Refused:

- **The bounds under the C character type alone.** Every row of a
  pattern with a bound under `pg_c_utf8`, ICU and libc for a language
  would stay PostgreSQL's, also the strings of ASCII alone.
- **Every collation read exactly**, by an automaton of the crate's own
  that removes each bound into the classes beside it, as PostgreSQL's
  compiler does (`pullback` and `pushfwd` of `regc_nfa.c`): automata of
  the crate's own in place of `regex-automata`'s for every pattern with
  a bound, far more work than the strings it would keep.
- **The same check before any step**, a simpler rule: it gives up the
  strings a literal would answer, so a selective filter over a column
  in another script would give every string up, most of them strings
  without the word.
- **The walkers quit on a byte past ASCII**, as `regex-automata`'s quit
  bytes do for its bound of Unicode. A string would be given up only
  where a walk reads such a byte, but the walk back for the leftmost
  start reads the whole string, so a pattern with no literal would give
  up the same strings; and every walk would take a quit state as a
  string given up, the settled states would meet moves that quit, a
  start state could not be had for a byte past ASCII before a piece,
  and a pattern with a character past ASCII beside a bound, as `é\y`,
  would quit on its own match.
- **The check of the held literal made again before a string is given
  up**, which would fix which strings are given up: a scan of each
  string bound for PostgreSQL and a branch in the search's path, for
  strings PostgreSQL answers right anyway.
- **A state of the answer**, `matched` a `bool` false for an answer
  given up: a caller that reads `matched` alone would take a string
  PostgreSQL matches for one without a match. **The batch stopped at a
  string given up**, as at a budget spent: an error that carries a
  place, the batch's work before the first walk done again in each
  call, and a loop in each caller where a column in another script
  gives most strings up. **A mask of the strings given up, an argument
  of `find_batch`**: a mask is a caller's shape, not the crate's. **A
  call of its own** for the patterns that give strings up, which every
  caller would have to choose; and **a kind of `CallError` apart from
  `GaveUp`**, for a difference no caller acts on.
- **A class of every character past ASCII added to ASCII's `alnum`**,
  given whole, in place of a class over ASCII alone: the crate would
  give up the same strings, but read a class that is not the
  collation's as one, so a caller's fault, a `\w` it did not see, would
  read the class wrong with no check to see it. **A flag of `Options`,
  "words past ASCII"**, beside a class over ASCII given whole: the same
  unseen fault.

## The replacement

A replacement is parsed once, beside its pattern, into runs of
characters and references to groups. It follows the rules of
`appendStringInfoRegexpSubstr` in `varlena.c`, which
[`Replacement`](../../../crates/pg-regex/src/replace.rs) states. Over a
batch whose matches are found, it takes two calls.
[`Replacement::length`](../../../crates/pg-regex/src/replace.rs) gives
the bytes of all the replaced strings, and
[`Replacement::write`](../../../crates/pg-regex/src/replace.rs) writes
them into the caller's buffer. They are two so that the caller owns
the buffer and sizes it between them, and the crate allocates nothing.
The write takes the length its sizing found and checks the buffer
against it before a byte, so it does not size the strings again; it
checks each piece against the buffer as it copies it, so a length other
than the sizing's ends it with an error, a part perhaps written, never
past the buffer. The sizing charges a step a byte it counts, as the
write charges a byte it copies, so a write given what its sizing found
needs no more budget than its sizing took.

## Calls over a batch, without memory

A compiled pattern matches many strings in one call,
[`Regex::find_batch`](../../../crates/pg-regex/src/lib.rs). Its
answers go to slots the caller gives, which the replacement then reads.
A call per string would cost little more, as a walk needs no setup but
its start state. The batch is the shape of the caller, Tessera's
batches of rows, and lets one scratch area serve a whole batch.

The scratch area, which
[`Regex::scratch_words`](../../../crates/pg-regex/src/lib.rs) sizes for
the longest string of the batch, holds the bits of the divisions. The
divisions use it one after another. A division clears only the words
of its piece, never the whole area, so a long string followed by short
ones costs no more than their bytes. It looks down those words once at
most for the candidates, from the last.

A call's work is counted in steps and in words of the bits cleared or
passed:

- each walk over a piece takes a step a byte and one at its end;
- a scan of the literals counts as a walk, and the walks from the
  possible starts share the budget of the search that finds them;
- each concatenation walks its piece three times at most: the left
  part once, the right part forward within the budget, and the right
  part back once. It passes twice over its words, to clear them and to
  look down them.

So a call's work stays within the bytes and the strings of the batch,
times a constant of the pattern: the automata built and the scans, and
two passes over the words a concatenation. The crate counts that work
in every build, as the budget of a call charges it (see "The budget of
a call"), and its tests hold calls to the bound exactly in small cases,
and over drawn patterns and batches in a property test.

## The matches of a string one after another

`regexp_replace` with the flag `g` replaces every match of a string,
and with a start it searches from a character inside it; `regexp_count`,
`regexp_instr`, `regexp_substr`, `regexp_matches` and the splits read
the matches after the first the same way. PostgreSQL's loop
(`replace_text_regexp` in `varlena.c`) searches from a place, takes the
leftmost match at or after it and the longest there, and searches again
from the match's end, one character further after an empty match. A
search from a place still ties `^` to the string's start, and a bound
reads the character before the place: every match of `\yab` replaced in
`abab` is the first alone, `Xab`, as the second search reads the `b`
before its place. And an empty match right after a match that is not
empty is a match, as `$` after the last `,` of `a,b,`:
`regexp_replace('a,b,', '(,|$)', ';', 'g')` is `a;b;;`.

[`Regex::matches`](../../../crates/pg-regex/src/lib.rs) sets a string's
search up, and `Matches::next_match` gives its next match with its
groups; the documentation holds the rules. The start counts characters,
as PostgreSQL counts every start: a start in bytes could fall inside a
character. A search from a place is the search of the first match from
that place, with what it can share among the searches of the string:

- The literals a match begins with are searched from the place, and the
  walks from their possible starts share, over all the searches of the
  string, the budget one search has, one walk of the string. A literal
  every match holds is checked once, from the start's byte.
- Where the walk back from the string's end would give the start, or
  that budget is spent, the walk back is made once for the string, down
  to the place of the search that needs it, and marks every position
  where a match starts in the scratch area; that search and every later
  one take the first mark at or after their place. A division clears
  and marks the bits of its own piece, its end among them, so the
  search saves the word of that end before the division and puts it
  back after: the marks at and past the end lie in it, and no search
  reads its bits below the end. An empty match may be marked inside a
  character, but an empty match then starts at the place too, which
  comes first.
- The end comes from the candidate's own walk where that walk reached
  it, or from a walk forward from the start the marks gave, charged to
  the string's budget of walks (see "The budgets of a string").

The call gives `Result<Option<Captures>, CallError>`, not an `Iterator`
of results. An iterator that repeats its error after a string is given
up makes `flatten`, `filter_map(Result::ok)` and `count` never end, and
`map_while(Result::ok)` or `take_while` end silently, as if the string
had no more matches; one that gives its error once and ends lets `nth`
or `skip` pass over it. A hang or a wrong answer that no type shows;
here the caller meets the error at each step. And it is one string at a
time, not a batch: a string of `n` bytes has up to `n + 1` matches, so a
call over a batch would need room for a number of answers that grows
with the bytes. The state of one string's search lies on the caller's
stack, and a call a match needs no setup but the walk's start state.

Refused:

- **`find_batch` widened with a start and `N`.** It gives the `N`th
  match, not every match, and each later function would need a call of
  its own.
- **A search from a byte place, the loop left to the caller.** The
  bound over every match needs the steps of the walks counted across
  the searches, which only the crate sees, and the marks of the starts
  kept between them.

## The first match of a batch from a start

`regexp_replace` with a start and without `g` asks the first match
from the start alone.
[`Regex::find_batch_from`](../../../crates/pg-regex/src/lib.rs) gives
it for each string of a batch: the search of `find_batch` from the
byte where the start's character begins. For each string it counts the
characters before the start, a step a byte it passes, then does the
same units from that byte, the leftmost start found by the walk back
down to it, with no mark kept for a next search. Its first match is the
first `next_match` gives, as the property tests and the corpus check.
`^` has no match from a start past 0, and from 0 the call is
`find_batch` itself.

Through `matches` each string paid the setup of a search of every
match: the walk back that marks every start, the clearing of the words
of the marks and the look up them, a check of the budget before each
unit, and a call a string. Over a caller's URLs that was some 1 250
instructions a row more than the first match of `find_batch` over the
same strings, which brought a start of 9 to PostgreSQL's cycles. Through
`find_batch_from` a start of 9 takes the instructions of no start.

The place of a search is a type of its own, the first byte or a
character, so that `find_batch` keeps its code: there the place is a
constant, and its walks are those it had, instruction for instruction.
The search from a character is a call a string, also where the budget
covers the batch: inlined into the loop over the strings, which then
holds the character, its walks kept four of their values on the stack,
a load each a byte; out of line, they are as short as `find_batch`'s.

Refused:

- **`find_batch` given a start.** Each caller of the first match from
  the first character would pass a start of 0 and pay its branch.
- **The first match from a start by `matches`, a string at a time**:
  the marks and a check before each unit, for an answer that needs
  neither.

## The budgets of a string

Every match of a string of `n` bytes is a sequence of up to `n + 1`
searches. Its work has four parts:

- **The starts**: the literals' scans over parts of the string that do
  not overlap, the walks from their possible starts within one walk of
  the string over all the searches, and the marks made once: a few
  walks of the string.
- **The divisions**: each match pays a whole division. A concatenation
  of the pattern costs a constant times the bytes the matches take and
  a constant times the matches, as "The bound" of `Regex::matches`
  states. The second is the larger where the matches are short, as for
  32 groups `y?(y?)` before an `x`, some 64 concatenations, over
  matches of one byte.
- **The walks to the ends**, which can overlap: a walk forward from a
  match's start goes on past the match's end while a longer match may
  still follow, and can pass the starts of the next matches.
  `x[^y]*z|x` over `n` letters `x` has `n` matches of one `x`, and each
  walk reads to the string's end: `n * n / 2` steps. We know of no way
  that gives the longest end of every start in linear work with walks
  of a fixed number of automata. PostgreSQL's engine does the same work
  there, and checks for interrupts once a match.
- **The replacement**, for `replace_every`: a step a match and one for
  each part of the replacement, whatever the parts give. A replacement
  of 4 000 bytes holds up to 2 000 references: `(x)(y*)` over a string
  of `x` with 2 000 `\2` visits 2 001 parts a match and writes nothing.

The first two are bounded by `n + 1` times a constant of the pattern,
and the budget of a call bounds them with the rest. The last two get a
budget each, whose rules the documentation of `Regex::matches` and of
`Replacement::replace_every` holds; past either the call gives the
string up with `CallError::GaveUp`, and the caller leaves it to
PostgreSQL, where the same work can be cancelled.

- **The walks**: the walks forward from a start to its match's end,
  where the marks gave the start or a candidate's walk ran out before
  the end, share `(n + 1) * (4 * min(s, 16) + 4)` steps, `s` the
  pattern's size as the limits of `Regex::new` measure it. A pattern
  without `*`, `+` or `{m,}` has matches of at most `s` characters, at
  most `4 * s` bytes, and a walk reads them, a byte more where the
  automaton shows the match a byte late, and a last one: `4 * s + 2`
  steps at most, which the allowance of a match covers for `s` up to
  16. So any such pattern up to a size of 16 stays within the budget
  whatever its overlaps, and over ASCII up to 66. A pattern is given up
  only where a long branch keeps a walk alive past a short match and
  fails late: `x[^y]*z|x` over some 40 `x` and more, or `x{100}z|x` over
  a long string of `x`, whose walks read 101 bytes for a match of one.
  `x{67}z|x` is the costliest walk kept, 68 steps a match of one byte.
  The cap of 16 keeps the budget within 68 steps a byte; without it, a
  size of 10 000 would allow 40 004. The walks of the candidates are
  not charged, also where one reaches its match's end: they share one
  walk of the string over all its searches, so they add at most
  `n + 1` steps, which the bound counts among the starts, and cannot
  overlap past that; nor is the one match of a pattern tied by `^`. So
  a pattern a step past its allowance is given up a little later than
  its walks alone would say: `x{68}z|x`, 69 steps a match of one byte,
  is kept over 1 000 `x` and given up over 10 000.
- **The replacement**: each match costs a step and a step a part, and
  a string's matches share `64 * (n + 1) + p` of them, `p` the
  replacement's parts, so that the replacement of one match always
  fits. A replacement of up to 63 parts never passes it, and one of
  more gives a string up only where its matches are many: 2 000 `\2`
  replace the one match of any string, and give up `(x)(y*)` over
  1 000 `x` after 33 matches.

The count tests hold the patterns above to these budgets, the strings
kept and those given up.

Refused:

- **A bound that grows with the matches, documented as such.** Work
  that grows as the square of a string: a value of 256 MB would hold a
  call for days.
- **A budget of the walks that does not depend on the pattern**, as
  four times the string's length and one: `.{10}|.` over `abcdefghi`
  needs 54 steps where it would allow 40, so ordinary bounded
  repetitions beside a shorter branch would be given up.
- **The pattern's size without a cap.** It would keep every bounded
  pattern within the budget, but let a call walk up to 40 004 steps a
  byte.
- **The divisions in a budget of a string too.** It would give up
  strings of many short matches of a pattern of many groups, whose work
  is linear.
- **The states of the walks kept at each position**, so that the
  searches share them: memory a byte times the automaton's states.

## The replacement of every match

[`Replacement::replace_every`](../../../crates/pg-regex/src/replace.rs)
gives the string `regexp_replace` returns with every match from a start
replaced, to a closure of the caller, a piece at a time: the bytes
before the first match, those before the start among them, the
replacement of each match as `Replacement` reads it for one match, the
bytes between the matches, and those after the last. A caller that
writes the string into memory of its own does it in two calls, one
that counts the bytes and one that copies them; the two give the same
pieces and take the same steps, so the copy fits the budget the count
took. The crate writes no buffer of its own here, so its rule that a
call without room for its answer writes nothing holds unchanged. The
loop over the parts is written again in it, not shared with the one of
`length` and `write`, whose machine code a shared function changed.

The `N`th match is one answer: the caller takes it by `next_match`, `N`
times, and replaces it by `length` and `write`, as the first match.

Refused:

- **`length_every` and `write_every` over the caller's buffer.** A
  write that finds too little room only once it has written part breaks
  the rule that it writes nothing, or searches three times.

## The budget of a call

A call has no place to stop and resume, and a caller inside a database
must be able to stop a query within seconds. So every call over
strings, `find`, `find_batch`, `find_batch_from`, the matches,
`replace_every`, `length` and `write`, takes a budget of **steps**,
`&mut u64`, which it lessens; the documentation of `Regex::find_batch`
holds the rules, and of each call its units. A step is a byte an
automaton reads or the end it reaches, a byte a search of literals
passes, a word of the scratch area a division clears or passes, a part
of a replacement, and a byte of a replaced string the sizing counts or
the write copies; the crate counts them in every build, as its tests
counted them. A call's work is a sequence of **units**: a count of the
characters before a start; a scan of the literals, or a check of a held
literal or of the common start; a walk; the clearing of a division's
words or of the marks, and a look down or up them; the step of a string
or of a match a replacement replaces, and of each part; and the sizing,
the copy or the giving of one piece of a replaced string. A walk with a
constraint is a walk: a step a byte, and one at its end, whether that
end reads the byte after its piece or the end of the input; the choice
of a start state is no step, and the test of a byte at a mark of a
start, for a pattern with `\Y`, is part of its walk. For a pattern that
gives strings up past ASCII, the check of a string's bytes is a unit
too, a step a byte up to the first byte past ASCII, made once a string
before its first walk: at most one more step than the string has
bytes, as for any unit.

The call checks the budget before each unit and charges the unit's
steps after it, what the unit did, not what it might have done: `^ab`
over `axxx` costs the two steps of its walk. So a call does at most its
budget and one unit, a unit at most the larger of one more step than
its string has bytes and the replacement's longest literal piece. No
check comes after a call's last step: a unit that may end a string's
work without a step is not checked, so a budget of exactly a call's
work answers all its strings. Where it runs out, `find_batch`,
`find_batch_from` and `length` give the count of the strings they
answered, from the first; `find`, `write`, the matches and
`replace_every` give `CallError::BudgetSpent`; and the work on the
string not finished is lost: a new budget takes it again from its
start. `BudgetSpent` is apart from `GaveUp`, as a new budget may finish
a string, and no budget finishes one past its own.

A check before each unit is a load and a branch, and a way out of each
walk and division; over short strings of many units it cost some 50
instructions a row of a match with two groups. Where what is left
covers the most steps the units can take, known before they start, no
unit could find the budget spent, so the call checks once before them
and charges each unit as before: `find_batch` before a batch of strings
of at most 4 KiB whose bound of work, which their lengths give, grown
by a step a byte for a pattern that gives strings up past ASCII, the
budget covers, and `find_batch_from` before one whose bound, grown by a
step a byte for the count of the characters too, the budget covers;
`length` before a string, whose most steps it knows before it visits a
part, so that a string not covered is sized once, its units checked;
and `write` before the call, its most steps a step a string and a part
of each and a step a byte of its buffer. A piece past the buffer, which
only a length other than the sizing's brings, ends a covered write as
it ends a checked one, its steps before that piece charged. The bounds
are counted past `usize`, a string's in `u128` and a batch's in `u64`,
one past it covering nothing, so that a target of 32 bits gets no false
cover. The answers, the steps and the strings finished are those of a
check before each unit. The 4 KiB keep the bound's own error small: a
search left unchecked over a string longer than its bound says, were
the bound ever wrong, would pass the budget by some milliseconds at
most.

The search of a covered batch is a copy of its own with no check, out
of line, and the checked search of a string is out of line too, a call
a string only where the budget does not cover the batch: inlined
together, or the checked one in the loop over the strings, the copies
kept a walk's values on the stack, a load a byte more. The walk back
that finds the leftmost start is a function of its own for the same
reason. A walk returns the place where it stopped, and its steps are
that place less its start, which the walks forward and back take
through `black_box`: from a plain start the compiler keeps a second
index in the loop, an instruction more a byte. The walk to the end and
the walk within a count keep their loops without it.

Refused:

- **No budget, and a call that holds its caller.** A pattern of 32
  groups over a value of 256 MB walks it some 190 times for its first
  match, some 50 s at a nanosecond a step, and every match costs more.
- **A check at each byte of a walk.** The walks are the hot loops.
- **A unit admitted only where its upper cost fits the budget left.**
  Every string longer than the budget would be left even for `^x`, and
  a budget above the work done would not answer all its strings.
- **Walks resumable in chunks**: the state of a walk kept between
  calls.
- **A limit of time**: a clock read in the calls, and answers that
  depend on the load of the machine, which no test could hold.
- **A caller's flag of a pending interrupt read by the crate**: the
  crate is free of its callers, and a budget of steps serves any.
- **Coarser units, the work of a string charged as one unit**: a unit
  could pass a caller's bound over a long string with a long
  replacement; one check where the budget covers the work keeps the
  units and their bound.
- **The check made once a string of the search**: the bound of each
  string and the call of a copy out of line cost short strings more
  than their checks.

## Errors

Compiling takes memory, for the parser's tree, the expressions and the
automata, within the limits. A compiled pattern and a replacement say
how many bytes they keep,
[`Regex::memory_usage`](../../../crates/pg-regex/src/lib.rs) and
[`Replacement::memory_usage`](../../../crates/pg-regex/src/replace.rs),
so that a caller that keeps them, as in a cache of compiled patterns,
can bound the memory they hold together. Compiling allocates through
Rust's allocator, which aborts the process when memory runs out,
rather than return an error. A refusal is a small value, a
[`Refusal`](../../../crates/pg-regex/src/error.rs), whose kind and
place [`Regex::new`](../../../crates/pg-regex/src/lib.rs) describes. A
call takes no memory: its walks read the automata and write only what
the caller gave, and a search of every match keeps its state on the
caller's stack and its marks in the scratch area. `Regex::find_batch`
checks the room of the scratch area and of the slots before its first
walk, and `Replacement::write` checks the buffer against the length it
is given before it copies a byte. So a call without room for its answer
stops before it writes anything, and a caller never reads half an
answer; the [`CallError`](../../../crates/pg-regex/src/search.rs) it
returns says which room was short. A write given a length other than
its sizing's may write a part of its answer before its error, never
past the buffer. The error says too that the call's budget ran out,
`BudgetSpent`, or that a string was given up, `GaveUp`: past its own
budget, or, for a pattern whose bounds of a word read words past ASCII,
for a byte past ASCII its search would walk (see "The bounds of a word:
read on ASCII, the rest given up"). The enumeration is not exhaustive,
so a later error is no break of the API.

## Tests against PostgreSQL

The answers are checked against PostgreSQL in five ways. The first two
take PostgreSQL itself as the **oracle**, the side whose answers are
right by definition.

1. **The corpus.** The tool `tools/pg-regex-check` starts a cluster in
   UTF-8 with the C locale, whose order is that of the bytes, and asks
   it about small worlds. They are searched whole rather than sampled,
   since differences in the tree's shape or the division show on short
   strings:
   - two worlds of refusals: every pattern of up to four of 22
     characters, and every pattern of up to five of 14 tokens, such as
     `(?:`, `{1,}` and `[b-a]`. For each, PostgreSQL says whether it
     compiles it, and a recognizer of the forms, written apart from the
     crate's parser, says whether it is of the forms, read with its
     groups and read with every group not capturing. PostgreSQL drops
     the groups after it parses, so its verdict holds for both readings.
     Each way to compile must refuse each one rejected, take each one
     of the forms by its reading, and take no other. The tokens hold
     the class escape `\d`, the class name `[[:alpha:]]` and the bound
     `\y` too, and each pattern of both worlds is compiled twice, with
     no class given and with the classes of `C`, the recognizer told
     which reading it judges;
   - the world of answers. A generator of the tool makes it, written
     beside the recognizer and apart from the crate's parser. Its base
     is every pattern of one to three parts with every shape of up to
     two groups that capture, with both anchors and without. A part is
     one of the atoms `a`, `b`, `.`, `[^a]`, `(?:ab)` and `(?:a|b)`,
     with a quantifier or none. The longer patterns take fewer of both.
     Families beside the base add groups that capture inside groups that
     do not, a `|` outside every group, one anchor alone, and plain
     parts before, between and after two groups. Each pattern is matched
     against every string of up to three characters of `a`, `b`, `é` and
     a newline, for the bounds of the match and of each group. Each
     pattern `Regex::new` takes is compiled without its groups too, and
     its match compared with the same answers;
   - the world of tests, made by the same generator with its groups
     that capture quantified or under `|`, which only the second way to
     compile takes, over the same strings, for whether each matches and
     the bounds of the match. The tool asks them of `regexp_instr` with
     the subexpression 0, so that PostgreSQL compiles the pattern
     without its groups, as for `~`;
   - the world of replacements, made by the same generator: one or two
     parts of `a` and `b`, with a group that captures, with both anchors
     and without. Each goes with a dozen replacement texts that cover
     every escape, as `\1`, `\&`, `\\` and a `\` at the end, over
     every string of up to two characters of `a`, `b` and `é`, for the
     strings `regexp_replace` returns;
   - the world of every match: the patterns of the world of
     replacements over every string of up to three characters of `a`,
     `b` and `é`, each searched from every start from 1 to two past its
     characters. The bounds of match `N` and of its groups are asked of
     `regexp_instr` with the start, `N` and the subexpression, for each
     `N` to one past the count `regexp_count` gives, whose loop finds
     the same matches; asking up to two past the string's characters
     made the live comparison twelve times slower. It also holds the
     strings `regexp_replace(s, p, r, start, 0)` returns for `[\&]` and
     `<\1>` from the starts 1 and 2. The crate's matches, the first
     match of a batch from each start, and the strings of
     `replace_every` are compared with it;
   - the **world of constraints**, under `C`: patterns of one or two
     parts among `a`, a space, `.`, `a*`, the four anchors and the six
     bounds, the bounds read with the classes of `C`, with a group that
     captures around a part or none; of three parts of `a`, a space,
     `a*` and `^` and `$`, or `\y` and `\Y`; a constraint beside a `|`
     outside every group and inside one; and quantified groups that hold
     a constraint and capture nothing. Over every string of up to three
     characters of `a`, a space and `é`, a character of a word, one of
     none and one past ASCII, it holds the match and its groups, every
     match from the first and the second character, and every match
     replaced by `[\&]`;
   - a list written by hand. It holds patterns that must be refused,
     such as `^*`, and patterns that must be taken, with strings
     chosen for each. Among them are query 29's pattern over addresses,
     three groups and more side by side and nested, counts near the
     limit, the edges of brackets, divisions past their budget, and
     settled states after characters of two to four bytes, and
     patterns taken for a test alone, as `^https?://(www\.)?([^/]+)/`.
     Its lines of every match hold starts on characters of two to four
     bytes, at the end and past it, empty matches between characters of
     several bytes and at the end, patterns tied by `^` or `$`, query
     29's pattern over two addresses, and digits among letters, each
     replaced with `[\&]` and `<\1>` too.
     Its patterns are compiled both ways where taken. As its patterns
     must be taken, a crate that refuses everything cannot pass. Under
     each collation of the worlds of case it also holds lines without
     regard to case: query 29's pattern in capitals over addresses of
     both cases, `google` over words of mixed case, `[a-f]`, `[A-F]`
     and `[^a]` against both cases, `k` and the Kelvin sign, `s` and
     `ſ`, `i`, `I`, `ı` and `İ`, `é` and `É`, `ǅ` and `[ǅ]` against
     `ǅ`, `σ`, `ς` and `Σ`, and `wikipedia`, whose literals of every
     case pass the crate's 64; and `[ǅ-ǅ]`, a written range beyond the
     crate's ranges, which it refuses, with PostgreSQL's answer kept for
     the day such ranges are taken. Under each collation of the worlds
     of classes it holds lines with classes, as `\s+` replaced at every
     match, `\d+` over digits of several scripts, `[\w.-]+@[\w.-]+`,
     `[[:upper:]]` and `[[:lower:]]` without regard to case, and the
     edges of a bracket expression with a class, as `[^\d]`, `[]\d]`,
     `[-\w]`, `[\s-]` and `[^[:alpha:]-]`; and patterns with classes it
     refuses, as `[[:foo:]]`, `[[:<:]a]`, `[[.a.]]`, `[[=a=]]`, `[\w-z]`
     and `[a-\d]`. With constraints it holds the trim `^\s+|\s+$` over
     padded strings, `(^|/)x`, `x(,|$)`, `^$`, `^` and `$` alone with
     every match replaced, `^^a`, `a$$`, `\A` and `\Z` beside `^` and
     `$`, `^a|b` from a start past the first character, `\yword\y` over
     a word alone, at the start and the end of a sentence, inside a
     longer word and beside `_`, a digit and `é`, `\m\w+\M`, `[[:<:]]a`,
     `\Y` beside `é`, every match of `\yab` from the first and the
     second character, constraints that a part which may be empty
     precedes or follows, as `x*\y\w+` from the third character and
     `(ab\yc?|a)(b*)` over `abx`, and the refusals of a constraint, as
     `^*`, `[\A]`, `[\y]` and `(^)+` with its groups; and under
     `pg_c_utf8`, `pg_unicode_fast` and `und-x-icu`, `\y\w+\y`,
     `[[:<:]]` and `[[:>:]]` over strings of ASCII and with characters
     past ASCII, with the literal and without it, where an answer given
     up is taken for a string with a byte past ASCII;
   - three **worlds of case**, under three collations whose cases do
     not depend on the machine: `C`, `pg_c_utf8` and ICU's `und-x-icu`,
     a file each. Each world's patterns are of the atoms `a`, `A`, `é`,
     `ſ`, the Kelvin sign, `ǅ`, `σ`, `ς`, `.`, `[a-c]`, `[ǅ]` and
     `[^A]`: every atom alone, with `?`, `*` or none, inside a group
     that captures or not, with both anchors and without, 144 patterns;
     and two atoms of `a`, `ſ` and `ǅ`, each with `*` or none, a group
     that captures around one or none, with both anchors and without,
     216 patterns; each compiled without regard to case, with its
     groups and without them. The strings are the empty one, each of
     the fifteen characters `a`, `A`, `é`, `É`, `s`, `S`, `ſ`, `k`, the
     Kelvin sign, `ǅ`, `ǆ`, `Ǆ`, `σ`, `ς` and `Σ`, and every pair of
     `a`, `A`, `ſ`, `S`, `ǅ` and `ǆ`: 52. For each pattern and string
     the file holds the bounds of the match and of its groups, asked of
     `regexp_instr(s COLLATE x, p, 1, 1, end, 'i', group)`, the match
     alone with the group 0, which the core compiles without its
     groups, and the string `regexp_replace` returns with `gi` and
     `[\&]`. It begins with the rows of the cases the crate's tests
     give the crate, derived from the core (see below): 861 lines and
     about 170 KB a file;
   - four **worlds of classes**, under four collations whose classes do
     not depend on the machine: `C`, `pg_c_utf8`, `pg_unicode_fast` and
     ICU's `und-x-icu`, a file each. The atoms are `\d`, `\D`, `\s`,
     `\S`, `\w`, `\W`, `[[:alpha:]]`, `[[:upper:]]`, `[[:lower:]]`,
     `[[:punct:]]`, `[[:print:]]`, `[^[:alnum:]]`, `[\w.-]`,
     `[[:space:][:digit:]]`, `[^\D]` and `[[:xdigit:]]`: each alone,
     with `+`, `*` or none, inside a group that captures or not, with
     both anchors and without; and two atoms of `\d`, `\w` and
     `[[:upper:]]`, each with `+` or none. Each pattern is compiled with
     its groups and without them, with regard to case and without it.
     The strings are the empty one; each of twenty characters that the
     classes and the providers tell apart, as `ǅ`, a letter of title
     case, neither upper nor lower, `ª`, lower by the builtin
     provider's property and not by ICU's category, `٣`, a digit but
     not among `pg_c_utf8`'s POSIX digits, `Ⅷ`, alpha and upper by the
     builtin provider's properties and not by ICU's categories,
     `U+00A0`, a space under the builtin provider and ICU, and `中`,
     `U+3000` and `𝟘`, of three and four bytes, past U+07FF, where the
     core tests a character at match time; and every pair of `a`, `5`,
     a space, `é`, `٣` and `中`. For each pattern and string the file
     holds the bounds of the match and of its groups, asked of
     `regexp_instr`, and the strings `regexp_replace` returns with `g`
     and `[\&]`, with `i` too for the reading without regard to case:
     about 400 KB a file. ICU's classes follow its version of Unicode,
     so every character of the worlds is an old one, which every ICU of
     Unicode 10 or later classes alike.

   The tool has no function of PostgreSQL's mapping of one character to
   call, so it derives a character's cases from the core by a **probe**:
   does the character `d` match the pattern of the one character `c`
   without regard to case, `regexp_like(d COLLATE x, c, 'iq')`, where
   `q` reads the pattern as a quoted literal, so that a sign of ASCII,
   as `.`, is the character itself. `d` is one character, so a match is
   `d` in the core's `allcases(c)`. It asks among the characters it
   compares and those of ASCII but U+0000, which no `text` holds. Two
   found are the lower and the upper case; one, that one twice; none,
   as for `ǅ` when neither `ǆ` nor `Ǆ` is among them, a character of
   the Private Use Area that no string holds, twice, so that its class
   matches no character of the strings, as the core's does not; more
   than two fail the run. A case outside the characters asked about
   changes no answer, as no string holds it.

   It derives the classes of a world of classes by a probe too: does
   the one character `d` match `[[:name:]]` under the collation,
   `regexp_like(d COLLATE x, '[[:name:]]')`, so that a match is `d` in
   the core's class. It asks among the characters of the strings it
   compares and those of ASCII but U+0000, and writes each class as
   ranges at the head of the file, which the crate's tests give the
   crate as `Classes`. A character outside them changes no answer, as
   no string holds it.

   The bounds come from `regexp_instr`, converted from characters to
   bytes. The answers are written into files of the crate's tests,
   some eleven megabytes, the world of every match one and a half of
   them, the worlds of case half a megabyte and the worlds of classes
   one and a half, which Rust tests read with no server. So they
   also judge the crate's **mutants**, copies of the code with one
   change each, which the tests must catch. A job of CI makes the files
   again on PostgreSQL 18, 19 and master and fails when they differ
   from the files kept.
2. **The live comparison.** The same tool compares the crate with a
   running server over larger bounds, without a file. It draws patterns
   of up to three groups nested three deep and strings with characters
   of one to four bytes, and adds patterns at the limits of the counts,
   of the size and of the building, and the patterns of the list written
   by hand that must be taken. It searches each drawn string, and the
   list's strings, for every match from a drawn start, and replaces
   every match from it. Where the crate gives a string up, the matches
   it gave before are compared with PostgreSQL's first ones, and the
   string is counted. It compiles half its drawn patterns without
   regard to case, both ways, its strings with capitals and the letters
   of the worlds of case, by cases derived by the probe among the
   characters it compares. It draws classes among the atoms of half its
   patterns, by classes derived by the probe among the characters it
   compares. It
   draws constraints under the C locale as parts of their own, never
   followed by a quantifier, a group that holds one quantified only
   where it captures nothing, so that it draws no form the crate
   refuses for them. It compiles a pattern with a bound by the classes
   it derives under each collation, and judges it by the `alnum` it
   derived, not by the collation's name: where that class's characters
   of ASCII are the letters and digits, the crate's answers are
   compared for every string of ASCII alone, and a string with a
   character past ASCII is either given up, and counted, or answered
   and compared; where they are not, the crate must refuse the
   pattern; else the run fails. Before its draws it writes the complete
   classes of `C`, `pg_c_utf8` and `pg_unicode_fast`, of `und-x-icu`
   where the server has ICU, and of a collation of libc it is given (see
   "The tool"), and checks those of the corpus's four collations, among
   the characters of the worlds of classes, against the classes the
   corpus derives. It compiles the patterns of the gate (see 5. below)
   by the classes of each collation but `C`: under the three the gate
   pins, it fails where a pattern is taken or refused otherwise than
   pinned while the server's classes are those of the gate's files, and
   where the classes differ from the files' under the files' version of
   Unicode; under another version it reports, as it reports the outcome
   under a collation of libc, and a run of CI shows each report as a
   warning. It runs in CI on PostgreSQL 18, 19 and master, under the C
   locale. Every night it runs on that night's master with larger
   bounds, then with CI's bounds in databases of collations other than
   `C`: ICU's `en-US` and, by `--libc-locale`, libc's `en_US.UTF-8` and
   `tr_TR.UTF-8`, which the night's job makes. There a pattern that
   reads neither cases nor classes answers as under `C`, and the others
   follow each collation's cases and classes; the data of these
   collations differ between machines, so they are not kept in the
   corpus. Where `GITHUB_ACTIONS` is set, a locale missing fails the run
   rather than skip it. A drawn pattern that the crate takes and
   PostgreSQL finds too complex is counted, not failed; a pattern at a
   limit, or one of the list that must be taken, must compile in both.
3. **The model.** It is a reference in the tests, written apart from
   the crate's tree, automata and division. It builds PostgreSQL's tree
   from the parsed pattern by code of its own. It decides whether a
   part matches a piece by a table of every part and every piece. It
   divides by trying every `m` of every concatenation: PostgreSQL's rule
   written as plainly as it can be. For a pattern compiled without its
   groups it decides a test and gives the match's bounds by the same
   table, from the parsed pattern read so. Every match is PostgreSQL's
   loop over its match from a place, `^` at the string's start, and the
   string with every match replaced is built from them. It shares only
   the parser with the crate, as the contract's rule "A reference apart
   from the engine" asks, and is itself checked against the corpus.
   Property tests compare the crate with it on patterns and strings
   drawn past the small worlds, long strings over few letters among
   them, where the divisions run past their budget; and the reading
   without regard to case, both ways, for the first match and every
   match, by tables drawn from those of `C`, of Unicode's simple
   mappings over the letters of the worlds of case and of a Turkish
   `i`, over strings with capitals; and patterns with classes, both
   ways, with regard to case and without it, by the classes of `C` and
   by classes drawn as ranges over the characters of the drawn strings.
   The model reads a constraint as the empty piece at each boundary of
   characters where it holds in the whole string, a character of a word
   being an ASCII letter, a digit or `_`; its places are boundaries of
   characters, so it never matches inside one. It gives up no string,
   so the tests judge a string with a byte past ASCII, by classes of
   words past ASCII, by the rule of the strings given up alone: given
   up, or answered with no match; every string of ASCII alone is
   compared with the model. The property tests draw anchors and bounds
   as parts of their own, never quantified, in groups that may be,
   both ways, with regard to case and without it, for the first match,
   the first match from a start and every match, over strings of ASCII
   letters, digits, `_`, spaces and characters of two to four bytes, by
   the classes of `C`, by drawn classes whose `alnum` holds characters
   past ASCII and by an `alnum` given over ASCII alone.
   It is compiled for
   the unit tests and under the feature `model`, off by default and
   outside the public API, which the fuzz target turns on. The mutants
   leave it out, as an oracle is not the code under test.
4. **Fuzzing.** A fuzz target compiles any text as a pattern, with
   its groups and without them, each of four readings: with no class
   given and with regard to case, by the classes of `C`, by them and the
   table of `C` without regard to case, and by classes and a table
   drawn; it builds `Cases` and `Classes` of drawn rows and ranges,
   which it refuses out of order, and walks the patterns taken over any
   bytes, so that nothing may panic. It searches every
   match from a drawn start and replaces every match in the two calls a
   caller makes, checks the first match from the start against the
   first of every match, and compares them with the model over short
   strings of valid UTF-8. Where drawn classes hold characters past
   ASCII, a string given up is no fault where it holds a byte past
   ASCII, and a fault otherwise, and an answered string with such a
   byte must have no match. A pattern read by drawn classes is taken
   and refused as by the classes of `C`, but for the bounds of memory
   and for a bound refused by a drawn `alnum` whose characters of ASCII
   are not the letters and digits.
5. **The gate.** A test of the crate, `the_classes_of_unicode` of
   `crates/pg-regex/src/tests.rs`, compiles in a build that optimizes,
   with their groups and as filters, the patterns of "The automata of a
   class of Unicode's size" by the classes PostgreSQL master gives under
   `pg_c_utf8`, `pg_unicode_fast` and `und-x-icu`, kept as files that
   `pg-regex-check classes` wrote (`crates/pg-regex/tests/data/`): each
   is taken within the memory `Regex::memory_usage` documents, or
   refused as its pin in `crates/pg-regex/tests/support/gate.rs` says,
   with whether the measure refused it. Timed, the median of nine
   compilings a case, it is the calibration of the measure. The pins
   hold for the classes they were set with: under another version of
   Unicode a pattern near a bound may move, which the live comparison
   reports without failing. An assertion beside a class of Unicode's
   size may make larger automata, so the gate holds patterns with
   anchors inside, as `(?:^|\s)(\w+)`, `^\s+|\s+$` and `(^|/)(\w+)/`,
   and bounds beside `\w`, as `\y\w+\y` and `\y\w{1,20}\y`, with those
   near the limits, `(?:^|x)\w{1,4}` and `\y\w{1,4}` and their twins of
   five. Timed, no case with a constraint passed 90 ms: the slowest
   anchor, `(?:^|x)\w{1,4}`, took 82.5 to 82.9 ms, and the slowest
   bound, `\y\w{1,4}`, 79.3 ms, both under `pg_c_utf8`. A bound alone
   reads the bytes of a word of ASCII, so its automata are the same
   under every collation.

## The tool

`tools/pg-regex-check`, not published, has five commands. `corpus`
writes the files of answers. `compare` compares the crate with a running
server. `cases` writes to a file the cases of the characters of given
patterns and of ASCII under a named collation, by the probe of the
corpus against a running server, for a count over strings no server
sees. `count` counts the cycles and instructions a byte of a batch
call, over the strings of a column of a Parquet file or of a file of
lines. It reads the processor's counters with the crate `pmu`. With
`--filter` it compiles the patterns without their groups and counts the
match alone. With `--cases` and such a file it compiles them without
regard to case by `Regex::with_options`, in each of its modes, and with
`--classes` and a file of `classes` by the classes it holds.

`classes` writes to a file the nine classes of a named collation, for
a count no server sees. A class must be complete, not complete among
some strings, so each is the core's **whole class**: one call of the
core's `regexp_replace` with `g`, over a string of every Unicode scalar
value but U+0000 and the surrogates, in order, some 4.4 MB, by
`[^[:name:]]+` replaced by nothing, keeps the characters of the class
under the collation of the call, as the core's engine tests them, its
test at match time among them: a class in a fraction of a second, where
a probe a character takes a million calls. The gate's files are made
so, from PostgreSQL master.

The table `cases` writes must be complete, not complete among some
strings: a pattern `é` under `pg_c_utf8` needs `É` though no string of
ASCII asks about it. So for each character `c` it probes the candidates
`c`, the characters of `lower(c)`, `upper(c)` and `initcap(c)` under
the collation, and the 127 of ASCII. It takes only the collations whose
engine's mapping lies among them: those of the C character type, whose
mapping is ASCII's; the builtin provider, whose `lower`, `upper` and
`initcap` of `C.UTF-8` are the simple mappings the engine uses, and
those of `PG_UNICODE_FAST` its full mappings, which hold the simple ones
among their characters, as `ᾳ` keeps `ᾼ` in its title case alone; ICU's
root, `und-x-icu`, whose full mappings are Unicode's; and libc, whose
`lower` and `upper` map each character by the functions the engine
calls. It refuses every collation of ICU but the root, whose tailored
full mappings may leave the simple one out. `compare` checks the table
before its draws, on each release CI runs: the row of `ᾳ` under
`und-x-icu` and `pg_unicode_fast`, which only `initcap` brings among
the candidates, and, under the corpus's three collations, the rows of
the characters of the worlds of case against the cases the corpus
derives. A count of the first match from the string's start is
also split by the match: the strings are divided by the answer of
`find_batch` first, then each part is counted apart, which bounds from
above what a call that answers only whether a string matches could
save. Built with its feature `steps`, the tool's `count --steps` gives
the crate's own count of steps instead, which needs no counters, of a
filter's match alone too. That build refuses to count cycles, as
counting steps costs time. `--compile` counts the compiling of each
pattern, with its groups or, with `--filter`, without them, taken or
refused, with the memory a pattern taken holds; with `--classes`, a
caller's first try with no class given before it. `--every`
counts every match of each string from `--start`, by the two passes of
`replace_every`, one that sizes each result and one that writes it, and
`--start` alone the first match from a start by `find_batch_from`;
neither count is split by the match, as a string's answer depends on
its start. `--budget` gives each call over a
batch of 64 strings, and each pass, a budget of the crate's steps, and
calls again as a caller in a database would: from the first string a
call did not finish, and a string that a whole budget does not finish
alone given up. Every count says how many strings were given up and
how many calls a batch took: by the first match, those given up past
ASCII, as a first match never passes its string's own budget; by every
match, those past their own budget or past ASCII together, as the one
error tells them no further. The first match packs the answers it keeps
before it sizes them, as Tessera's entry points do. With `--classes`, a
pattern whose bounds alone read `alnum` gets that class over ASCII
alone, by `Classes::with_ascii`, as Tessera gives it. `--copy` counts
the zeroing of a buffer allocated anew and the copy of as many bytes
into it, with their times.

The tool counted the match and the replacement by `\1` of batches of 64
strings, over a million values of `Referer` on an Apple M5 Pro, the
median of five readings. With the division by two walks of whole pieces
and no literals, query 29's pattern took 13.5 cycles a byte. Three ways
brought it to 2.8, and the steps of its match from 2.2 a byte to 0.5:
the literals before the automata, the division in PostgreSQL's order
within a budget, and the walks that stop where every rest matches. Each
serves every pattern it applies to: `google` went from 4.9 cycles a byte
to about 1.15 by its literal, and `http.*` from 9.9 to 1.0. Three of the
patterns counted are built to spend a budget: `a.*[@#]`, `^(.*)a*ba*$`
and `[./][a-z]+[0-9]`. They cost more than before the three ways, up to
one and a half times, as their possible starts or candidates fail and
spend the budget before the walk that finishes. Before the count, a
bound was set for these three: twice their earlier cost at most.

The same tool counted the costliest kinds of steps, with no budget,
over a string of a million bytes, each pass apart: 32 groups that may
be empty over empty matches took 17.17 cycles a step, the most; 32
groups `y?(y?)` before an `x` 13.2; `x{67}z|x` 4.9; `(x)(y*)` with 63
references 4.3; and at full size, over 268 435 454 bytes, a walk 2.3, a
count of characters 0.5 and a scan of literals 0.08. A caller that
bounds the time of a call by a budget takes the most of these with a
margin. Every match of `[^a-z]+` over URLs costs some 44 cycles a byte
a pass, some 270 cycles a match beyond its bytes, and every match of a
literal that most strings lack some 2 cycles a byte a pass.

Without regard to case the same tool counted, over 200 000 URLs, the
same steps a byte as with it for the filters of the words of a path and
for every run of what is not a letter replaced, and some 1 to 5 per
cent fewer for query 29's pattern and a piece of a match: the walks are
the same. The cycles differ where the literals do: the filter of
`/(?:PHOTO|VIDEO)/` took 1.57 cycles a byte against 1.02, 3.44 against
1.63 on the strings that match and 1.28 against 0.91 on the others, and
`PHOTO` 1.07 against 0.79, a search of the literals of every case in
place of one or two. Query 29's pattern took 0.97 of the cycles of its
twin with regard to case, the replacement of every match 1.004 and the
piece 1.009. Compiling took 1.1 to 3.2 times the cycles of the same
pattern with regard to case, at most some 0.7 million cycles.

With classes the same tool counted, over 200 000 strings of each of
four columns, URLs, short strings, words between runs of white space
and words of many scripts, by the classes PostgreSQL gives under `C`,
`pg_c_utf8` and `und-x-icu`, the same steps a byte for each pattern of
classes as for its twin of ASCII, or fewer: `\d+` as `[0-9]+`,
`[^[:alpha:]]+` as `[^a-z]+`, and the piece
`^(\w+)://(?:www\.)?[^/]+/(\w+)` 2.493 against 2.510; no string given
up, and one call a batch of 64 at a budget of 125 506 000 steps. A
step costs no more where the tables are Unicode's: at most 13.36 cycles,
every match of `[^[:alpha:]]+` under `pg_c_utf8`, against 13.44 for its
twin, and 1.61 for `^\W*(\w+)` over the words of many scripts, under
the 17.17 of the costliest steps above. Compiling under Unicode's
classes, with a caller's first try with no class before it, took at
most 106.7 million cycles by the median, 111.3 at its most reading,
some 25 ms at 4.5 GHz, the piece under `und-x-icu`, and the piece
under `pg_unicode_fast` held the most memory, 1 517 743 bytes; under
`C` at most 0.60 million cycles.

With constraints the same tool counted, over 200 000 strings of each
of the columns of a caller's cases, each pattern by the classes of its
case's collation, at a budget of 125 506 000 steps: one call a batch of
64, and no string given up but by `\y[0-9]+\y` over strings of many
scripts under `pg_c_utf8`, every one of them, as that pattern has no
literal the crate searches. The cycles a step of the patterns of those
cases were 0.45 to 9.94, the most the trim `^\s+|\s+$` by every match
over short strings, whose sizing and write each search the whole
string, some 2.3 steps a byte, where each of its twins `^\s+` and
`\s+$` stops in a few steps. Two passed the 17.17 cycles of the
costliest steps above. `\Y` over a thousand strings of 900 characters
of two to four bytes, drawn at random, took 19.97 cycles a step, where
`a{0}`, which matches the same empty pieces with no constraint, took
19.48: the cost is that of every match, some 350 cycles an empty match,
not of the constraint, and over a repeated string the two took 15.10
and 15.90. And `\y[0-9]+\y` over the strings of many scripts took 39.08
cycles a step, as each string is given up in some 59 cycles at its
first byte past ASCII, charged some 1.5 steps. Compiling took at most
0.57 million cycles, query 29's key by `\A` and `\Z`, 0.13 ms at
4.5 GHz.

## What we decided not to do

- **Flags other than `i`, quantifiers that prefer the shortest, back
  references, ranges beyond ASCII.** Left to PostgreSQL; each later
  form comes with its corpus of answers. A range beyond ASCII without
  regard to case needs the cases of each of its characters, given as
  the cases of the pattern's characters are.
- **Collating elements and equivalence classes**, `[[.a.]]` and
  `[[=a=]]`, a `[` as a plain member of a bracket expression, and the
  escapes inside one other than the class escapes. Left to PostgreSQL:
  rare in queries, and each a rule of its own.
- **The flags `n`, `p` and `w`.** Under `n` and `p`, `.` and a bracket
  expression with `^` no longer match a newline, and under `n` and `w`
  `^` and `$` match beside one, which `regex-automata`'s line anchors
  could give; but the flags `start` and `end` would no longer tie a
  match to the string, and the corpus needs PostgreSQL's answers under
  the flags, over strings that hold a newline, as the strings of its
  world of answers do.
- **A bound read exactly beside a character past ASCII** under a
  collation whose words go past ASCII: the strings that hold such a
  character are given up (see "The bounds of a word: read on ASCII, the
  rest given up"), which also names the ways refused for it.
- **`^a|^b` tied by the flag `start`**: no query asks it; it is taken,
  and walked with its assertions.
- **Other functions of PostgreSQL**, such as `regexp_count`,
  `regexp_matches` and `regexp_split_to_table`. The crate gives the
  first match, the matches one after another from a start, their
  groups, and the replacement of one match and of every match; a
  caller's functions read them, compiled with or without the groups as
  PostgreSQL compiles them. A call that gives the matches of a batch of
  strings at once would need room that grows with the bytes.
- **A call that answers only whether a string holds a match**, as
  above.
- **Encodings other than UTF-8.**
- **A C API.** It belongs to the caller, beside its cache of compiled
  patterns.
- **Proofs by Kani**, a tool that proves properties of Rust code within
  bounds. The automata are a dependency, and the parser and the division
  are checked by the corpus and the model, which search wider than
  bounded proofs could.
- **Publication on crates.io.** A decision of its own.

## Files

- **`Cargo.toml`**: the workspace's versions of the dependencies, the
  features of regex-automata its literal searches need, and the
  optimized build of regex-automata, regex-syntax, memchr and
  aho-corasick in the builds of tests, the mutants' among them, as the
  tests build automata by the thousand.
- **`Makefile`**: the target rust-check, which lints and tests the tool
  with its feature steps too.
- **`.cargo/config.toml`**: the alias cargo pg-regex-check.
- **`crates/pg-regex/Cargo.toml`**: the crate's dependencies, the
  feature model, and alloc-count for the tests under its cfg.
- **`crates/pg-regex/README.md`**: the crate's page.
- **`crates/pg-regex/src/lib.rs`**: the public API, Regex, Matches,
  Cases, Class, Classes with its class over ASCII alone, and Options,
  and the crate's documentation.
- **`crates/pg-regex/src/parse.rs`**: the parser of the forms, its
  reading without groups, its folding by the caller's cases, its
  classes by the caller's ranges, the constraints, the flags start
  and end taken from the parsed pattern and the bounds' test of
  alnum, the limits of counts, of size and of ranges, and the measure
  of a pattern that names a class.
- **`crates/pg-regex/src/tree.rs`**: PostgreSQL's tree, a constraint a
  plain leaf.
- **`crates/pg-regex/src/literals.rs`**: the literals and their
  searches.
- **`crates/pg-regex/src/automata.rs`**: the building of the automata
  within the bounds of memory and of building, the assertions of the
  constraints, the walks backward shrunk within their bound, the
  settled states, the start states and ends of a walker that looks at
  the bytes beside its piece, and the walks with their charges of the
  budget.
- **`crates/pg-regex/src/search.rs`**: the match, the division, the
  search from a place and its marks, the copy of the search for a
  pattern that holds a constraint, the starts of no bound at bounds of
  characters, the check of a string's bytes and the answer given up, the
  budgets of a call and of a string's walks, the covered and the checked
  searches, the walkers of the tree in boxes, Captures and CallError.
- **`crates/pg-regex/src/replace.rs`**: Replacement, the replacement of
  every match and its budget.
- **`crates/pg-regex/src/error.rs`**: Refusal.
- **`crates/pg-regex/src/model.rs`**: the model, of a match, of a
  test and of every match.
- **`crates/pg-regex/src/count.rs`**: the count of a call's work, its
  bound, the bound of every match and the budgets.
- **`crates/pg-regex/src/properties.rs`**: the property tests.
- **`crates/pg-regex/src/tests.rs`**: the unit tests of the parser, the
  tree, the classes and the limits, and the gate.
- **`crates/pg-regex/tests/data/`** and
  **`crates/pg-regex/tests/support/gate.rs`**: the classes PostgreSQL
  master gives under three collations, and the gate's pins, which the
  live comparison reads too.
- **`crates/pg-regex/tests/corpus.rs`** and
  **`crates/pg-regex/tests/corpus/`**: PostgreSQL's answers, the worlds
  of case and of classes among them, and the tests that read them.
- **`crates/pg-regex/tests/support/corpus.rs`**: the reader of the files
  of answers, shared by the model's tests and the tests of the corpus.
- **`crates/pg-regex/tests/alloc.rs`**: the test of allocations.
- **`crates/pg-regex/tests/stack.rs`**: the bound of the stack.
- **`crates/pg-regex/fuzz/`**: the fuzz target.
- **`tools/pg-regex-check/`**: the tool of the corpus, the comparison,
  the cases, the classes and the count, with the recognizer of the
  forms, the generator of the worlds, the world of every match, the
  worlds of case and of classes with their derived cases and classes,
  and the list written by hand.
- **`.github/workflows/ci.yml`**, **`.github/workflows/fuzz.yml`** and
  **`.github/workflows/nightly.yml`**: the jobs of the crate alone, of
  each PostgreSQL version, of fuzzing and of the nights, the last with
  the locales of libc it makes for the comparison.
- **`.github/workflows/mutants.yml`**: the job that runs the mutants of
  a change's lines.
- **`.cargo/mutants.toml`**: the crate among the packages whose tests
  judge mutants, its model left out.
- **`openspec/specs/pg-regex/contract.md`**: the rules of the crate's
  build.
- **`openspec/specs/pg-regex/public-api.txt`**: the snapshot of the
  public API that CI compares the crate's with.

## Tests

- **`crates/pg-regex/tests/corpus.rs`**: the refusals and the answers
  against the files of PostgreSQL's answers: the two worlds of
  refusals, the worlds of answers, of tests, of replacements and of
  every match, and the list written by hand, each pattern compiled both
  ways where taken, and the patterns refused by one way alone for a
  limit bounded. The world of every match compares the matches, the
  first match of a batch from each start and the strings of
  `replace_every`. `the_worlds_of_case` reads the three files of case,
  compiling each pattern both ways by the file's cases, for the match
  and the groups, the match alone and the strings replaced; the list
  written by hand reads its lines without regard to case the same way,
  and the refusal of `[ǅ-ǅ]`. `the_worlds_of_classes` reads the four
  files of classes, compiling each pattern both ways, with regard to
  case and without it, by the file's classes; the list written by hand
  reads its lines with classes under the same collations, and its
  patterns of classes refused; and the worlds of refusals compile each
  pattern with no class given and with the classes of `C`.
  `the_world_of_constraints` reads the file of constraints, the match,
  the groups, every match from two starts and the replacements; the
  list written by hand reads its lines of constraints, an answer given
  up taken where its string holds a byte past ASCII and its
  collation's `alnum` goes past ASCII.
- **`crates/pg-regex/src/model.rs`**: the model against the files of
  answers, of replacements and of the list written by hand, of a match
  and of a test.
- **`crates/pg-regex/src/properties.rs`**: the crate against the model
  over drawn patterns and strings, of a match, of a test, of every match
  from drawn starts, of the string with every match replaced and of the
  first match of a batch from a start; the reading without regard to
  case, `case_as_the_model_with_groups` and
  `case_as_the_model_without_groups`, by drawn tables; the classes,
  `classes_as_the_model_with_groups` and
  `classes_as_the_model_without_groups`, by the classes of `C` and drawn
  ones; the constraints, `bounds_as_the_model_with_groups` and
  `bounds_as_the_model_without_groups`, and past ASCII,
  `bounds_past_ascii_as_the_model` and
  `bounds_over_ascii_as_the_model`; a batch against
  each string
  alone within the bound of work, and within budgets from none up to its
  whole work, each string answered as alone and the rest not finished;
  the covered and the checked paths in the same steps; calls refused
  for their room; and the compiled values shared by threads, and a
  refusal and an answer that own no memory, checked by the compiler.
- **`crates/pg-regex/src/count.rs`**: the work of calls against its
  bound, exactly for small cases: patterns slow for backtracking,
  batches of empty strings, a long string among short ones, divisions
  past their budget, settled states, and replacements; every match
  within its bound, the strings the budgets of a string keep and give
  up, as `x[^y]*z|x` over 64 `x`, `x{100}z|x` and `(x)(y*)` with 2 000
  `\2` given up and `x{67}z|x`, `.{100}|.` and Q29's addresses kept;
  budgets that leave nothing, then a step, before each kind of unit;
  budgets of a call's whole work; a write at its sizing's budget; and
  the checks a covered batch, a covered replacement and a covered
  batch from a start make, none, against a step less, each unit
  checked.
- **`crates/pg-regex/src/tests.rs`**: the forms taken, the forms
  refused and their places, both ways, the limits and where the two
  ways part, the time of compiling the
  largest set of literals, and PostgreSQL's tree. Without regard to
  case: `Cases::new` over rows out of order, `cases_ascending`; the
  folding by the rules of `C`, by Unicode's simple mappings and by a
  Turkish `i`; `ǅ`, `[ǅ]` and `[ǅ-ǅ]`, the Kelvin sign and `ſ`; a
  character the rows lack, `a_character_the_rows_lack`; the refusals
  and the limits the same as with case, both ways, and a pattern of `σ`
  and `ς` past the bound of memory only without regard to case; and
  the 64 literals of `google`. With classes: each escape alone, negated
  and in a bracket expression, `class_escapes`; each name,
  `class_names`; the four fixed classes, `the_fixed_classes`; `upper`
  and `lower` without regard to case; a class given empty,
  `classes_given_empty`; `Classes::with` over ranges out of order and
  overlapping; the places of refusals; the limit of ranges and a huge
  class; and the measure, its shapes, its limit and its order among the
  limits. The gate, `the_classes_of_unicode`, in a build that
  optimizes, as "Tests against PostgreSQL" says. With constraints: the
  parsed pattern and the flags of anchored patterns,
  `the_flags_of_anchored_patterns`; `quantified_constraints`; the
  bounds by the classes of `C`, `the_bounds_of_a_word`; refused and
  taken by each shape of `alnum`, `bounds_refused_and_taken` and
  `a_bound_by_other_classes`; by an `alnum` over ASCII alone,
  `bounds_by_an_alnum_over_ascii`; and the strings given up by every
  call within every budget, `strings_given_up_past_ascii`.
- The tests beside the modules: in `automata.rs`, the time of finding
  the settled states, in the release build, and a walker refused for
  its memory; walks over a piece inside a string that see the bytes
  beside it, forward and back,
  `the_walks_see_the_bytes_beside_their_piece`, a constraint beside a
  part that may be empty,
  `a_constraint_beside_a_part_that_may_be_empty`, the settled states of
  a walker that looks ahead, and a walker that looks at nothing keeping
  one start state; in `literals.rs`, the literals taken; in `search.rs`,
  the stops where every rest matches, the starts from the literals, the
  check dropped after sixteen strings, the slots written again, the
  candidates down the words, the automata built, starts inside
  characters of two to four bytes, at the end and past it, the marks
  kept across divisions, the first match from a start by hand, and its
  room too short, a pattern without a constraint that looks at nothing,
  and the starts of `\Y` at bounds of characters,
  `the_starts_of_no_bound_at_characters`; in `replace.rs`, the
  replacement, a write given a length not its sizing's, and a write past
  its buffer.
- **`crates/pg-regex/tests/alloc.rs`**: no allocation in a call, under
  `--cfg count_allocations`, with a pattern compiled any of the four
  ways, with classes among them, for every match and every replacement
  too, a string given up and calls stopped by their budget among them;
  a huge class refused with no copy of it,
  `a_huge_class_is_not_copied`; and strings given up past ASCII, with
  bounds and `\Y` over characters of several bytes,
  `strings_given_up_take_no_memory`.
- **`crates/pg-regex/tests/stack.rs`**: the deepest shapes a search
  found, compiled and called each on a thread of the documented bound
  of the stack in a build that optimizes, and on a larger one where
  `cfg(debug_assertions)` is on, which checks no bound.
- **`crates/pg-regex/fuzz/`**: any text and any bytes, every match from
  any start, the four readings and drawn rows of cases and ranges of
  classes, in the fuzz workflow.
- **`tools/pg-regex-check/`**: the tool's own tests, which
  `make rust-check` runs, with its feature `steps` too. One of them
  checks the list written by hand: every pattern to take is of the
  forms, and no pattern to refuse is. Others read a file of cases back
  and refuse it out of order, and count a filter's steps without regard
  to case. Others read a file of classes back and refuse it, derive
  whole classes among characters, recognize the forms with classes,
  draw classes, and count a pattern by classes after a first try with
  none. `compare` checks the table of `cases` and the classes before
  its draws on each release CI runs, as "The tool" says.
- CI's job of the crate alone: its tests, the allocations, Clippy over
  the crate with its feature `model`, its documentation with every
  warning an error and its examples, its direct dependencies, a dry run
  of publishing, the tests of the packed crate, and its public API
  against its snapshot. CI's job of each PostgreSQL version: the files
  of answers made again and compared with the files kept, and the live
  comparison, larger every night.
- The mutants of the crate's changed lines, judged by these tests.
