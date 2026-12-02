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
copy it; `(?:...)` groups without capturing. `^` and `$`, the
**anchors**, tie the match to the start and the end of the string.

PostgreSQL's `regexp_replace` finds the match of a pattern in a string,
divides it among the pattern's groups, and writes a replacement in its
place. The crate `pg-regex` gives PostgreSQL's answers to the same
question, fast and over many strings at once, with no PostgreSQL to run.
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
  [`Regex::find_batch`](../../../crates/pg-regex/src/lib.rs) states.
  The cost: where PostgreSQL's order of trying would be quadratic, its
  work growing as the square of the length, the crate stops it within
  a budget and finishes another way.
- **Free of Tessera and of PostgreSQL.** The crate builds and packs by
  itself, with the two dependencies its contract allows and no unsafe
  code ([contract.md](contract.md)). The cost: what a caller such as
  Tessera needs around it, a cache of compiled patterns or a C API,
  lives in the caller.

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
     v                                  the match: the leftmost
 the pattern's literals, and            start, the longest end
 the automata of regex-automata:             |
 the whole pattern, and the sides            v
 of each concatenation, with the        the division along the tree
 states from which every rest           (the left part's ends, the
 matches                                right part checked from the
     |                                  last; walks that stop where
     v                                  every rest matches)
 compiled pattern                            |
 (read-only, shared by threads)              v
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

The modules follow the picture: `parse.rs` reads the forms, `tree.rs`
builds PostgreSQL's tree, `literals.rs` and `automata.rs` build what a
call searches with, `search.rs` finds the match and divides it,
`replace.rs` writes the replacement, and `lib.rs` is the API over them.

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
- **Class escapes and class names** such as `\d` and `[[:alpha:]]`.
  They depend on the classes of characters of the **locale**, a
  database's rules for classifying characters.
- **Constraints** such as `\y`, which match no character but look at
  the neighbours.
- **`^` and `$` inside a pattern, flags, embedded options and
  directors.** Flags are the letters of `regexp_replace`'s fourth
  argument, such as `i` or `g`. Options and directors, such as `***=`,
  change how the rest of the pattern is read. All of them are rare, and
  each is a rule of its own.
- **Anchors beside a `|` outside a group.** PostgreSQL splits a pattern
  at `|` first, so `^a|b` is `^a` or `b`, and matches `b` in `/b`.

## Limits

A pattern of the forms is still refused past the limits that
[`Regex::new`](../../../crates/pg-regex/src/lib.rs) lists: of its
characters, of the depth of its parentheses, of its groups, of its size
once its counts are written out, of the memory of its automata and of
their building, and of the nondeterministic automata they are built
from. A refusal for a limit is an error of its own kind, apart from a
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
  backward passes it.
- **Building.** The building of an automaton can take far more memory
  than the automaton keeps, as it keeps for each state a set of
  positions of the pattern. A second bound shares that memory out among
  the automata equally. It gives less to an automaton with many classes
  of bytes, as its building walks every state's set once a class.
  Measured in a build that optimizes, the costliest patterns tried
  compile or are refused in about a tenth of a second. The price: a
  pattern of many groups whose parts are costly to build, as 25 groups
  of `(.+)` joined by `/`, is refused, and PostgreSQL runs it.
- **Depth.** The parser recurses once a level of parentheses. The tree
  (see "PostgreSQL's tree") grows by two concatenations and a capture
  node at most for each group that captures, and deeper for groups
  inside groups. The compiler of `regex-automata` recurses once a level
  of its expression. The limits of parentheses and of groups bound all
  three, and the tests check them with groups side by side as well as
  nested.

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
  `Regex::new` builds two or three more for each concatenation. So 25
  groups of `(.+)` joined by `/`, which `Regex::new` refuses, are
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
crate, which takes the anchors apart, drops both and divides every
match the same.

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
what the crate promises for them. The forms taken use no class that
depends on the locale and no folding of case. So the **collation**, a
database's rules for comparing and classifying text, changes no answer.
PostgreSQL refuses regular expressions under a collation that is not
deterministic, one that may call different strings equal
(`regc_pg_locale.c`), and the caller leaves those to it.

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
two passes over the words a concatenation. The crate keeps a count of
that work in its tests and under the feature `model` (see "Tests against
PostgreSQL"). The tests hold calls to the bound exactly in small cases,
and over drawn patterns and batches in a property test.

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
the caller gave. `Regex::find_batch` checks the room of the scratch
area and of the slots before its first walk, and `Replacement::write`
takes the length of its strings before it copies a byte. So a call
without room for its answer stops before it writes anything, and a
caller never reads half an answer; the
[`CallError`](../../../crates/pg-regex/src/search.rs) it returns says
which room was short.

## Tests against PostgreSQL

The answers are checked against PostgreSQL in four ways. The first two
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
     of the forms by its reading, and take no other;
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
   - a list written by hand. It holds patterns that must be refused,
     such as `^a|b`, and patterns that must be taken, with strings
     chosen for each. Among them are query 29's pattern over addresses,
     three groups and more side by side and nested, counts near the
     limit, the edges of brackets, divisions past their budget, and
     settled states after characters of two to four bytes, and
     patterns taken for a test alone, as `^https?://(www\.)?([^/]+)/`.
     Its patterns are compiled both ways where taken. As its patterns
     must be taken, a crate that refuses everything cannot pass.

   The bounds come from `regexp_instr`, converted from characters to
   bytes. The answers are written into files of the crate's tests,
   under seven megabytes, which Rust tests read with no server. So they
   also judge the crate's **mutants**, copies of the code with one
   change each, which the tests must catch. A job of CI makes the files
   again on PostgreSQL 18, 19 and master and fails when they differ
   from the files kept.
2. **The live comparison.** The same tool compares the crate with a
   running server over larger bounds, without a file. It draws patterns
   of up to three groups nested three deep and strings with characters
   of one to four bytes, and adds patterns at the limits of the counts,
   of the size and of the building, and the patterns of the list written
   by hand that must be taken. It runs in CI on PostgreSQL 18, 19 and
   master. Every night it runs on that night's master with larger
   bounds, and once more with CI's bounds in a database of a collation
   other than `C`, whose answers must not change. A drawn pattern that
   the crate takes and PostgreSQL finds too complex is counted, not
   failed; a pattern at a limit, or one of the list that must be taken,
   must compile in both.
3. **The model.** It is a reference in the tests, written apart from
   the crate's tree, automata and division. It builds PostgreSQL's tree
   from the parsed pattern by code of its own. It decides whether a
   part matches a piece by a table of every part and every piece. It
   divides by trying every `m` of every concatenation: PostgreSQL's rule
   written as plainly as it can be. For a pattern compiled without its
   groups it decides a test and gives the match's bounds by the same
   table, from the parsed pattern read so. It shares only the parser
   with the crate, as the contract's rule "A reference apart from the
   engine" asks, and is itself checked against the corpus. Property
   tests compare the crate with it on patterns and strings drawn past
   the small worlds, long strings over few letters among them, where
   the divisions run past their budget. It is compiled for the unit
   tests and under the feature `model`, off by default and outside the
   public API, which the fuzz target turns on. The mutants leave it out,
   as an oracle is not the code under test.
4. **Fuzzing.** A fuzz target compiles any text as a pattern, both
   ways, and walks the patterns taken over any bytes, so that nothing
   may panic. It compares them with the model over short strings of
   valid UTF-8.

## The tool

`tools/pg-regex-check`, not published, has three commands. `corpus`
writes the files of answers. `compare` compares the crate with a running
server. `count` counts the cycles and instructions a byte of a batch
call, over the strings of a column of a Parquet file or of a file of
lines. It reads the processor's counters with the crate `pmu`. With
`--filter` it compiles the patterns without their groups and counts the
match alone. Every count of calls is also split by the match: the
strings are divided by the answer of `find_batch` first, then each part
is counted apart, which bounds from above what a call that answers only
whether a string matches could save. Built with its feature
`steps`, the tool's `count --steps` gives the crate's own count of steps
instead, which needs no counters. That build refuses to count cycles, as
counting steps costs time.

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

## What we decided not to do

- **Flags, quantifiers that prefer the shortest, back references,
  classes of the locale.** Left to PostgreSQL; each later form comes
  with its corpus of answers.
- **Other functions of PostgreSQL that need more than the first
  match**, such as `regexp_count`, `regexp_matches` and
  `regexp_split_to_table`, and the forms with a start. The crate gives
  the first match, its groups and the replacement of `regexp_replace`;
  `~`, `regexp_like`, `regexp_match` and `substring` by a pattern read
  them, compiled with or without the groups as PostgreSQL compiles
  them.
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
- **`crates/pg-regex/src/lib.rs`**: the public API, Regex, and the
  crate's documentation.
- **`crates/pg-regex/src/parse.rs`**: the parser of the forms, its
  reading without groups, and the limits of counts and of size.
- **`crates/pg-regex/src/tree.rs`**: PostgreSQL's tree.
- **`crates/pg-regex/src/literals.rs`**: the literals and their
  searches.
- **`crates/pg-regex/src/automata.rs`**: the building of the automata
  within the bounds of memory and of building, the settled states and
  the walks.
- **`crates/pg-regex/src/search.rs`**: the match, the division, Captures
  and CallError.
- **`crates/pg-regex/src/replace.rs`**: Replacement.
- **`crates/pg-regex/src/error.rs`**: Refusal.
- **`crates/pg-regex/src/model.rs`**: the model, of a match and of a
  test.
- **`crates/pg-regex/src/count.rs`**: the count of a call's work and its
  bound.
- **`crates/pg-regex/src/properties.rs`**: the property tests.
- **`crates/pg-regex/src/tests.rs`**: the unit tests of the parser, the
  tree and the limits.
- **`crates/pg-regex/tests/corpus.rs`** and
  **`crates/pg-regex/tests/corpus/`**: PostgreSQL's answers and the
  tests that read them.
- **`crates/pg-regex/tests/support/corpus.rs`**: the reader of the files
  of answers, shared by the model's tests and the tests of the corpus.
- **`crates/pg-regex/tests/alloc.rs`**: the test of allocations.
- **`crates/pg-regex/fuzz/`**: the fuzz target.
- **`tools/pg-regex-check/`**: the tool of the corpus, the comparison
  and the count, with the recognizer of the forms, the generator of the
  worlds and the list written by hand.
- **`.github/workflows/ci.yml`**, **`.github/workflows/fuzz.yml`** and
  **`.github/workflows/nightly.yml`**: the jobs of the crate alone, of
  each PostgreSQL version, of fuzzing and of the nights.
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
  refusals, the worlds of answers, of tests and of replacements, and
  the list written by hand, each pattern compiled both ways where
  taken, and the patterns refused by one way alone for a limit
  bounded.
- **`crates/pg-regex/src/model.rs`**: the model against the files of
  answers, of replacements and of the list written by hand, of a match
  and of a test.
- **`crates/pg-regex/src/properties.rs`**: the crate against the model
  over drawn patterns and strings, of a match and of a test, a batch
  against each string alone within the bound of work, calls refused for
  their room, and the compiled values shared by threads, and a refusal
  and an answer that own no memory, checked by the compiler.
- **`crates/pg-regex/src/count.rs`**: the work of calls against its
  bound, exactly for small cases: patterns slow for backtracking,
  batches of empty strings, a long string among short ones, divisions
  past their budget, settled states, and replacements.
- **`crates/pg-regex/src/tests.rs`**: the forms taken, the forms
  refused and their places, both ways, the limits and where the two
  ways part, the time of compiling the
  largest set of literals, and PostgreSQL's tree.
- The tests beside the modules: in `automata.rs`, the time of finding
  the settled states, in the release build, and a walker refused for
  its memory; in `literals.rs`, the literals taken; in `search.rs`, the
  stops where every rest matches, the starts from the literals, the
  check dropped after sixteen strings, the slots written again, the
  candidates down the words, and the automata built; in `replace.rs`,
  the replacement.
- **`crates/pg-regex/tests/alloc.rs`**: no allocation in a call, under
  `--cfg count_allocations`, with a pattern compiled either way.
- **`crates/pg-regex/fuzz/`**: any text and any bytes, in the fuzz
  workflow.
- **`tools/pg-regex-check/`**: the tool's own tests, which
  `make rust-check` runs, with its feature `steps` too. One of them
  checks the list written by hand: every pattern to take is of the
  forms, and no pattern to refuse is.
- CI's job of the crate alone: its tests, the allocations, Clippy over
  the crate with its feature `model`, its documentation with every
  warning an error and its examples, its direct dependencies, a dry run
  of publishing, the tests of the packed crate, and its public API
  against its snapshot. CI's job of each PostgreSQL version: the files
  of answers made again and compared with the files kept, and the live
  comparison, larger every night.
- The mutants of the crate's changed lines, judged by these tests.
