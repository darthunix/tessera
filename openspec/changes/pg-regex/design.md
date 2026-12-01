## Context

PostgreSQL's engine of regular expressions, Henry Spencer's, compiles a
pattern into two things (`src/backend/regex/regcomp.c`): an automaton
of the whole pattern, and a tree of the pattern's parts, which says how
a match is divided among its groups. A search (`regexec.c`) first finds
where a match lies, then **dissects** it along the tree. The engine
builds its automata's states lazily, during the search, and starts
afresh at each call. `regexp_replace` calls it once a row, after it has
turned the row's string into an array of 4-byte characters
(`replace_text_regexp` in `src/backend/utils/adt/varlena.c`).

In the profile of ClickBench's Q29 (see proposal.md, Why) the building
of states (`miss`, `getvacant`) is half of the query, the walks of the
automata (`longest`, `shortest`) a fifth, the dissection and the
conversion of characters the rest of the function's 87 per cent.

The rules by which the engine chooses a match are PostgreSQL's own.
Perl's rule, which the `regex` crate follows, gives other groups for
some patterns, so no ready engine of the Rust ecosystem gives
PostgreSQL's answers. The crate `regex-automata`, the lower layer of
`regex`, builds deterministic automata and lets its caller walk them a
byte at a time, which is all the division by PostgreSQL's rule needs.

## Goals / Non-Goals

**Goals:**

- PostgreSQL's answers: the match and the groups of every pattern the
  crate takes, for every string of valid UTF-8 without U+0000, as a
  server in UTF-8 gives them; every other pattern refused, so that the
  caller can leave it to PostgreSQL.
- The forms of Q29's pattern and of patterns like it: anchors,
  characters, `.`, brackets, greedy quantifiers, groups, and `|` with no
  group below it.
- At most 10 cycles a byte on Q29's pattern over its strings, within
  the budget of 12 that brings the query level with pg_duckdb.
- No memory taken by a call once its pattern is compiled, and steps
  bounded by the bytes times a constant of the pattern.
- Tests that put PostgreSQL itself in the loop, without Tessera.

**Non-Goals:**

- Flags (`i`, `g`, `n` and the others), quantifiers that prefer the
  shortest match, back references, classes that depend on the locale,
  constraints other than `^` first and `$` last, lookahead.
- Other functions of PostgreSQL: `~`, `regexp_match`, `regexp_like`,
  `substring` by a pattern. They can share the crate later.
- Encodings of the server other than UTF-8.
- A C API and the use from Tessera: the next change,
  `regexp-replace-batch`.

## The whole

A pattern goes through four steps once, when it is compiled; a string
goes through three at each call.

```
 compile, once                          a call, each string
 -------------                          -------------------
 pattern text                           bytes of the string
     |                                       |
     v                                       v
 parser of the forms ---- refusal      the literals: a string
     |                                 without them has no match,
     v                                 and they give the starts
 PostgreSQL's tree of parts                  |
     |                                       v
     v                                 the match: leftmost start,
 the pattern's literals, and           longest end (automata of
 automata of regex-automata,           the whole pattern)
 dense, for the whole pattern                |
 and for the sides of each                   v
 concatenation, with their             the division along the tree
 states from which every rest          (the left part's ends, the
 matches                               right part checked from the
     |                                 last; walks that stop where
     v                                 every rest matches)
 compiled pattern (Sync)                     |
                                             v
                                       bounds of the match and of
                                       each group, in bytes
                                             |
                                             v
                                       the replacement, written
                                       into the caller's buffer
```

Q29's pattern, `^https?://(?:www\.)?([^/]+)/.*$`, becomes this tree:

```
                 .  concatenation
               /   \
  https?://(?:www\.)?   .  concatenation
     plain part       /   \
               (  group 1   /.*
               |           plain part
             [^/]+
             plain part
```

On `http://www.ex.com/a` the match is the whole string, tied by `^`
and `$`. The upper concatenation gives its left part the longest piece
after which the rest matches `([^/]+)/.*`: `http://www.`, 11 bytes,
since the rest, `ex.com/a`, matches. The lower one gives the group the
longest piece after which `/.*` matches the rest: `ex.com`. The
replacement `\1` writes `ex.com`. Perl's rule gives the same answer
here; it does not for every pattern (see "PostgreSQL's tree").

## Decisions

### A crate of its own

The engine is the crate `pg-regex`, meant for use outside Tessera, as
`relhash`, `relspill` and `datum-arrow` are. Its answers are checked
against PostgreSQL directly, with no node, expression or batch of
Tessera between them, so a difference is the engine's; and the crate
can grow forms without a change of Tessera.

Refused: the engine inside `tessera-kernels`. Its tests would run
through the kernels' interfaces, and a crate that others can use is
worth the boundary.

### Automata of regex-automata

The crate builds, from its parsed pattern, the expressions of
`regex-syntax` (its `Hir`) directly, and from them dense deterministic
automata of `regex-automata`; it walks them a byte at a time through
the crate's `Automaton` trait, which takes no memory. A dense automaton
is a table of a state and a byte to the next state; matches are seen a
byte late, and the walk feeds the end of the input to see a match that
ends there. Each automaton is built:

- to report every position where a match ends, `MatchKind::All`. The
  default, Perl's leftmost-first rule, drops the paths of lower
  priority after a match: on `ab` the automaton of `a|ab` would stop
  at `a`, where PostgreSQL takes `ab`;
- tied to the position it starts from, `StartKind::Anchored`, since the
  walks start where the match or the piece starts;
- reversed, `thompson::Config::reverse`, for the walks from an end
  back to a start; the expressions carry no groups, which the tree
  holds, and the compiler is told to keep none
  (`WhichCaptures::None`), as a reverse automaton requires;
- within the bounds of its nondeterministic automaton, of the automaton
  kept and of the memory of its building (`nfa_size_limit`,
  `dfa_size_limit`, `determinize_size_limit`), which make the bounds of
  memory that `Regex::new` names: the first bounds each nondeterministic
  automaton alone by the pattern's whole memory, which refuses
  `(?:.{100}){100}$`.

Refused:

- The `regex` crate. Its groups follow Perl's rule, and its searches
  for groups fill caches that grow.
- The lazy automata of `regex-automata` (`hybrid`). They build their
  states during a search, in a cache that takes memory.
- An engine all of our own. The building of a deterministic automaton
  from a pattern is the larger part of an engine, and `regex-automata`
  has it, tested; our code would be the parser and the division alone.

### The forms taken, the rest refused

The parser takes the forms `Regex::new` lists and refuses everything
else, PostgreSQL's errors among them: a pattern it refuses goes to
PostgreSQL, which gives the answer or the error itself. A refusal is
therefore always safe, and the parser is strict where it is not sure; a
mistake that takes a pattern PostgreSQL reads otherwise is the one
danger. The forms left out, and why:

- Back references: the language is not regular, and the engine has a
  matcher of its own for them.
- Quantifiers that prefer the shortest: they change the tree and the
  division (the shortest left part, `crevcondissect`) and mix with
  greedy ones; a later change.
- A quantified group that captures, and `|` over a group that
  captures: iteration and alternation nodes of the tree
  (`citerdissect`, `caltdissect`); a later change.
- Class escapes and class names (`\d`, `[[:alpha:]]`) and constraints
  such as `\y`: they depend on the locale's classes of characters or
  need to look at neighbours.
- `^` and `$` inside a pattern, flags, embedded options and directors:
  rare, and each a rule of its own. `^` first and `$` last are taken
  only where no `|` lies outside a group: PostgreSQL splits a pattern
  at `|` first, so `^a|b` is `^a` or `b`, and matches `b` in `/b`.

### Limits

A pattern of the forms is refused past the limits `Regex::new` names:
1 000 characters, parentheses 16 deep, 32 groups that capture, a size of
10 000 once its counts are written out, and the bound of memory of its
automata. The bound, 4 MiB, is of the automata kept, all of a pattern's
together, and of the bits of "Walks that stop where every rest matches".
Each nondeterministic automaton they are built from is bounded alone by
4 MiB. Another, 16 MiB, bounds the memory of their building, which can
be far more than an automaton keeps: it is shared out among the automata
equally, and an automaton whose alphabet has more than four classes of
bytes gets its share divided by a quarter of their number, as its
building walks every state's set once a class, so that its time grows as
the memory times the classes. The third automata of "The division" may
use a third more. The limit of size bounds each expression before it is
compiled. The bounds keep compiling within about a tenth of a second, as
`regex-automata` counts the memory closely but not to the byte; the list
of choices below says what the sharing costs. The automata are those the
pattern's anchors need: the whole pattern forward unless `$` ties the
match to the end and nothing has to check it, one to find the leftmost
start unless `^` gives it, and two for each concatenation, with a third
where the memory left allows it (see "The division"). The prefilters of
the literals are bounded too: literals of at most 16 bytes, 64 in all,
and their memory taken from the same 4 MiB; and the states from which
every rest matches are found over the states an automaton keeps, so
within its bound. The limits keep compiling small and its recursion
shallow, by three depths that each has a bound: the parser recurses once
a level of parentheses, at most 16; the tree nests to the right once a
group that captures, so its depth is at most twice 32 and the 16 levels;
and the compiler of `regex-automata` recurses once a level of its
expression, whose depth is that of the parentheses and the quantifiers,
at most about twice 16. The division recurses along the tree. Every
concatenation has automata of its sides, so their number and size grow
with the groups, which the bound of memory takes in. A refusal for a
limit is an error of its own kind, apart from a form not taken, so that
the tests can tell the two; the tests check the depths with 32 groups
side by side as well as nested.

PostgreSQL bounds a pattern otherwise: it refuses one whose automaton
needs more than the room of 500 000 states of four arcs each
(`REG_MAX_COMPILE_SPACE` in `regguts.h`), and its removal of empty arcs
(`fixempties` in `regc_nfa.c`) adds arcs as the square of a run of
parts that can match nothing. A short pattern such as
`(?:(?:a?){50}){50}`, of size 2 500, may pass that room; and it copies
a repeated part before it simplifies it (`repeat` and `dupnfa`), so
`(?:(?:(?:a{0}){255}){255}){255}`, of size 0, passes it or the depth of
its stack. No limit of size can promise that PostgreSQL compiles a
pattern the crate takes.

The crate does not copy PostgreSQL's measure, which is a detail of its
automata: a caller that must give PostgreSQL's errors compiles each
pattern in PostgreSQL as well, once, as Tessera's batch function will.
Both errors are `2201B`, "invalid regular expression", told apart only
by their text: the tool reads the twelve texts of PostgreSQL's errors of
syntax (`regerrs.h`) as such, "regular expression is too complex" and
"too many colors" as its measure, and stops on any other text, out of
memory or a bug of the engine among them, which is no verdict on the
pattern.

### PostgreSQL's tree

The crate builds the tree as PostgreSQL's parser does for these forms
(`parse`, `parsebranch` and `parseqatom` in `regcomp.c`):

- A branch gathers its parts into one plain part, matched by an
  automaton, until it meets a part with a group that captures. There
  it becomes a concatenation of what came before and of a second
  concatenation: that part, then the rest of the branch, parsed the
  same way. A side that is empty is dropped. The concatenations nest to
  the right.
- A group that captures is a capture node over the tree of its
  contents; a group inside a group, `((x))`, is two capture nodes.
- A group that does not capture, with no capturing group inside, is a
  piece of the plain part around it; with one inside, its tree takes
  that group's place in the branch, without a capture node of its own.
- `|` with no capturing group in its branches is a plain part.

The shape matters: the division depends on where the concatenations
are. On `abb`, `^a?(?:ab)?(b*)$` is a concatenation of the plain part
`a?(?:ab)?` and the group. The plain part takes its longest piece,
`ab`, and the group `b`; Perl's rule takes `a` for `a?` first and
leaves `bb` to the group.

### Literals before the automata

Most strings a pattern meets do not match it, and many patterns hold
literals every match must have. The crate takes them from the pattern
when it is compiled, and looks for them with the searches of
`regex-automata`'s prefilters, which run on `memchr`'s and
`aho-corasick`'s vector code, before any automaton:

- **The literals a match begins with.** `regex-syntax` extracts, from
  the pattern's expression, the set of literals of which one begins
  every match, when the set is finite. With `^` a string that does not
  begin with their common start has no match, told by a comparison at
  its start, made before the check of a literal every match holds
  (below), whose scan it spares, and dropped with it: alone it gains
  nothing, as the walk from the start refuses such a string as soon.
  With neither `^` nor `$`, the positions where one of them occurs are
  the only starts a match can have: each, from the left, the next search
  starting a byte after the last candidate, is tried by a forward walk
  of the whole pattern from it, and the first from which a match ends is
  the leftmost start, with the last end of that walk the match's end.
  The search of the candidates and these walks share a budget of steps,
  the string's length and one; a walk or a search stops where the budget
  runs out, and the call then finds the start by the walk from the
  string's end, as below, down to the first candidate not refused, as no
  match starts before it; so it does where a literal longer than the
  room left could begin before the candidate found and run past the span
  searched. With `$` and no `^`, that walk, of the pattern tied to the
  end, already stops where no match can start, and the literals give no
  starts.
- **A literal every match holds.** Read from the pattern's parse, the
  longest run of characters that every match holds in that order and
  whose first 16 bytes, those searched, the common start of the literals
  a match begins with does not hold: the characters of the top
  concatenation's parts that every match passes through once, through
  groups, a run broken by any other part; and the run of such a part
  inside a part repeated at least once, as `ab` in `x(?:ab)+y`. A string
  without it has no match. A run the common start holds is told by the
  comparison at the start or by the search of the candidates, so
  `google.*yandex` looks for `yandex`. As a check that rejects nothing
  costs a scan of the string, a batch drops the check once it refused
  none of the first sixteen strings it was made on. With `$` and no `^`
  there is no check: the walk from the end, which comes first, mostly
  stops in a byte or two, less than a scan.

The scans count as steps: a step a position they advance; a candidate
is charged by its walk, which takes a step at least, so a first
candidate whose walk runs to the string's end fits the budget.

A prefilter is used only where `regex-automata` calls its search fast;
a set of many short literals, such as one of ten digits, is not.

Refused: a literal search of the crate's own, without vector code: some
times slower, for a few lines saved; and the prefilters of the
`regex` crate's whole engine, which is the crate refused above.

### The match

PostgreSQL takes the leftmost start at which some match starts and,
for a pattern whose parts prefer the longest, as all the forms taken
do, the longest match from there (`find` in `regexec.c`, which
`pg_regexec` calls for a pattern without back references). Without
back references the dissection that follows always succeeds, so this
is the match. Where no literal gives the start (see above), the crate
finds the match in two walks at most:

1. a reverse automaton of the pattern followed by any bytes, from the
   end of the string to its start, which stops in a state of match at
   every position where some match starts; the leftmost is the start.
   Bytes rather than characters, so that the tail adds no classes of
   bytes to the automaton: the pattern matches whole characters, so a
   match it begins starts at a boundary of characters, and an empty one
   begun inside a character begins at 0 too, further left;
2. a forward automaton of the pattern from that start, which passes a
   state of match at every position where a match from it ends; the
   last is the end.

With `^` the start is the string's start and the first walk is not
made. With `$` a match must end at the string's end: the first walk
uses the pattern itself, tied to the end, and the second is not made.
With both, the match, if any, is the whole string. When the tree has a
concatenation, its topmost one, under any capture nodes above it,
covers the whole pattern, and its division says whether the string
matches; otherwise one forward walk of the pattern says it, since a
capture node over a plain part divides nothing and checks nothing.

### The division

A concatenation over a piece from `b` to `e` gives its left part the
longest piece `b..m` that the left part matches and after which the
right part matches `m..e` (`ccondissect` in `regexec.c`, which tries
the left part's ends from the longest down). The crate finds that `m`
as PostgreSQL does, within a budget:

1. a forward automaton of the left part, from `b`, until it dies or
   reaches `e`, marks in a bitmap each `m` where the left part matches
   `b..m`; these are the candidates;
2. from the last candidate down, a forward automaton of the right
   part, from `m`, says whether the right part matches `m..e`: its walk
   ends where the automaton dies, at `e`, or where it stands in a state
   from which every rest matches (see "Walks that stop where every
   rest matches"); the first candidate it accepts is `m`;
3. the walks of step 2 share a budget, the piece's length and one in
   steps, each walk charged four steps more for its start, which the
   budget holds for the first: a walk's call costs about the
   instructions of four steps, and candidates that fail at once must
   spend the budget too; a walk stops where the budget runs out, and a
   reverse automaton of the right part then walks from `e` down until
   the first position that is both a start of the right part and a
   candidate: that is `m`, the largest.

Where the right part ends at once, as `/.*` after a domain, step 2
takes a few steps where a walk of the whole piece took all of them;
where it does not, step 3 bounds the cost at one walk of the piece more
than the division cost before. Each concatenation therefore has two
automata, the left part forward and the right part back, and a third,
the right part forward, where it fits (below).

The right part forward can be far larger than the right part back: in
`^x(.*)(y[a-z]{30})$` the root's right part forward must keep where
each `y` of the last 31 bytes was, some 2^31 states, while backward it
reads 30 letters and a `y` once. So the third automaton of each
concatenation is built last, after the automata the pattern needs and
the searches of its literals, from the memory they left and with the
share of building it would have among all the automata; where it does
not fit it is given up, and that concatenation divides by two walks of
the piece: the reverse automaton of the right part from `e` marks
every start of the right part, and the forward automaton of the left
part takes the last of its ends that is marked. The memory the
buildings of a pattern may use grows by a third at most, to some
21 MiB, and the third automata refuse no pattern that the other
automata let pass; measured, the costliest patterns tried, as
`^(x)((?:(?:a|b?){36}){36})$`, whose third automaton is given up past
its share, still compile within a tenth of a second.

Refused: PostgreSQL's order alone, which is quadratic, as `^(.*)a*ba*$`
over `b` and many `a` shows; and the two walks of the whole piece
alone, which walk the right part to `b` even where it is settled after
a few bytes, as in query 29's pattern.

Then the left side and the right side are divided the same way, and a
capture node records its piece. The bitmap holds a bit a position of
the string, one more than its bytes, and the divisions use it one after
another; the caller gives it, as a scratch area of 64-bit words sized
for the longest string of the batch, so that a call takes no memory.
A division clears only the words of its piece before its first walk,
never the whole area, so a long string followed by short ones costs no
more than their bytes, and looks down those words once at most for
the candidates, from the last. Each concatenation walks its piece at
most three times, the left part once, the right part forward within
the budget and once back, and each walk takes a step a byte and one at
the end of its piece; the match takes at most four, the scan of the
literal every match holds, the search of the candidates and their
walks within their budget, the walk from the end and the walk forward.
So the steps of a call, its words of the bitmap among them, stay
within the bytes and the strings of the batch, times a constant of the
pattern: three times the nodes of the tree and four. The replacement's
work is of the bytes it writes and of the strings, times a constant of
the replacement.

### Walks that stop where every rest matches

A walk that asks whether a part matches up to the end of a piece, or
where the last match from a start ends, can stop early when its
automaton stands in a state from which every rest of valid UTF-8
matches: the answer is yes, and the end is the piece's end. After the
`/` of `/.*`, every rest matches. When an automaton is built, the crate
finds these states: those whose end of input is a match and from which
every character, read byte by byte, leads to such a state again, the
largest such set, computed with a list of the states left to check
over the states the automaton can reach. A state of match is one whose
state before matches at the end of input, as a match is seen a byte
late; so when a walk meets a state of match it asks whether the state
before was one of the set, and a state of the set is seen one byte
after the walk reaches it, whatever the width of the characters, at no
cost to the other steps. `[^/]*$` after a `/` is not of the set, as a
rest with another `/` fails. For bytes that are not UTF-8 the answer
may differ from what a full walk gives, which the crate does not
promise anyway: its bounds stay within the string.

Refused: a special case of a pattern that ends in `.*`, which would
miss `.*.*`, `(?:a|[^a])*` and the like; and a look at the states every
so many bytes, which a tail of characters of several bytes can step
over every time.

### Characters and bytes

PostgreSQL counts the length of a match in characters; the crate's
automata read bytes of UTF-8 and match whole characters, so every
position they report is a boundary of a character, and from one start a
match longer in bytes is longer in characters. The bounds the crate
gives are in bytes, which is what a caller that copies pieces needs.
Bytes that are not UTF-8 cannot reach a server in UTF-8 as text, nor
can the character U+0000; the crate still walks such bytes without a
panic and keeps its bounds within the string, but they have no answer
of PostgreSQL to give. The forms taken use no class of characters and
no case, so the collation changes no answer; PostgreSQL refuses
regular expressions under a collation that is not deterministic
(`regc_pg_locale.c`), and the caller leaves those to it.

### The replacement

A replacement is parsed once, beside its pattern, into runs of
characters and references to groups, by the rules of
`appendStringInfoRegexpSubstr` in `varlena.c`: `\1` to `\9`, `\&`,
`\\`, and `\` before anything else, or at the end, kept. Over a batch
whose matches are found, a call gives first the length of all the
replaced strings, then writes them one after another into one buffer
of the caller, with the end of each; a buffer too short is an error,
and nothing is written.

### Calls over a batch

A compiled pattern matches many strings in one call: the caller gives
the strings, one scratch area sized for the longest of them, and a slot
of answer for each, which holds the bounds of the match and of the
groups; the replacement then reads those slots. A call per string
would cost little more here, as an automaton needs no setup but its
start state; the batch is the shape of the caller, Tessera's batches of
rows, and keeps the scratch area once a batch. A compiled pattern is
read-only and can serve several threads.

### Errors and memory

Compiling takes memory, for the parser's tree, the expressions and the
automata, within the limits; a pattern past them is refused. A refusal
is an error of one of two kinds, a form not taken or a limit passed,
with a static text and a place in the pattern: where the form lies or a
count is passed, and the pattern's start for the limits of size and of
memory, which measure the whole. A call takes no memory: the walks read
the automata and write the caller's slots, scratch and buffer. Tests
count the allocations of calls under the counting allocator of
`crates/alloc-count`, as `relspill`'s tests do.

### Tests against PostgreSQL

The answers are checked against PostgreSQL in four ways, the first two
with PostgreSQL itself as the oracle:

1. **The corpus.** The tool `tools/pg-regex-check`, on
   `tessera-pgtool`, starts a cluster in UTF-8 with the C locale and
   asks it about small worlds, searched whole rather than sampled, since
   differences in the tree's shape or the division show on short
   strings:
   - two worlds of refusals: every pattern of up to four of 22
     characters, which reach PostgreSQL's lexer one by one, and every
     pattern of up to five of 14 tokens, such as `(?:`, `{1,}`, `{1,2}`
     and `[b-a]`, which make the longer forms whole; for each, whether
     PostgreSQL compiles it and whether it is of the forms. The forms
     are judged by a recognizer of the tool written apart from the
     crate's parser; the tool stops where it calls a form a pattern
     PostgreSQL rejects, and where PostgreSQL finds a pattern too
     complex, which short patterns never are. The crate must refuse each
     one rejected, take each one of the forms, and take no other;
   - the world of answers, the patterns of the tool's generator: one to
     three pieces with every shape of up to two groups that capture,
     with both anchors and none; one or two pieces with one anchor
     alone; two pieces joined by a `|` outside every group; a group that
     captures inside one that does not, with a piece or a second group
     that captures beside it; two groups that capture inside one that
     does not, with a piece beside or between them; and plain parts
     before, between and after two groups. Each is matched
     against every string of up to three characters of `a`, `b`, `é` and
     a newline, for the bounds of the match and of each group;
   - the world of replacements, one or two pieces of `a` and `b` with a
     group, over every string of up to two characters of `a`, `b` and
     `é`, for the strings `regexp_replace` returns for the replacements
     the spec lists, `\0`, `\9` and `\10` among them.

   The bounds come from `regexp_instr`, converted from characters to
   bytes: with its argument of a group 0 for the match, and 1 to the
   pattern's own count of groups for the groups, never more, since for a
   pattern without a group PostgreSQL answers a group 1 with the whole
   match. With 0 PostgreSQL compiles the pattern without its groups,
   which finds the same match by the same `find`. In the forms taken
   every group of a match takes part in it, so a 0 for a group of a
   pattern that matched stops the tool: the forms were misread. The
   answers are written into files of the crate's tests, about five
   megabytes, which Rust tests read with no server, so that they judge
   the crate's mutants. A file writes the empty string as `\-`, so that
   no line ends in a tab. The files are made again when
   `.github/postgres.env` moves, and a job of CI makes them on
   PostgreSQL 18, 19 and master and fails when they differ from the
   files kept. Beside the worlds, the tool keeps a list written by hand
   of patterns that must be refused, `^a|b`, `a|b$` and `^a|b$` among
   them, and of patterns that must be taken, with strings chosen for
   each, whose answers and replaced strings PostgreSQL gives into the
   same files: Q29's pattern over addresses, `^(?:a|b)$`, a `|` outside
   every group, one anchor alone with groups, three groups and more,
   side by side and nested, `^a?(?:ab)?((b*)(b*))$` among them, a
   pattern of ten groups for `\9` and the tenth, `{0}`, `{1}` over a
   group that does not capture, counts near 255 and `{m,}`, the edges of
   brackets, `\t`, `\r` and `\n` against tabs, carriage returns and
   newlines, a group over a plain part alone, `^((a))$`, `a\$`, whose
   `$` is a character, and `a\\$`, whose `$` is an anchor, and the empty
   pattern, which the crate refuses and PostgreSQL takes. The list keeps
   patterns below the limits that must be taken, so that a refusal of
   everything cannot pass. A misreading of the forms that the recognizer
   and the parser share, or a tree past the worlds' bounds, still shows
   there.
2. **The live comparison.** The same tool compares the crate with a
   running server over larger bounds, without a file: patterns of up to
   three groups nested three deep, patterns at each limit, and strings
   with characters of three and four bytes too; in CI on each of the
   three cores, and every night on that night's master with bounds
   larger again and once in a database of a collation other than `C`,
   whose answers must not change. The patterns at the limits are ones
   PostgreSQL compiles; a pattern the crate takes and PostgreSQL finds
   too complex is counted and shown, not failed, as the crate does not
   follow that measure.
3. **The model.** A reference in the tests, written apart from the
   crate's tree, automata and division: it builds PostgreSQL's tree from
   the parsed pattern by code of its own, decides whether a part matches
   a piece by a table of every part and every piece of the string, and
   divides by trying every `m` of every concatenation, PostgreSQL's rule
   written as plainly as it can be. Property tests compare the crate
   with it on patterns and strings drawn past the small world. It
   shares the parser with the crate, which the corpus checks, and is
   itself checked against the corpus first. It lives in the library, in
   a module compiled for its unit tests and under a feature, `model`,
   off by default and outside the public API's snapshot, which the fuzz
   target turns on; under the same, the walks add their steps and the
   words of the bitmap they touch to a count of the call. The model's
   tests, the property tests and the tests of the count are unit tests
   in `src/`, so that a plain `cargo test -p pg-regex`, and the mutants
   it judges, runs them; the model's module is left out of the mutants
   (`exclude_globs`), as an oracle is not the code under test. The tests
   of the corpus use the public API alone, in `tests/`.
4. **Fuzzing.** A fuzz target compiles arbitrary strings and walks the
   taken ones over arbitrary bytes, so that nothing may panic, and
   compares them with the model over short strings of valid UTF-8.

The mutants of a pull request's lines are judged by these tests, the
corpus among them.

### The tool

`tools/pg-regex-check`, not published, has three commands: `corpus`
writes the files of answers, `compare` compares with a running server,
and `count` counts the cycles and instructions of a batch call with the
crate `pmu` over the strings of a column of a Parquet file. It is the
tool of the measurement plan.

### Decisions of the maintainer

- 2026-11-30: ClickBench's Q29 gets a batch `regexp_replace`, with the
  goal of pg_duckdb's speed or better.
- 2026-11-30: the engine is built on the automata of `regex-automata`,
  with the division by PostgreSQL's rule in code of our own; over the
  `regex` crate's groups and over an engine all of our own.
- 2026-11-30: the engine is a crate of its own, compatible with
  PostgreSQL and tested in detail, then connected to Tessera as a batch
  function; the tests put PostgreSQL in the loop as above.
- 2026-12-01: past the threshold, the crate takes the literals before
  the automata, the division in PostgreSQL's order within a budget and
  the walks that stop where every rest matches, made well for every
  pattern rather than for Q29's alone; its dependencies grow by
  `memchr` and `aho-corasick`, through the literal searches of
  `regex-automata`.
- 2026-12-01: the set of the count gains a pattern of candidates every
  few bytes, `[./][a-z]+[0-9]`, whose cost is in the searches rather
  than in the steps.
- 2026-12-01: the third automaton of a concatenation, the right part
  forward, is built last and given up where it does not fit, so that it
  refuses no pattern the others let pass; the memory of building grows
  by a third at most.

## Was and will be

- Was: no engine of regular expressions in the workspace; every
  `regexp_replace` runs the core's function a row. Will be: the crate
  `pg-regex` and its tool; Tessera still runs the core's function until
  `regexp-replace-batch`.
- Was: `regex-automata` and `regex-syntax` in `Cargo.lock` for the
  tests and tools alone. Will be: in a library that ships.

## What we do not do

- No C API and no batch function of Tessera: `regexp-replace-batch`.
- No forms beyond the ones listed, as above; each later one comes with
  its corpus of answers.
- No Kani proofs: the automata are a dependency, and the parser and the
  division are checked by the corpus and the model, which search wider
  than bounded proofs could.
- No publication on crates.io: a decision of its own, as for `relhash`.

## Risks / Trade-offs

- [The tree or the division differs from PostgreSQL's in a case the
  small world misses] → the world of answers takes every shape of tree
  of up to two groups; the model and the live comparison search further;
  `regexp-replace-batch` adds a check in debug builds of every row
  against the core's function.
- [A new release of PostgreSQL changes its answers] → CI compares the
  crate with that night's master every night, and the files are made
  again on each core when `.github/postgres.env` moves; a form whose
  answers differ between the cores is refused.
- [An automaton grows past its bound for a short pattern, as for
  `(?:a|b)*a(?:a|b){20}`, or for the reverse automaton of an unanchored
  `a.{20}b` followed by any bytes] → the bound refuses it, and
  PostgreSQL runs it.
- [A pattern without `^` walks the whole string backwards first] →
  the cost is one more walk; Q29's pattern has `^`.
- [Without `^`, the automaton that finds the leftmost start of a
  pattern with a long count, as `(?:a{100}){100}`, is small, but its
  building keeps sets of states that grow as the square of the count]
  → the bound of memory of the building refuses it, and PostgreSQL
  runs it; with `^` the pattern is taken.
- [The building of an automaton may need far more memory and time than
  the automaton keeps, and a pattern of 32 groups has some 130
  automata at two a concatenation, some 190 at three: measured at two,
  with a bound of building for each, 31 groups before
  `(?:(?:a|b?){30}){30}` compile for two seconds, and one bracket
  expression of thirty members that tells as many bytes apart makes a
  building of 4 MiB take 0.4 s] → the building's bound is shared out
  among the automata and lessened for many classes of bytes, so a
  pattern compiles or is refused in about a tenth of a second at most;
  the price is that a pattern of many groups whose parts are costly to
  build, as 25 groups of `(.+)` joined by `/`, is refused, and
  PostgreSQL runs it.
- [The threshold is tight] → counted: 13.4 cycles a byte for Q29's
  pattern at the first count, 13.46 counted again beside each way, above
  the threshold. The walk's loop is 11 instructions a step, each step
  waiting some 5 cycles for the load of the step before, and the pattern
  walks about 2.2 steps a byte, most of them in the two walks of whole
  pieces by its right parts. The literals before the automata, the
  division in PostgreSQL's order within a budget and the walks that stop
  where every rest matches cut the steps, for every pattern they apply
  to, not for Q29's alone; counted, Q29's pattern takes 0.51 steps a
  byte and 2.77 cycles.
- [Three automata a concatenation take more memory and more building
  than two, and the right part forward can be far larger than the
  right part back] → the third is built last and given up where it
  does not fit, so it refuses no pattern; the memory of building grows
  by a third at most, and compiling, measured, stays within a tenth of
  a second.
- [Compiling allocates through Rust's allocator, which aborts the
  process when memory runs out] → the bound keeps a pattern's memory
  small and compiling is rare; how Tessera calls it is settled in
  `regexp-replace-batch`.
- [A new major version of `regex-automata`] → the snapshot of the
  public API and the corpus show what moved.

## Measurement plan

- What: the cycles and instructions a byte and a string of a batch call,
  match and replacement, with `\1`, over a million values of `Referer`
  of ClickBench's `hits.parquet` that are not empty, as Q29's clause
  leaves them, the first in the file, which the tool reads and the
  repository does not keep, of a set of patterns: Q29's,
  `^https?://([^/]+)`, `[0-9]+` without a literal, `google` without an
  anchor, `wikipedia`, a literal that is rare, several groups,
  `^(https?)://([^/]+)(/[^?]*)`, a tail `.*` without `$`, `http.*`, a
  match from a literal to the end, `google[^?]*`, a literal after `^`
  and further in, `^http.*yandex`, and three built to reach a budget:
  `a.*[@#]`, frequent candidates that fail, `^(.*)a*ba*$`, a division
  whose right part fails from many candidates, and `[./][a-z]+[0-9]`,
  candidates every few bytes whose walks stop at once, a search of the
  literals for every few steps. Before each count, the crate's own
  count of steps a byte over the same strings, which needs no counters.
- How: `cargo build --release -p pg-regex-check`, then `sudo -n
  target/release/pg-regex-check count <hits.parquet>`, as the counters
  of `pmu` need root on macOS; five readings after one to warm up, the
  median, each reading and its cores shown, and the cost of the reads
  of the counters beside; on an idle machine, after the maintainer's
  word (docs/measuring.md); the machine code of the walk's loop read
  for checks of bounds in it.
- Threshold: Q29's pattern at most 10 cycles a byte for the crate's
  call, which leaves the rest of the budget of 12 to the batch
  function's reading of the bytes form and making of its results; and
  no pattern of the set slower than its first count beyond the
  readings' spread, but the three built to reach a budget, which may
  take up to the walks their bound allows, twice their first count at
  most. The first count, 13.4 cycles a byte for Q29's pattern, passed
  it; each of the three ways, tasks 2.12 to 2.14, is a commit with its
  count.

## Open Questions

None. The bounds of the live comparison, which set the time of CI,
were chosen when it first ran, so that it stays well under a minute a
core: the tool's defaults in CI, larger ones every night. Those of the
files were chosen with the tool: about five megabytes.

## Files

Planned; the close names the files as they are.

- `crates/pg-regex/src/`: the public API, the parser of the forms and
  the limits, PostgreSQL's tree, the building of the automata, the
  match and the division, the replacement and the errors; the model,
  with the property tests and the tests of the count of steps, as unit
  tests.
- `crates/pg-regex/tests/`: the files of PostgreSQL's answers and the
  tests that read them, the test of allocations.
- `crates/pg-regex/fuzz/`: the fuzz target.
- `tools/pg-regex-check/`: the tool of the corpus, the comparison and
  the count, with the recognizer and the generator of the forms and the
  list written by hand.
- `.github/workflows/ci.yml`, `fuzz.yml`, `nightly.yml`: the jobs;
  `.cargo/mutants.toml`: the crate among the test packages, its model
  left out.

## Tests

- The refusals and the answers against the files of PostgreSQL's
  answers, in `cargo test -p pg-regex`.
- The model against the crate, by property tests, and the count of
  steps, in the same.
- The allocations of calls, under `--cfg count_allocations`, in a run
  of CI of its own, with a test that shows an allocation is counted.
- The live comparison with PostgreSQL 18, 19 and master in CI, larger
  every night.
- The fuzz target, in the fuzz workflow.
- The mutants of a pull request's lines.
