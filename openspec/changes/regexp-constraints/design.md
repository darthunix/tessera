## Context

The capability regexp-functions computes the filters, `regexp_match`,
its subscript, `substring` and `regexp_replace` with the crate
`pg-regex`, with regard to case and without it, with the classes of
every deterministic collation
([its design](../../specs/regexp-functions/design.md)). Why this change
is needed is in [proposal.md](proposal.md). The pieces it builds on:

- **The parser's anchors** (`crates/pg-regex/src/parse.rs`). A `^` as
  the first character of the whole pattern sets the flag `start` of
  the parsed pattern, and a `$` as its last character outside every
  group the flag `end`; neither is a node of the pattern. Every other
  `^` or `$` is refused, with the reasons "an anchor inside the
  pattern", "^ with a | outside a group", "$ with a | outside a group"
  and "an anchor around nothing". A `\` before a letter other than
  `n`, `r`, `t` and the class escapes is "an escape the forms leave
  out", which refuses `\A`, `\Z`, `\y`, `\Y`, `\m` and `\M`; `[[:<:]]`
  is "a member the forms leave out".
- **The fast paths of an anchored pattern** (`search.rs`). With
  `start`, the match starts at 0, no walk looks for its start, a search
  from a place past 0 has no match, and a pattern with a literal every
  match holds first compares the common start of its literals at the
  string's start. With `end`, the walk back starts from the string's
  end over the pattern alone, with no tail of any bytes, and no
  literal is searched. With both and a concatenation on top of the
  tree, the division of the whole string checks the match.
- **The automata** (`automata.rs`). Each `Walker` holds a dense
  automaton of `regex-automata`, built from the expressions of
  `regex-syntax` that `hir` makes of the parsed pattern, and one start
  state, as "the expressions look at no neighbour, so one start state
  serves every position". A walk over `hay[begin..end]` starts there
  and, at `end`, feeds the end of the input (`next_eoi_state`), as a
  match is seen a byte late. The walk back is the mirror. A walker of
  the last end keeps the **settled** states, from which every rest of
  valid UTF-8 matches, so that its walk stops early.
- **The walks** receive the whole string and the bounds of their piece
  already: the walk back for the leftmost start, from the string's end
  down to the place of the search; the walks from the literals' possible
  starts; the walk of the whole pattern to its last end; the three walks
  of a division, the left side forward, the right side back and the
  right side forward; and their uses by every match and by the first
  match from a start.

**How the core reads a constraint.** The text below is the same at the
pinned revisions of master, 19 and 18 but for names
(`src/backend/regex/`, at master `31878ccc`):

- In an advanced expression `^` and `$` are anchors anywhere, also
  after `|` or `(` (`regc_lex.c` 564-568). `\A` and `\Z` are the start
  and the end of the string (629-631, 720-722). `\m` and `[[:<:]]` are
  the start of a word, `\M` and `[[:>:]]` its end (659-664, 539-551),
  `\y` a bound of a word and `\Y` a place that is no bound (712-719).
  `[[:<:]]` and `[[:>:]]` are read only as a whole bracket expression;
  inside a larger one, `[:<:]` is an unknown class, "invalid character
  class". `\b` is a backspace (632-634), and `\z` an error, "invalid
  escape \ sequence" (761-767).
- A constraint makes arcs of the automaton and no node of the tree
  (`regcomp.c` `parseqatom`, 871-955), so it is zero-width and changes
  no rule of preference. A quantifier right after it is an error,
  "quantifier operand invalid" (958-963): `^*`, `\A*`, `[[:<:]]*`. A
  group that holds one may be quantified, as `(?:^a)*`. `a^b` compiles
  and matches nothing.
- `^` is the arc of `BOL` and `\A` the arcs of `BOL` and `BOS`; `$` and
  `\Z` likewise at the end (873-898). The SQL functions pass no
  `REG_NOTBOL` or `REG_NOTEOL`, so without the flags `n` and `w` `^` is
  `\A` and `$` is `\Z`. Under `n` or `w` (`REG_NLANCH`) `^` and `$` also
  match beside a newline; `\A` and `\Z` never do.
- A word's characters are the class `alnum` of the call's collation and
  `_` (`wordchrs`, 1994-2021; `regc_wc_isword` in `regc_pg_locale.c`
  96-103). Under the C character type `alnum` is the ASCII letters and
  digits (86-94); under the builtin provider, ICU and libc for a
  language it holds letters and digits beyond ASCII. Without regard to
  case the class does not change. The start and the end of the string
  count as no character of a word: `\y` never matches the empty string,
  and `\Y` does.
- A walk of the core's automaton over a piece starts with the character
  before the piece, or the start of the string, and reads one character
  past a piece that ends inside the string (`rege_dfa.c` `longest`:
  `realstop = (stop == v->stop) ? stop : stop + 1`). So every constraint
  of a part, in the search and in every division, sees its true
  neighbours in the string.
- `regexp_replace` with `g`, a start or a count passes the whole string
  and the place of the search, with no flag of execution (`varlena.c`
  3384-3397); after a match the next search begins at its end,
  `search_start = data_pos`, and one character further only after an
  empty match (3475-3477). `regexp_count`, `regexp_instr` and
  `regexp_substr` pass their start the same way. So `^` never matches in
  a search past the first, a bound reads the character before the place
  of a search, and, by that code, an empty match right after a match
  that is not empty is a match, as `$` after the last `,` of `a,b,`. The
  core's own regression output shows `^` and `$` with `g`:
  `regexp_replace('AAA', '^|$', 'Z', 'g')` is `ZAAAZ` (`strings.out`,
  the statement at line 763, its answer at 766).

**What `regex-automata` gives.** `regex-syntax` 0.8.11 has assertions,
`Look`, that a caller puts into an expression by `Hir::look`: `Start`
and `End`, of the whole input; `WordAscii`, a bound of a word, the byte
before and the byte after of which one is a byte of a word, and
`WordAsciiNegate`; `WordStartAscii`, no byte of a word before and one
after, and `WordEndAscii`, its mirror; the bytes of a word are
`[0-9A-Za-z_]`, and a missing byte is none. A dense automaton of
`regex-automata` 0.4.18 takes them all:

- a look behind is in the start state, which
  `start::Config::look_behind` chooses by the byte before the walk, or
  none at the input's start; `Start` holds only with none
  (`util/start.rs` 141-147, `util/determinize/mod.rs` 605-608). The
  start states differ only by the looks the nondeterministic automaton
  reaches from its start before any byte (`look_set_prefix_any` of the
  automaton): one whose matches begin with no look gives one state for
  every byte (`dfa/determinize.rs` 402-420);
- a look ahead is in the match seen a byte late: the state after the
  byte past a piece says whether a match ended before it, as
  `regex-automata`'s own search does with the byte past its span
  (`dfa/search.rs` 584-610), and `End` holds only on the end of the
  input;
- an automaton built reversed reverses each look, `Start` to `End` and
  the start of a word to its end, and its start state takes the byte
  after the piece (`nfa/thompson/compiler.rs` 1670-1675, `start.rs`
  149-157);
- the bounds of a word beyond ASCII, `WordUnicode` and its kin, are
  refused by a dense automaton unless it quits on every byte from 0x80
  to 0xFF (the refusal `dfa/dense.rs` 5107-5113, its test
  `dfa/determinize.rs` 216-220), and a quit byte is a move of every
  state, anywhere in the input (`dfa/determinize.rs` 531-538); they
  mean Unicode's `\w`, not a collation's. No setting takes a caller's
  characters of a word;
- a look of a word splits the bytes into the nine runs of word and
  other bytes, before the pattern's own classes, and marks the states
  entered by a byte of a word, which can double the states
  (`util/look.rs` 837-897, `util/determinize/mod.rs` 340-343); probe
  P2 found at most 1.5 times the states of an automaton, and about
  twice the memory where a bound splits the classes of bytes.

## Goals / Non-Goals

**Goals:**

- PostgreSQL's answers, computed by the crate, for patterns with `^`
  and `$` anywhere, `\A` and `\Z`, and with the bounds of a word, under
  every deterministic collation, in every call the capability computes,
  with its rules: the first rows to the core, the cache's bound, no
  memory in a call over a word, the budget of a call. A string the
  crate cannot answer exactly, one that holds a character past ASCII
  where the pattern's bounds read an `alnum` that holds characters past
  ASCII or is given over ASCII alone, is given up where its search
  would walk it, and the core's function computes its row.
- The calls of the first match of the crate and of the C API say which
  strings they gave up, as the calls of every match do, tested by Kani
  and by Miri.
- Every walk of the crate given the true neighbours of its piece, so
  that a constraint anywhere in a part answers as in the core's engine.
- No change for a pattern the crate takes today: the same parsed
  pattern, the same automata, the same loops of the walks, counted by
  the measurement plan.

**Non-Goals:**

- The flags `n`, `p` and `w`, which change `^`, `$`, `.` and a bracket
  expression with `^` beside a newline: left to the core's function, as
  today (see "What we do not do").
- A bound read exactly beside a character past ASCII under a collation
  of Unicode's classes: the strings that hold one are given up
  (decision 4).
- The constraints that look ahead and behind, `(?=...)` and their kin:
  the roadmap's entry `regexp-lookaround`.

## The whole

```
 the step of a filter, a match or a replacement (kernels/regexp.c)
   │  the flags, the collation, the key, the core's first rows:
   │  as today
   ├─ the entry compiles: the classes its pattern names, by a scan of
   │  its bytes; for a bound of a word (\y \Y \m \M [[:<:]] [[:>:]])
   │  alnum over ASCII alone, a probe of 127 characters, unless the
   │  pattern reads alnum whole, as \w does
   │  tess_regex_compile(_filter)(..., flags, &facts), facts saying
   │  which classes are given over ASCII alone
   └─ for each word, within the budget of a call: as today, and the
      rows the crate gave up, in their mask, to the core's function,
      a row at a time, counted

 the crate, once a pattern
   the parser
     ^ $ \A \Z      a node of an anchor anywhere; the first and the
                    last of today's places still the flags start and
                    end, the same parsed pattern as today
     \y \Y \m \M    a node of a bound, where alnum among ASCII's
     [[:<:]] [[:>:]]   characters is the letters and digits; else
                    refused, so the caller leaves it to PostgreSQL
     ^* \y+         refused, PostgreSQL's errors; (?:^a)* taken
     │
     ▼
   the tree, the literals: as today, a constraint a zero-width part
     │
     ▼
   the automata: an anchor or a bound a Look of regex-syntax
     (Start, End, WordAscii, WordAsciiNegate, WordStartAscii,
     WordEndAscii); a walker that looks behind keeps its start
     states, one that looks ahead says so, and the settled states
     ask a match before every next character
     │
     ▼
   each string of a call
     the steps that read no bound, as today: the count to a start,
     the comparison at the start, the literals; no literal, no match
     a pattern whose bounds read words past ASCII: then a check for
     a byte past ASCII, the string given up where one is
     each walk over hay[begin..end]
       start state by hay[begin - 1], none at 0
       its end by hay[end], or the end of the input at the string's
       end; backward the mirror
     a walker that looks at no neighbour: the walk of today
     the walk back marks a start at a bound of characters alone,
     for a pattern with \Y
```

## Decisions

### 1. The forms taken

Taken by every reading, `Regex::new` among them, as the anchors read no
fact of a collation:

- `^` and `\A`, the start of the string, and `$` and `\Z`, its end,
  anywhere a part may stand: beside a `|` outside every group, as
  `^\s+|\s+$`; inside a group, as `(^|/)x` and `x(,|$)`; alone and
  around nothing, as `^`, `$` and `^$`; one after another, as `^^a`;
  and where they can never match, as `a^b`, which matches nothing in
  both engines.

Taken by `Regex::with_options` where the class `alnum` its `Classes`
give, whole or over ASCII alone, holds among the characters of ASCII
the letters and digits and no other (decision 4):

- `\y`, `\Y`, `\m`, `\M`, and `[[:<:]]` and `[[:>:]]` as a whole
  bracket expression of seven characters.

Taken where the forms take any other group that does not capture, as
the maintainer chose on 2026-12-09:

- a quantified part that holds a constraint, as `(?:^a)*` or
  `(?:\y)?`, and `(^)+` read without its groups, as for a filter,
  which is `(?:^)+`. PostgreSQL takes them, its own regression output
  among the proofs: `'a' ~ '($|^)*'` and `'a' ~ '(^)+^'` are true
  (`src/test/regress/expected/regex.out` 360 and 367 at master
  `31878ccc`), and P1 found the answers of `(?:^a)*b`, `(^)+x` and
  `(?:\y)?a` as expected on the three cores. They need checks, not
  code: the parser takes them where it takes any quantified group
  that does not capture, as a constraint is a part like any other;
  `regex-syntax` clamps to at most one a repetition of a part that
  matches nothing but the empty piece (`hir/mod.rs` 378-384), as
  `(?:\y)*`, which is the same language; the tree holds them in a plain
  part; and the model's relations repeat a zero-width part as any
  other. The recognizer, the generators, the world of constraints, the
  live comparison and the crosscheck draw them.

Refused, so that the caller leaves the pattern to PostgreSQL:

- a quantifier right after a constraint, as `^*`, `\y+` and `$?`, which
  PostgreSQL rejects for its syntax;
- `(^)+` with its groups, a quantified group that captures, which the
  crate's tree cannot divide, as for any such group;
- `[[:<:]]` inside a larger bracket expression, as `[[:<:]a]`, which
  PostgreSQL rejects; a constraint's escape inside a bracket
  expression, as `[\A]` or `[\y]`, which PostgreSQL rejects too,
  "invalid escape \ sequence", as a bracket expression takes the
  escapes of a character and of a class alone (`regc_lex.c` 333-351 at
  master `31878ccc`), and which the crate's reading of a bracket
  expression keeps refusing; `\b`, a backspace there, and `\B`, a
  backslash, stay refused as escapes the forms leave out; `\z`,
  PostgreSQL's error, too;
- a bound of a word compiled with no `alnum` given, as by `Regex::new`
  and `Regex::new_without_groups`, or with an `alnum` whose characters
  of ASCII are not the letters and digits.

The reasons "an anchor inside the pattern", "^ with a | outside a
group", "$ with a | outside a group" and "an anchor around nothing"
leave the crate; "a quantifier after a constraint", "a bound of a word
whose characters are not given" and "a bound of a word whose
characters of ASCII are not the letters and digits" come, each a
`RefusalKind::Form` at the byte of its form, the `\` or the `[` of a
bound and the quantifier of the first.

### 2. Constraints in the automata: assertions of regex-syntax

The parsed pattern gains a node of a constraint, one of six: the start
and the end of the string, a bound of a word, no bound, the start of a
word and its end. It matches the empty piece, captures nothing, counts
one in the size and the measure, as written, and holds no memory. `hir`
makes it `Look::Start`, `Look::End`, `Look::WordAscii`,
`Look::WordAsciiNegate`, `Look::WordStartAscii` and
`Look::WordEndAscii`. The bytes of a word of `regex-automata` are
exactly the characters of a word of PostgreSQL under the C character
type, and every byte of a character beyond ASCII is no byte of a word,
as such a character is no character of a word there; so a bound read on
bytes is the core's bound read on characters, but for `\Y` inside a
character (decision 3).

The flags `start` and `end` stay, for the patterns that have them
today: the parser reads every anchor as a node, and then takes the
first part of a concatenation on top of the pattern for the flag
`start` where it is the start of the string and what is left is not
empty, and then the last part for the flag `end` where it is the end of
the string and what is left is not empty. That is exactly where the
parser of today sets them, `^` or `\A` first and `$` or `\Z` last with
no `|` outside a group around a pattern that is not empty, so a pattern
the crate takes today parses into the same pattern and the same flags,
and builds the same automata, with no assertion in them. The fast paths
of today keep their patterns and gain `\Aabc\Z`, which is `^abc$`.
Every other anchor stays a node, in the automata as an assertion. A
pattern with a flag may still hold such nodes and keeps the fast paths
of its flag: `^^a` is `start` and a node `^` before `a`; `a$$` a node
`$` after `a` and `end`; `(^|/)x$` a group of a node `^` or `/`, `x`
and `end`; and `^$`, by the order above, `start` and a node `$`, as
`end` would leave nothing. Each fast path stays right with nodes
inside: the walk from 0 starts with no byte before it, and the walk
back from the end with none after it, so the nodes see their true
neighbours, decision 3. `^a|b` keeps no flag, a node `^` in its first
branch; `(^a)` none, its top a group. A unit test holds the parsed
pattern and the flags of these six. The model reads the flags from the
parsed pattern it shares with the crate, so a wrong flag would be
wrong in both: the corpus and the list written by hand, PostgreSQL's
own answers, are the only checks of the flags.

Refused:

- **Every anchor as an assertion, the flags dropped.** The literal
  start compared at the string's start, the search with no walk for the
  start, the one match of `^` and the walk back from the end with no
  tail would go, and the automata of every anchored pattern of today
  would change; the costliest case of the family, query 29's key, is
  one.
- **The flags derived from the expression's properties**, as
  `look_set_prefix` of `regex-syntax` says a pattern is anchored. It
  would also tie `^a|^b` and `(^a)`, but strip an assertion out of an
  expression the parser built, where the flags of today come from the
  parsed pattern; no query asks `^a|^b`.
- **An engine of constraints of the crate's own**, as a pattern split
  at a `|` on top into branches each with its flags, searched apart.
  It takes `^\s+|\s+$` alone, not `(^|/)x` or `x(,|$)`, and the
  leftmost and longest of several searches is a rule of its own to
  keep.

### 3. The walks given their neighbours

A walker learns, when it is built, whether it looks behind and whether
it looks ahead, each by a test that is exact or wider, never narrower,
as a walker taken for one that looks at nothing feeds the end of the
input where the byte beside it decides.

- **Behind**: it asks its automaton for the start states of no byte, of
  a byte of a word and of another byte, the three its assertions can
  tell apart, and looks behind where they differ. That is exact:
  `regex-automata` builds them apart by the looks its nondeterministic
  automaton reaches from its start before any byte
  (`nfa/thompson/nfa.rs` 1318-1339, `dfa/determinize.rs` 395-420), the
  looks behind an empty part among them, as `^` in `x*^a`, and gives
  equal states one id. So `photo\y` and `x(,|$)`, whose matches begin
  with no look, keep the one start of today, with no walk of the
  expression.
- **Ahead**: it looks ahead where its expression holds `End` or a bound
  anywhere, `properties().look_set()` of `regex-syntax`; a walker read
  backward, where it holds `Start` or a bound, as its automaton
  reverses them. That is wider than exact, and safe: where no look is
  pending at the end of a piece, the byte after it gives the match the
  end of the input gives. Refused: `look_set_suffix_any`, the looks a
  match can end with as `regex-syntax` counts them. It stops at the
  first part from the end whose longest match is not empty, also where
  that part can match the empty piece, so it misses `\y` in `a\yb?`,
  `$` in `x$a*` and `\y` in `x*\y\w+` read backward, and the walker
  would then take `ab\y` over the piece of `ab` in `abx`, whose `x`
  denies the bound. Refused too: the exact test over the built
  automaton, a state whose match after some byte differs from its match
  at the end of the input, more code for what the wider test costs, a
  load and a branch at the end of a walk of a pattern with a
  constraint, as `\yphoto`, which so no longer ends its walks as today.

Then each walk over `hay[begin..end]`, in the search of a pattern that
holds a constraint:

- **starts** in the start state of the byte `hay[begin - 1]`, or of
  none where `begin` is 0, where the walker looks behind. The walker
  keeps the three start states, found once when it is built, so a walk
  takes one of them by a test of the byte, with no call;
- **ends**, where the walker looks ahead and `end` lies inside the
  string, by the state after the byte `hay[end]`, a match there being a
  match that ends at `end`; at the string's end by the end of the input,
  as today. It is the walk's one step at its end, as the end of the
  input is;
- backward, the mirror: the start state of `hay[end]`, none at the
  string's end, and at `begin` the byte `hay[begin - 1]`, or the end of
  the input at 0.

A walker that looks at no neighbour keeps its one start state and the
end of the input: a test of a field the walker holds before and after
each walk, outside its loop over the bytes. The shape of the code, as
the maintainer decided on 2026-12-09 after probe P3: the choice of the
start state and the step on the byte after the piece stay inline in each
walk. Read by P3's disassembly against the base, every loop over the
bytes stays the base's but the walk within a count of a division
(`divide::<u64>`), which gains one load from the stack (19, 28 and 32
instructions to 20, 29 and 33); the walk back to the leftmost start
gains 5 instructions before and 3 after, a division's walks 4 and 4
forward and 3 and 3 backward, and the functions grow by 7 to 23 per
cent. Task 2.2's counts of the controls decide, by the thresholds of the
measurement plan; past one, task 2.2 makes, with no new stop, a copy of
the search for the walkers that look, chosen once a call, so that the
walks of a pattern that looks at nothing are the base's. The walks keep
their interfaces, as each already receives the whole string and the
bounds of its piece; the search, the division, every match and the first
match from a start call them as today. So every walk takes its
neighbours: the walk back to the leftmost start, whose end at the place
of a search reads the byte before that place; the walks from the
possible starts of the literals; the walk of the whole pattern to the
last end and the check of a match tied by both anchors; the left side
forward, the right side back and the right side forward of each
division, the third automata among them.

**The copy of the search.** The first count of the controls passed the
threshold of instructions: `regexp_substring_host` took 2.7 per cent
more and `regexp_match_piece` 2.2 per cent more. So task 2.2 made the
copy. The search is generic over whether its pattern holds a
constraint, `LOOKS`, from a call down to each walk. A pattern holds
one where its expression holds an assertion, which the engine notes
when it is built. Each call chooses once, before anything else it
does: `find_batch`, `find_batch_from` and `Matches::next_match` test
the engine's note, and the search of a pattern that holds a constraint
is a call out of line, on a path marked cold. The walks of the other
copy test no field of the walker: they start in its first start state
and end on the end of the input, as before this change. The walker
keeps three start states, not four, so that the compiler lays them
after the automaton and the first lies where the one start state lay.
Read by the disassembly against the base, every function of the copy
for a pattern without a constraint is the base's, instruction for
instruction: the search of a batch that the budget covers, the
searches apart, the divisions and the walk back to the leftmost start.
What the choice adds is a test of the note at the start of each call,
and a few moves the compiler places otherwise in those three calls.

**The settled states.** A state is settled where every rest of valid
UTF-8 matches from it, so that a walk to the last end, or to the end of
a piece, may stop there. Today: the end of the input matches from it,
and every character, read byte by byte, leads to a settled state. A
walker that looks ahead adds a third condition: the state after the
first byte of every character is a state of match, so that a match ends
there whatever character follows, also at the end of a piece inside the
string. Without a look ahead the third follows from the first, so the
settled states of today do not change. The states searched are those
reached from every start state the walker keeps.

**The starts at a bound of characters.** The walk back for the leftmost
start reads the pattern followed by any bytes, so that its tail adds no
class of bytes; it marks every place where a match starts. Today a match
that is not empty starts at a bound of characters, and an empty match
seen inside a character means one at 0 too, further left. With
constraints the second no longer holds, and `\Y` alone of the forms can
match inside a character: between two bytes of `é` neither is a byte of
a word. So for a pattern that holds `\Y`, the walk back takes a start
only where the byte there begins a character, or at the string's end,
in the search of the first match and in the marks of every match; the
other patterns keep the closure of today. A start inside a character can
only be of an empty match, as every other part reads whole characters,
and the divisions take a place among the ends of their left side, which
lie at bounds of characters.

**The literals.** `regex-syntax` reads an assertion as the empty literal
(`hir/literal.rs` 175), so the literals a match begins with pass
through a constraint: `\yphoto\y` begins with `photo`, `(^|/)x` with
`x` or `/x`. A literal is a necessary place, and the walk from it checks
the constraint by its neighbours. A run every match holds passes
through a constraint too, which holds no character. With `start`, the
common start compared at the string's start is as today.

Refused:

- **The walk's start state asked of `regex-automata` at each walk**, by
  `Automaton::start_state`: a call, a classification and a check of an
  error a walk, where the walker can keep the three states.
- **A tail of any characters in place of any bytes** for the walk back
  of a pattern with `\Y`, so that no start is seen inside a character:
  more classes of bytes in that automaton, where one test of a byte at
  a mark does.
- **The next byte fed at the end of every walk**, also of a walker that
  looks at nothing, so that no walker keeps a field of what it looks
  at: a load and a branch a walk for every pattern of today, for an
  answer the end of the input already gives it.
- **Three other shapes of the code**, read by P3: the tests as first
  written, which put two loads from the stack in the loop of the walk
  within of a division and 6 or 7 instructions before a walk; the code
  of the neighbours out of line, which changed the form of every loop
  over the bytes (`uxtw`); and the start state chosen by an index
  returned out of line, which kept that change, as the state of 32 bits
  passed out of line to the step at the end.

### 4. The bounds of a word: read on ASCII, the rest given up

PostgreSQL's characters of a word are the collation's class `alnum`
and `_`. A dense automaton of `regex-automata` knows only bytes of a
word, ASCII's, and refuses Unicode's bounds unless it quits on every
byte past ASCII anywhere in the input; no setting takes a caller's set.
So a bound read on bytes is exact where every character beside it is
of ASCII, and where the collation's words hold no character past ASCII.
The maintainer chose on 2026-12-09 the way (W2): the bounds are taken
under every collation, a string the crate cannot read exactly is given
up and the core's function computes it, and the calls of the first
match say which strings they gave up, an extension of the interface
made in this change. The ways he did not take: (W1), the bounds under
the C character type alone; (W3), every collation exactly, by an
automaton of the crate's own that removes each bound into the classes
beside it, as PostgreSQL's compiler does (`pullback` and `pushfwd` of
`regc_nfa.c`); (W0), no bound in this change.

**The test of `alnum`.** The crate learns `alnum` from the `Classes`
its caller gives, whole, as for `\w`, or over ASCII alone (decision 7).
It takes a bound where the class's characters of ASCII are `0-9`,
`A-Z` and `a-z`, compared as characters, not as the ranges given:
`Classes::with` takes ranges that touch as apart, so `0-4` and `5-9`
are the same characters, and are taken. Else it refuses the bound, a
form, so that the caller leaves the pattern to PostgreSQL. Every
provider's `alnum` agrees with ASCII's on ASCII, so the refusal is for
a collation no core known here has.

**Which strings are given up.** Where `alnum` holds no character past
ASCII, as under every collation of the C character type, none: every
byte past ASCII belongs to a character that is no character of a word
there, as it is no byte of a word for the automata, and the walks read
every bound exactly. Where `alnum` holds characters past ASCII, or is
given over ASCII alone, so that the crate cannot know it past ASCII,
one rule decides: **a string that holds a byte past ASCII is given up
where its search would walk it**. The check of its bytes stands just
before the first walk of an automaton over the string, the first step
that can read a bound. The steps before it read no bound, and the
search makes those it has, in this order (`search.rs`):

1. for a call from a start, the count of the characters before it, and
   no match where the start lies past the string's end, or past its
   first character for a pattern tied to the start;
2. for a pattern tied to the start, the comparison of the bytes every
   match begins with, made only before the check of the held literal,
   where the batch makes that check;
3. the check of the literal every match holds, where the engine has
   one and the batch makes it;
4. the search of the literals a match begins with, up to its first
   candidate, where the engine has one.

Each that is made answers "no match" exactly, whatever the class of
words: a constraint is an empty literal to the extraction of
`regex-syntax` (`hir/literal.rs`), so each literal these steps search is
held by every match under any class of words, and a string that lacks it
has no match under any. But not every step is made for every string: a
batch drops the check of the held literal once it refused none of the
first sixteen strings it was made on (`Regex::answer_each`, `lib.rs`); a
pattern tied to the end alone has neither search, as `\yphoto$`; and a
search the memory left cannot hold is not built. So which strings with a
byte past ASCII the crate answers before a walk is not fixed by the
string alone: the same string may be answered in one batch and given up
in another, and the crate does not promise which. What it promises: a
string with such a byte that it answers gets PostgreSQL's answer, no
match; one it gives up has got no match before, as every match comes
from a walk; and it gives up no string of ASCII alone so, as each bound
of such a string has neighbours of ASCII and the walks read them
exactly. The comment of `Regex::answer_each`, "as the answers are the
same", gains that a string the dropped check would have answered may be
given up instead. A pattern with anchors alone, or with no constraint,
gives no string up so.

Whether the crate fixes which strings it gives up is a promise of its
public API. The maintainer decided on 2026-12-09: no promise, and no
check of the held literal made again on a string about to be given up.
Refused so: that check, which would fix the set, a string given up
exactly where it holds a byte past ASCII and every literal the engine
searches. No case of the plan needs it: the case `\yphoto\y` of the
measurement plan is answered by the search of the literals a match
begins with, which every string of a batch passes, and the held literal
matters only for a pattern whose literal no match begins with, as
`\y[a-z]+photo`, or that is tied to the start. A batch drops the check
only where none of its first sixteen strings lacked the literal, so few
strings change sides. The check made again would cost a scan of each
string bound for the core and a branch in the search's path, for rows
the core computes right anyway. An entry of the roadmap at the close
takes it, if a count of given-up rows asks for it.

The ways weighed for the place of the check, correctness first:

- **(i) The check before the first walk**, the way taken. One rule
  decides each string, before its first walk, so every walk the crate
  has, the search of the match and the walk back, the walks of the
  literals' candidates, the walk to the end, the divisions and their
  third automata, the settled states and the walks backward, works only
  over strings of ASCII and needs no change of its own; the automata do
  not change. A filter by `\yphoto\y` over a column in another script
  gives up only the rows that hold `photo`; the others the crate answers
  by its search of `photo`, which every string passes. Cost: a string
  with a character past ASCII far from any bound, that holds the
  literals, is given up too, as `\yphoto\y` over `фото photo`, and so is
  every such string of a pattern with no literal the crate searches, as
  `\y[0-9]+\y`; and a check of each string's bytes, which stops at the
  first byte past ASCII.
- **(i') The same check before any step**, a simpler rule. Refused: it
  gives up the rows a literal would answer, so a selective filter over a
  column in another script would send every row to the core, most of
  them rows without the word.
- **(ii) The walkers quit on a byte past ASCII**, as `regex-automata`'s
  quit bytes do for its heuristic bound of Unicode. Refused. A string
  would be given up only where a walk reads such a byte, but the walk
  back for the leftmost start reads the whole string, so a pattern with
  no literal would give up the same strings as (i); and every walk
  would have to take a quit state as a string given up, the settled
  states would meet moves that quit, a start state could not be had
  for a byte past ASCII before a piece, and the bytes past ASCII would
  become one class, so a pattern with a character past ASCII beside a
  bound, as `é\y`, would quit on its own match. Every one of the walks
  of decision 3 would change, for little.

### 5. The answers against PostgreSQL

Read from the core's code, the same at the three pinned revisions, and
confirmed by probe P1 on master, 19 and 18; the corpus checks them again
in CI, as each task brings its part of the world of constraints:

- `regexp_replace('  a  ', '^\s+|\s+$', '', 'g')` is `a`: the first
  search takes `^\s+` at 0, the second `\s+$` at 3, and no third.
- `regexp_replace('aaa', '^a', 'X', 'g')` is `Xaa`, and
  `regexp_replace('abc', '^', 'X', 'g')` is `Xabc`: `^` matches in the
  first search alone.
- `regexp_replace('abc', '$', 'X', 'g')` is `abcX`, and
  `regexp_replace('a,b,', '(,|$)', ';', 'g')` is `a;b;;`: the empty
  match of `$` right after the last `,` is a match.
- `regexp_replace('ab ab', '\yab', 'X', 'g')` is `X X`, and
  `regexp_replace('abab', '\yab', 'X', 'g')` is `Xab`: the second
  search reads the `b` before its place. From the second character,
  `regexp_replace(s, '\yab', 'X', 2, 0)`, every match from there:
  `abab` stays `abab`, as the search begins at its `b`, which `a`
  precedes, and its later candidate `ab`, at the third character, has
  `b` before it, so no bound; and `ab ab` gives `ab X` (`varlena.c`
  3384-3397: the whole string and the place of the search, not the
  string cut at the start).
- `regexp_match('ab', '(^|a)(b?)')` is `{a,b}`, the longest match from
  0; `substring('xab' FROM '(a|^)b')` is `a`. A constraint in a branch
  changes no preference.
- `regexp_instr('ab', '^b', 2)` and `regexp_count('aXa', '^a', 2)` are
  0: a start past 1 is a place of the search, not a cut of the string.
- `\A` and `\Z` give the answers of `^` and `$` in every call.
- `\y` on the empty string has no match, and `\Y` an empty one; `\Y`
  matches inside no character, as the core's places are characters.
- `x*^\w+` and `x*\y\w+` replaced from the third character of `abab`
  leave it `abab`: an empty part before the constraint does not move
  it, which reads the `b` before the third character. And
  `regexp_match('abx', '(ab\yc?|a)(b*)')` is `{a,b}`, as is
  `(ab$c?|a)(b*)`: the first branch's constraint, followed by a part
  that may be empty, reads the `x` after `ab`, so the left side's
  longest piece is `a`. The crate meets both in its walks, decision 3.
- `^*`, `\y+`, `a\z` and `[[:<:]a]` are errors of syntax. The core
  raises one at the first row it evaluates where a subquery gives the
  pattern, and none over a table with no row; but a constant pattern
  of `~` its planner compiles for its estimate of the rows kept
  (`RE_compile_and_cache` of the estimate of a pattern's prefix), so
  it raises while planning, over a table with no row too, with Tessera
  on and off alike, as the core's errors of a filter are tested
  today.

The flags `n`, `p` and `w` stay with the core: the step's one reading
of the flags takes `g`, `i` and `c` alone, and leaves every other
letter's rows to the core's function. So the crate never meets `^` or
`$` beside a newline. `i` changes no constraint: the class of a word
does not change without regard to case, and an anchor reads no
character.

### 6. The public API and the C API

The maintainer chose on 2026-12-09 that this change extends the
interface for the strings given up, tested by Kani and by Miri, and
then how an answer of the first match says it was given up: a
three-way answer of `Captures::matched`.

- **An answer given up.** `Regex::find_batch` and
  `Regex::find_batch_from` write such an answer for a string given up,
  counted among the strings answered, and `Captures::matched` gives, in
  place of `bool`, `Result<bool, CallError>`: `Ok` with whether the
  answer holds a match, or `Err(CallError::GaveUp)` for an answer given
  up, so that no caller of `matched` can read it as no match.
  `Captures::get` is what is left: it gives none for an answer given up,
  as for one without a match, so its documentation says it is read only
  after `matched` gave `Ok(true)`, and a debug assertion in it fails on
  an answer given up, which the tests of every caller run.
  `Regex::find`, `Matches::next_match` and `Replacement::replace_every`
  give `CallError::GaveUp`, as for a string past its own budget today.
  `Replacement::length` and `Replacement::write`, given an answer given
  up, fail with that error, so that no caller sizes or writes one by
  mistake. Every caller of `matched` in the tree changes with it: the C
  entry points, the tool, the crate's tests and the fuzz target, some 26
  calls, most of them tests. Refused: a state of the answer,
  `Captures::given_up`, with `matched` a `bool` false for an answer
  given up, as a caller that reads `matched` alone, all the API asks of
  it today, would take a string the core matches for one without a
  match; the batch stopped at a string given up, as at a budget spent,
  which needs an error that carries a place, does the batch's work
  before the first walk again in each call, and loops in each caller
  where a column in another script gives most strings up; a mask of the
  strings given up, an argument of `find_batch`, as a mask in the crate
  is one of the signs of wear the roadmap's `pg-regex-boundary` names;
  a call of its own for patterns that give strings up, which every
  caller would have to choose; and a kind of `CallError` apart from
  `GaveUp`, as the caller does the same for both, leaves the string to
  PostgreSQL.
- **`CallError::GaveUp`** says today "the string passed its own budget
  of work", in its documentation and its `Display`
  (`crates/pg-regex/src/search.rs`). It gains the second reason: its
  documentation says that the crate gives a string up past its own
  budget of work, or, for a pattern whose bounds of a word read an
  `alnum` that holds characters past ASCII or is given over ASCII
  alone, as it holds a byte past ASCII and its search would walk it
  (decision 4), and that no budget of a call changes either; its
  `Display` becomes "the string was given up: past its own budget of
  work, or a byte past ASCII the bounds of a word cannot read".
- **`Classes::with_ascii`**, a class given over ASCII alone, its ranges
  ascending and apart within U+0000 to U+007F, for the bounds of a word
  (decision 7). Only a bound reads it; a form that would
  read the class past ASCII, as `\w`, `\W` or `[[:alnum:]]`, is
  refused, so that a class known over ASCII alone is never read as a
  whole one.

So the snapshot `openspec/specs/pg-regex/public-api.txt` changes the
line of `Captures::matched` and gains the line of
`Classes::with_ascii`.

The documentation changes besides:

- `Regex::new` lists the anchors anywhere, `\A` and `\Z`, the
  quantified parts that hold a constraint, and the refusal of a
  quantifier right after a constraint, and drops the anchor's two
  places of today;
- `Regex::with_options` lists the bounds of a word, the class `alnum`
  they read and its test, and the refusals of a bound;
- `Regex::find_batch`, `Regex::find_batch_from`, `Regex::matches` and
  `Replacement::replace_every` say that a constraint looks at the
  characters beside its place in the whole string, also before the place
  a search begins, so `^` matches at the string's start alone and a
  bound reads the character before a start; and which strings are given
  up, after which steps, with the unit of their check (decisions 4 and
  9);
- the crate's page gains an example of the trim.

The kinds of a refusal stay `RefusalKind::Form` and `Limit`.

The C API of `tessera/text.h`:

- `tess_text_regexp_find`, `tess_text_regexp_filter` and
  `tess_text_regexp_match` gain an argument `TessRowMask *given_up`
  after `unfinished`, as `tess_text_regexp_find_from` has: word `word`
  of it gets the rows whose string the crate gave up, which none of the
  call's other answers holds: not in `unfinished`, not kept by the
  filter, not in `matched` and with no bounds written, no results
  counted. `tess_text_regexp_find_from` sets there the strings given up
  past ASCII too, beside those past their own budget.
- **The order of the masks.** A call's rows in place fall into three
  sets apart: the rows answered; the rows given up; and the rows not
  finished, every row in place from the first one the call did not
  finish on. No row at or after that first row is reported given up:
  it is among the rows not finished, and the call over them again
  gives it up. The find from a start keeps this order today, as its
  loop stops at the first string the budget did not finish.
- **The answers packed.** Today the rows a call leaves out are a
  suffix, so the writers zip the strings of the rows they are given
  with a prefix of the compiled value's answers. A row given up in the
  middle would break that, so the find packs the answers it keeps:
  after `find_batch`, the strings given up and their answers leave the
  batch, the k-th answer kept, at `answers[k]`, belongs to the k-th
  string answered and not given up, in the order of their rows, and
  `Replacement::length` sizes the packed strings and answers, so that
  it never meets an answer given up. The count it sized maps back to
  rows through the strings kept: where a budget cuts the sizing, the
  first row not finished is the row of the first string kept that it
  did not size, and only the rows given up before it are reported
  given up. For `n` of 1 the find from a start, `first_from`, does the
  same within each of its parts of 1, 1, 2, 4 and on: each part's
  answers written after the answers kept of the parts before it,
  packed, and sized; its comment and its result, which say today that
  no string is given up, say which are. For `n` of 2 and more the
  answers are packed today, as the loop keeps only the answers it
  finished; for `n` of 0 the write searches again. The writers,
  `tess_text_regexp_write` and `tess_text_regexp_write_from`, take the
  rows the find answered, the rows given up and not finished left out,
  gather their strings and zip them with the packed answers: their code
  holds as it is, and their comments say why.
- **`TESS_REGEX_CLASSES_ASCII`**, `0x4`, a third bit of the flags of
  `tess_regex_compile` and `tess_regex_compile_filter`, the bit alone,
  as the maintainer decided on 2026-12-09: set beside
  `TESS_REGEX_CLASSES`, it says that the table gives `alnum` over U+0000
  to U+007F alone, and the entry points read the class with
  `Classes::with_ascii`. A class given over ASCII alone is of use for
  `alnum` alone, as every form that reads another class reads it past
  ASCII and is refused, so one bit says it all. The description gains no
  field, and no size or padding is read for it: a caller built with
  today's header, which passes `sizeof`, 48, with padding that C does
  not promise to set, is read as today. The bit without
  `TESS_REGEX_CLASSES`, without `alnum` in `given`, or with a row of
  `alnum` past U+007F fails the call; today, as an unknown bit, it fails
  already. Refused: a word `ascii` of the classes given over ASCII
  alone, in the description's padding and read only with the bit, the
  shape for a second class over ASCII alone, which no form can use, at
  the cost of a field, its size and offset, two more errors and tests of
  garbage and of uninitialized bytes in the padding.
- No version marks them: the text entry points carry none, as
  `tess_text_regexp_find_from` came without one; they and their one
  caller, `kernels/regexp.c`, are built and installed together, and
  `.github/entry-points.txt` names them as before, in A4.
  `test/installed/layouts.c` checks the bit's value, as it checks the
  two bits of today.

The cache's key does not change: its collation decides the classes
given, and so the bounds taken and the strings given up.

### 7. The step: `alnum` for a bound, over ASCII alone

The maintainer chose on 2026-12-09 the recommendation of question 2:
no probe of `alnum` over Unicode for a bound outside the C character
type, by its cost, some 2 to 19 ms once an entry in a backend. Under
(W2) a bound needs the characters of `alnum` among ASCII's alone, and,
outside the C character type, to know that the class may hold more.

So `regex_classes_named` of `kernels/regexp.c` names, for a bound of a
word, the escapes `y`, `Y`, `m` and `M` after an odd run of backslashes
and the names `<` and `>` of `[[:<:]]` and `[[:>:]]`, `alnum` over ASCII
alone; and `regex_classes` builds a class so named over U+0001 to U+007F
alone, one turn of the loop "regexp class", as it does for every class
under the C character type, and the call sets the bit
`TESS_REGEX_CLASSES_ASCII`. Under the C character type `alnum` stops at
U+007F anyway, so it is given whole there, without the bit, and the
crate gives no string up. Where the pattern names `\w`, `\W`,
`[:alnum:]` or `[:word:]` beside a bound, `alnum` is probed whole for
them, as today, and the bound reads its characters of ASCII. The other
classes a pattern names probe as today. The crate's test of `alnum`,
decision 4, not the scan, scopes the bounds.

The kernels' test module sees a probe already: it counts the turns of
the loop "regexp class" through the injection point "tessera-loop", and
`regexp_class_compiled` checks the turns a compiling takes. The callback
is attached from the module's file, whose path the suite gives, in
`regexp_class_tries`, which
`tessera_test_kernels_module_regexp_classes(:'kernels_module')` calls.
So three calls of `regexp_class_compiled` join it, between its attach
and its detach: a bound alone under `pg_c_utf8`, one turn and taken; a
bound alone under `"C"`, one turn and taken; and `\y\d+` under
`pg_c_utf8`, the turns of the probe of `digit` and one more, and taken.
The helper asks today that the crate computes every row of its fixture,
`REGEXP_COMPUTED` (`test/tessera_kernels_module_test.c`), but the
fixture holds strings past ASCII, which a bound under `pg_c_utf8` gives
up. So it gains the count of rows the crate computes, which the calls of
today pass as `REGEXP_COMPUTED`, and asserts apart the move of the count
of strings given up: under `pg_c_utf8`, the rows the crate does not
compute are exactly those given up. The test of the step's rows with
constraints, `tessera_test_kernels_module_regexp_constraints()`, keeps
the rows and the count of the strings given up. Like the existing tests
of the probe, the turns show on a build with injection points, which
CI's has.

The step gives the rows of the new masks `given_up` to the core's
function, a row at a time after a turn of the loop "regexp core row",
and counts them among the strings given up, as it does for the find from
a start: for `~`, `!~` and `regexp_like`, `regexp_match` and its
subscript, `substring` and `regexp_replace` without `g`. `crate_word`
already clears and reads the mask for every call; the calls of the
filter and of the match leave the rows given up out of the rows they did
(`done`), as they leave the rows not finished, so that the core's
function computes each such row once. On PostgreSQL 18 under a collation
of ICU it gives no class, as today, so a bound is refused there.

Refused, as the maintainer decided on 2026-12-09:

- **The full probe of `alnum` for a bound** outside the C character
  type: no new item, but the cost his answer to question 2 refused.
- **A class of every character past ASCII added to ASCII's `alnum`**,
  given whole, where the pattern reads `alnum` by its bounds alone: no
  new item, and the crate would give up the same strings; but it gives
  a class that is not the collation's, which the crate cannot tell from
  one, so a fault of the scan, a `\w` it missed, would read the class
  wrong with no check to see it.
- **A flag of `Options`, "words past ASCII"**, beside an `alnum` probed
  over ASCII and given as a whole class: a smaller item, but the same
  unseen fault for a `\w` the scan missed.

### 8. Correctness

- **The model** learns the node of a constraint: its relation holds the
  empty piece at each boundary of characters where the constraint
  holds in the whole string, the start of the string, its end, or a
  bound read on the characters before and after, a character of a word
  being an ASCII letter, a digit or `_`, as the parser takes no other
  set: for a string of ASCII alone, the only strings whose walks the
  crate makes where `alnum` holds more, those are the collation's
  words. Its places
  are boundaries of characters, so it never matches inside one, which
  holds the crate's walk back to decision 3. The model's search of
  every match already ties the flag `start` to the string's start
  whatever the place. It gives up no string, and it knows no class of
  words past ASCII, so the tests judge a string that holds a byte past
  ASCII by the rule of decision 4 alone: given up, or answered with no
  match; and compare every string of ASCII with the model.
- **The property tests** draw constraints, the anchors in every reading
  and the bounds by the classes of `C`, beside a `|` and inside groups,
  with their groups and without, with regard to case and without it, for
  the first match, the first match from a start and every match, over
  strings of ASCII letters, digits, `_`, spaces and characters of two to
  four bytes; and the bounds by drawn classes whose `alnum` holds the
  ASCII letters and digits and characters past ASCII, and by an `alnum`
  given over ASCII alone, where a string given up holds a byte past
  ASCII, one that holds such a byte and is answered has no match, and
  every string of ASCII is answered as the model answers it. A
  constraint is not an atom of today's generators, whose atoms take a
  quantifier: it is drawn as a part of its own, never followed by a
  quantifier, and a group that holds one may be quantified, as any group
  that does not capture, so that no drawn pattern is a form decision 1
  refuses.
- **The corpus.** A world of constraints under `C`, `constraints.txt`:
  the generator of the tool makes patterns of one to three pieces of
  `a`, a space, `.` and `a*` and of the ten constraints, with a group
  that captures or none around a piece, beside a `|` outside every group
  and inside one; it asks PostgreSQL under `C` for the match and the
  groups, both ways, for every match from the starts 1 and 2 by
  `regexp_instr`, and for every match replaced by `[\&]`, over every
  string of up to three characters of `a`, a space and `é`; quantified
  groups that hold a constraint among them. Its patterns of the four
  anchors come with the anchors' task and those of the six bounds with
  the bounds' task, so that each part of the world checks the forms its
  task takes. The token `\y` joins the second world of refusals, whose
  patterns are compiled with no class and with the classes of `C`, so
  that the recognizer's verdicts on a bound are judged both ways; `^`
  and `$` are in both worlds of refusals already, and their verdicts
  change. The recognizer of the forms learns the constraints and the
  refusals of decision 1. The list written by hand moves `^a|b`, `a|b$`,
  `^a|b$`, `a^b`, `a$b` and `\y` from the patterns refused to the
  patterns taken, with strings chosen for each, and gains the lines of
  the specs: the trim over padded strings, `(^|/)x`, `x(,|$)`,
  `\yword\y`, `\m\w+\M`, `\Y` beside `é`, `\Aaddress\Z`, and the
  refusals of decision 1. A job of CI makes the files again on
  PostgreSQL 18, 19 and master, as for every world, and each task that
  changes them makes them on the three first. Once a bound is taken
  under every collation, the recognizer reads a bound with the classes
  of each collation of the worlds of classes, the list written by hand
  gains `[[:<:]]`, `[[:>:]]` and `\y\w+\y` under `pg_c_utf8`,
  `pg_unicode_fast` and `und-x-icu` over strings of ASCII and strings
  with characters past ASCII, with the literal and without it, and the
  corpus test (`crates/pg-regex/tests/corpus.rs`) takes an answer given
  up where the string holds a byte past ASCII and the collation's
  `alnum` goes past ASCII, and compares every other answer with the
  core's.
- **The gate of the classes of Unicode**, `the_classes_of_unicode`,
  gains its hard patterns with anchors inside, as `(?:^|\s)(\w+)`,
  `(\w+)(?:\s|$)`, `^\s+|\s+$` and `(^|/)(\w+)/`, and near its limits,
  as `(?:^|x)\w{1,4}` and `(?:^|x)\w{1,5}`, with their groups and as
  filters, by the classes PostgreSQL gives under `pg_c_utf8`,
  `pg_unicode_fast` and `und-x-icu`, each pinned taken or refused in
  `crates/pg-regex/tests/support/gate.rs`: an assertion under a class of
  Unicode's size may make larger automata. The test asserts the pins and
  prints the times; it asserts no time. So the times are taken by the
  task, in a build that optimizes on a quiet machine, by three runs, one
  a collation, `PG_REGEX_GATE_TIMES=1`, the median of nine tries, and
  `PG_REGEX_GATE_COLLATION` set to the collation, each stopped at 300 s.
  macOS has no `timeout`, and an alarm on `cargo test` would stop
  `cargo` alone and leave its test binary running, so the alarm is put
  on the test binary itself, the binary of the unit tests, which holds
  the gate: the run of the pins builds it, `cargo test --release
  --locked -p pg-regex --no-run` prints its path on the line `unittests
  src/lib.rs`, beside three binaries of the integration tests, which
  hold no gate and would pass at once with no times, and each timed run
  is `perl -e 'alarm 300; exec @ARGV'` before that path, the test's
  name, `--nocapture` and `--test-threads=1`. The gate reads its files
  by the crate's directory fixed when it is built
  (`CARGO_MANIFEST_DIR`), so the binary runs from any directory, and the
  300 s hold the tries alone. Each outcome is kept, a run the alarm
  killed among them; a compiling or a refusal past 90 ms is the task's
  stop for the maintainer, as for the gate's patterns of today. Refused:
  an alarm that signals the group of `cargo` and its children, more of a
  script for the same bound. A bound alone reads the bytes of a word of
  ASCII, the same automata under every collation; but a bound beside
  `\w` takes the collation's `alnum` for the `\w`, a class of Unicode's
  size, in the same automata. So, once a bound is taken under every
  collation, the gate gains `\y\w+\y` and `\y\w{1,20}\y`, and near its
  limits `\y\w{1,4}` and `\y\w{1,5}`, with their groups and as filters,
  pinned under the three collations, and its timed runs are taken again;
  A4's tenth of a second, and the stop past 90 ms, hold.
- **The live comparison** draws constraints under the C locale with the
  restrictions of the property tests: its generator
  (`tools/pg-regex-check/src/compare.rs`) gives every atom a quantifier
  and may quantify a group, so a constraint is drawn as a part of its
  own, never followed by a quantifier, while a group that holds one may
  be quantified where it captures nothing; else it would draw `^*` and
  fail on its own pattern. It also compiles a pattern with a bound by
  the classes it derives under each other collation, and expects by
  the `alnum` it derived, not by the collation's name: where its
  characters of ASCII are the letters and digits, the crate's answers
  compared with the core's for every string of ASCII alone; and, where
  the class holds characters past ASCII, as under `pg_c_utf8`, ICU and
  CI's locales of libc, a string with a character past ASCII either
  given up, counted as the comparison counts the strings given up
  today, or answered and compared, which the rule of decision 4 makes
  no match; a refusal where its characters of ASCII differ; else the
  run fails. Its replacements, which size and write every answer,
  leave the answers given up and their strings out together, keeping
  each string's place for the comparison, from the task that first
  gives strings up, so that no commit fails CI's comparison.
- **The check of builds with assertions**, which compares every row the
  crate computes with the core's function, holds unchanged; the suites'
  new patterns run through it, and a row given up is the core's alone.
- **The C entry points, by Kani and by Miri**, as the maintainer asked.
  The masks of `tess_text_regexp_find`, `tess_text_regexp_filter`,
  `tess_text_regexp_match` and `tess_text_regexp_find_from`, and the
  packing of the answers kept, are made by one function of a word's
  outcomes: the rows selected and in place, how many strings a call
  answered, which of them it gave up, and how many of those it kept it
  finished; the masks are written after the work, by `set_word`. It
  builds no error, so Kani can compile it: the entry points' own checks
  build `anyhow` errors, which Kani 0.68 cannot compile
  (`crates/tessera-capi/src/column/proofs.rs` says so of the readers).
  Kani proves, in `crates/tessera-capi/src/c/regex/proofs.rs`, of that
  function: the rows answered, given up and not finished lie apart and
  within the rows selected and in place; the rows not finished are every
  row in place from the first one on, and no row given up lies at or
  after it, the order of decision 6; the k-th answer kept belongs to the
  k-th row answered and not given up; and only word `word` of a mask of
  two words is written. Bounds, stated in the file's head as the
  readers' proofs state theirs: up to 8 strings at any rows of the 64,
  any rows of later parts above them, any strings given up and counts,
  for the masks and for the map of the packed answers, as each turn of
  the loops over the strings grows the proof, the same body for each
  string. The function reads no answer: a caller gives it the rows given
  up. The filter and the match find them in the pass they make over the
  answers anyway. The find sizes the strings answered first, as that
  sizing fails at an answer given up; only in a word with a row given up
  does it then find those rows in a pass of its own and size the strings
  before the first one given up again. Plain unit tests of the same
  function judge its mutants, which Kani's harnesses do not. What the
  entry points add, a call that fails writing no mask and no answer, the
  rows given up they find, and the packed answers reaching the writers,
  is shown by tests that CI's strict Miri runs. In
  `crates/tessera-capi/tests/text.rs`, the two tests of rows given up
  and not finished gain a word of rows `é photo`, `photo x`, `x y`,
  `é photo é`, `an photo`, `фото`, `NULL` and a compressed value, so
  that rows given up lie before, between and after rows answered, the
  answered rows' groups at different places, by classes whose `alnum`
  holds `é` and `\y(ph)oto\y` compiled with `<\1>`, for a filter and
  with an empty replacement: `regexp_calls_within_a_budget` finds and
  writes it, filters it, also negated, and matches it;
  `regexp_from_a_start_given_up_and_not_finished` finds it from the
  first and the second character for `n` of 0, 1 and 2 and writes it.
  The find and the find from a start go with no bound of the budget,
  with a budget that ends in the sizing of `an photo`, the rows from it
  on not finished, and with one that ends in the sizing of `x y`, so
  that `é photo é`, after the first row not finished, is in the mask of
  rows not finished and not in the mask of rows given up: the order of
  decision 6 through the entry points. The filter and the match, which
  size nothing, go with no bound of the budget. `фото`, past ASCII
  without `photo`, may be answered with no match or given up; the tests
  take either. CI's strict Miri runs both tests whole, with no skip of
  their own: their compilings are of a pattern whose automata read no
  class, by a table of a few rows that the compiling only checks, unlike
  the classes of `a_word_with_classes`, which compiles only `\d+` and
  one filter under Miri as it takes minutes a pattern there; their time
  is read from the first run of CI, and a time the job cannot hold is a
  question for the maintainer, not a skip. The test
  `a_flag_or_a_table_refused` skips under Miri its compiling by a table
  of 4 128 rows, which takes most of a minute there. A failed call's
  "writes nothing" is shown by the tests of too little room, which pass
  the new masks and read them unchanged. Two more tests take the same
  pattern: `a_sizing_that_ends_before_a_row_given_up` finds `photo x`,
  `an photo`, `x y` and `é photo`, and finds their first match from the
  start, within a budget that ends in the sizing of `x y`, so that the
  sizing passes before it reaches the answer given up; and
  `a_word_of_64_with_rows_given_up_late` finds and writes a word of 64
  strings with rows given up at 37 and 62, finds its first match from
  the start, filters it, also negated, and matches it, past the 8
  strings the proofs draw. The tests `regexp_alloc.rs` and
  `regexp_stack.rs` pass the new arguments, and the first finds a word
  with rows given up without memory. The bit `TESS_REGEX_CLASSES_ASCII`
  comes with task 2.6: `classes_refused` gains its three errors
  and `\w+` refused with it.
- **`tessera-crosscheck`** draws seven patterns of constraints in
  `regexp_replace`, the matches and the filters, under its collations:
  `^ +| +$`, `(^|p)p`, `e(,|$)`, `^a|e$`, `\yapp`, `\m[a-z]+\M` and
  `(?:^a)*p`; the crate computes them, under the collations of
  Unicode's classes the rows of the bounds over drawn strings of ASCII,
  and the core the others, given up, all compared with Tessera off.
- **The SQL suites**, `test/sql/types.sql` and
  `test/sql/source_scan.sql`, compute the bounds under `"C"`, `"POSIX"`
  and `ucs_basic`, and under `pg_c_utf8`, `"und-x-icu"` and a
  collation of libc for a language, which CI's builds have, ICU and
  the locales `en_US.UTF-8` and `tr_TR.UTF-8`, and which the suites
  make or skip where the machine lacks them, as for the classes; over
  rows of ASCII, which the crate computes, and rows with characters
  past ASCII, which it answers before a walk or gives up where its
  search would walk them, the core computing those, and their results
  are the core's.
- **The fuzz target** reads the constraints in the patterns it draws,
  and compares with the model over short valid strings. Its invariant
  that a pattern read by drawn classes is taken and refused as by the
  classes of `C`, but for the bounds of memory
  (`crates/pg-regex/fuzz/fuzz_targets/pattern.rs`, at the comparison of
  the readings from the third), no longer holds for a bound of a word:
  `\y` with an empty replacement draws an empty `alnum`, which the
  crate refuses, where the classes of `C` take it. The invariant gains
  that exception, a refusal of a bound by drawn classes whose `alnum`
  among the characters of ASCII is not the letters and digits, and no
  other; as the fuzz corpus is not kept in the repository, that input
  is kept as a unit test of the crate, `a_bound_by_other_classes`.
  Where drawn classes hold characters past ASCII, its comparison with
  the model takes a string given up as no fault where it holds a byte
  past ASCII, and as a fault otherwise, and a string with such a byte
  that is answered must have no match. Quantified groups that hold a
  constraint are forms now, so the target has no form of them to
  forbid.
- **The unit tests** hold the parsed pattern and the flags of the
  anchored patterns of today and of the six of decision 2, the places
  and reasons of each refusal, the walks of hand-built expressions with
  assertions over a piece inside a string, forward and back, the
  settled states of an automaton that looks ahead, and the starts of
  `\Y` at bounds of characters.

### 9. Bounded calls

A walk with a constraint is a walk, a step a byte it reads, and its
end one step, whether it reads the byte after the piece or the end of
the input; the choice of a start state is no step. The check of a byte
at a mark of a start, for a pattern with `\Y`, is part of the walk's
unit. The units gain one kind, as the maintainer allowed on 2026-12-04
while the crate is not published: the check of a string's bytes for a
byte past ASCII, a step a byte up to the first such byte, made once a
string, before its first walk and after the steps that read no bound
(decision 4), and only for a pattern that gives strings up. Its
unit is at most one more step than the string has bytes, within A4's
words of a unit; the bound of `Regex::find_batch`, which a call
compares with its budget to check once, grows by a step a byte of the
strings for such a pattern, as `find_batch_from`'s does for its count
of characters. The budgets of a string and the setting
`tessera.regexp_call_budget` keep their words.

A string given up past ASCII and one given up past its own budget go
into one mask of the C API, and the step counts them together among
the strings given up: the caller does the same for both, gives the row
to the core's function, and the kernels' test module reads that one
count. Refused: a mask or a count of each kind, an argument more in
three entry points for a difference no caller acts on.

That A4 holds unchanged is a hypothesis, which the plan checks, not a
given. A step may cost more cycles where an automaton has more states:
the bounds of a word split the bytes into more classes, by probe P2
twice as many or more where no `\w` split them already, and add up to
half the states, an assertion under a class of Unicode's size may
enlarge its automata, and `\Y` tests a byte at each mark over strings of
many bytes a character. The default of the setting was set by the
costliest steps counted, some 17 cycles a step, so the measurement plan
counts the cycles a step of the new patterns with the classes of each
case's own collation, and of `\Y` beside `a{0}` over long strings of
characters of two, three and four bytes. A compiling is held to A4's
tenth of a second by the gate above, whose pins and timed runs cover the
anchors and the bounds beside `\w` under the classes of Unicode, and by
probe P2 for the bounds, whose slowest compiling, query 29's pattern
with its groups, took 286 µs. A step past 17 cycles, or a compiling or a
refusal past the tenth, stops the work and goes to the maintainer.

### 10. The forecasts and the rules of the contracts

`pg-regex`'s forecast names no constraint. Its item of flags names the
automata where a flag changes what a form matches, as `n` changes `^`
and `$`, but not anchors anywhere without a flag, the bounds of a word,
or walks given the neighbours of their piece. So the change departs from
the forecast: it touches the parser, the building of the automata, the
walkers and the settled states, the walk back's marks in the search, and
the model and the corpus that check them. The tree's code gains an arm
for the new node, a plain leaf, and its head comment, which says the
crate drops PostgreSQL's plain node of a `^` alone, gains that a
constraint elsewhere, as `\y` before a group, keeps its plain node, as
PostgreSQL's `parseqatom` puts a constraint in the plain run of its
branch; the tree's rules of division and of preference do not change.
The public API gains `Classes::with_ascii` and changes the result of
`Captures::matched`, and the budget a kind of unit. Two items of the
forecast name those parts: "A bound of the work of a new kind of call,
or of a string's" names `find_batch` saying which strings it gave up,
the search of the match and the errors of a call, though for a string
past its own budget, where these are given up for a byte the bounds
cannot read; and "Flags such as `n` or `x`, and more facts of a
collation a caller gives" names `Options` carrying the facts of the
call's collation, as a class given over ASCII alone is. Under
"Architecture" its pull requests say so. The departure is recorded in
the roadmap's entry `pg-regex-boundary`, the entry for simplifying the
part that the first departure opened, which holds five departures over
that boundary already. Its words ask: "A sixth departure, or a bound or
a limit of the building set by a caller's use rather than by the crate's
tenth of a second, calls for the diagnosis again." So task 2.2, the
crate's first task, makes the diagnosis first and writes it into its
pull request's Architecture, for the whole change, the changes of the
crate's API of tasks 2.5 and 2.6 among it: whether the boundary between
the crate and its callers has worn; whether any change names a caller's
use, as a word of 64 rows, a mask, the cache or a use of a pattern,
which is why a string given up is a state of its answer and not a mask;
and the entry's signs: no function of a caller called while compiling,
no fact of a collation kept in a compiled value but the meaning of its
pattern, as the automata of a bound of ASCII words and its rule of
strings given up are, no bound of a caller's in the crate's types, and
no bound of building set by a caller's use. The pull requests of tasks
2.5 and 2.6 compare what they touched with that diagnosis. If the
boundary has worn, a stop before anything is added. If not, the entry
records the departure and the diagnosis, and the forecast is corrected
at the close, on that evidence, by an item that names the constraints
that look beside a place: the parser, the automata, and the walkers,
which give each walk the neighbours of its piece; not the tree's rules
of division and of preference or the public API; so that
`regexp-lookaround` and a later reading of the bounds beyond ASCII meet
a forecast that names them.

regexp-functions' forecast names what the change touches there. Its
item "Strings given up by the calls of the first match" names the entry
points of the find, the filter and the match, with a mask of the rows
given up as the find from a start has, and the steps, which give those
rows to the rows of the core and count them; not the cache, the
compiler or the setting. Its item "More facts of a collation" names the
builders of a collation's facts in the step, whose scan names `alnum`
over ASCII for a bound, and `TessRegexCollation`, which gains fields
after its size, and a bit of the word of flags that says it holds them.
The change takes the bit alone, `TESS_REGEX_CLASSES_ASCII`, and no
field (decision 6), less than the item names, so it stays within that
forecast; a field read by `struct_size` alone would depart from the
item and read padding that a caller built with today's header leaves
unset.

But it gives the core a new kind of rows, which the rule "The crate
computes a taken pattern" of regexp-functions must name: its list of
the kinds the step leaves to the core's function names the strings the
crate gives up past their own budget of work, and the rule's check by
an agent fails on a condition it does not name. Changing a rule's
words is the maintainer's to decide; he decided on 2026-12-09 to widen
them. Its kind of today:

> the strings the crate gives up, past their own budget of work or as
> strings that a whole budget of a call, which the setting
> `tessera.regexp_call_budget` gives, does not finish alone;

and as he decided:

> the strings the crate gives up, past their own budget of work, as
> strings that a whole budget of a call, which the setting
> `tessera.regexp_call_budget` gives, does not finish alone, or as
> strings that hold a character past ASCII, for a pattern whose bounds
> of a word read a class of words the crate does not know past ASCII;

The words of today cannot hold: under (W2) the step sends the rows of a
taken pattern that the crate gives up past ASCII to the core's function,
a string with such a character far from any bound among them, as
`фото photo` for `\yphoto\y`, and the rule's check by an agent, which
reports each condition that sends a taken pattern's rows to the core and
fails on one the rule does not name, would fail. The rule's purpose
holds: a fault cannot leave a taken pattern's rows to the core unseen,
as the new kind is named, counted by the step and checked row by row by
`tessera_test_kernels_module_regexp_constraints()`. Refused: the bounds
under the C character type alone, (W1), which keeps the words and which
he did not take; and a kind of its own in the list, apart from the
strings past their own budget, more words for the same handling. Task
1.2, a pull request of its own that changes nothing but contracts and
designs, before task 2.5, changes the words, with what the rule costs,
the ways weighed and why the words of today cannot hold, as the rules of
contracts ask; he decides it by the merge. Its check in CI gains
`tessera_test_kernels_module_regexp_constraints()`, the step's rows with
constraints, in task 2.3, which writes the test, as a check in CI may
gain items in any pull request.

No part gains a rule that a test cannot show, so the change has no
`contract.md`. The rule "PostgreSQL's answer or a refusal" of pg-regex
says that no pattern the crate takes has a match or a group other than
PostgreSQL's. An answer given up is the error `CallError::GaveUp` to
every caller of `matched`, which must handle it, as it handles a string
past its own budget today, so no such caller can take it for an answer
of the crate, and the rule holds in its words; a caller that reads
`Captures::get` alone, against its documentation, meets the debug
assertion in its tests.

### 11. Where the code lives

The constraints, the flags taken from the parsed pattern and the bound's
check of `alnum` in `crates/pg-regex/src/parse.rs`; the assertions of
`hir`, the walkers' start states, their ends and the settled states in
`crates/pg-regex/src/automata.rs`; the starts at bounds of characters
and the check for a byte past ASCII in `crates/pg-regex/src/search.rs`,
with the answer given up; the new node's arm and the head comment in
`crates/pg-regex/src/tree.rs`; the model in `model.rs`;
`Classes::with_ascii` and the documentation in `lib.rs`, `replace.rs`
and the crate's README. The recognizer, the world of constraints, the
list written by hand and the live comparison in `tools/pg-regex-check`,
and its count's record of the strings given up in `count.rs`. The masks
of the three entry points, the answers packed and the bit
`TESS_REGEX_CLASSES_ASCII` in `crates/tessera-capi/src/c/regex.rs` and
`include/tessera/text.h`, their proofs in
`crates/tessera-capi/src/c/regex/proofs.rs`. The scan of a bound, the
classes over ASCII alone and the rows given up in `kernels/regexp.c`. No
crate gains a dependency.

## Was and will be

- **The crate's anchors.** Was: `^` first and `$` last, outside every
  group, with no `|` outside a group, around a pattern that is not
  empty, as the flags `start` and `end`. Will be: those as today, and
  every other `^`, `$`, `\A` and `\Z` as a node of the pattern and an
  assertion of its automata.
- **The bounds of a word.** Was: refused. Will be: taken by
  `Regex::with_options` where `alnum`, given whole or over ASCII alone,
  holds among ASCII's characters the letters and digits, refused
  otherwise; where `alnum` holds or may hold more, a string with a byte
  past ASCII given up where its search would walk it.
- **The calls of the first match.** Was: they give no string up. Will
  be: an answer given up, which `Captures::matched` gives as
  `CallError::GaveUp`, and in the C API a mask of the rows
  given up for the find, the filter and the match, whose answers kept
  are packed.
- **The flags of compiling.** Was: `TESS_REGEX_CASE_INSENSITIVE` and
  `TESS_REGEX_CLASSES`. Will be: also `TESS_REGEX_CLASSES_ASCII`,
  `alnum` given over ASCII alone; `TessRegexCollation` as today.
- **The quantified parts that hold a constraint.** Was: refused, as
  every constraint. Will be: taken as any group that does not capture.
- **The walks.** Was: one start state, the end of the input at the end
  of every piece. Will be: the same for a walker that looks at no
  neighbour; the start state of the byte before the piece and the byte
  after it for one that does.
- **The settled states.** Was: the end of the input matches, and every
  character leads to a settled state. Will be: the same, and for a
  walker that looks ahead a match before every next character.
- **The walk back's starts.** Was: every place it sees. Will be: the
  same, and for a pattern with `\Y` the bounds of characters alone.
- **The tree.** Was: a comment that the crate drops the plain node of
  a `^` alone. Will be: the same, and an arm and a word for a
  constraint elsewhere, a plain leaf; its rules as they are.
- **The step.** Was: `alnum` named for `\w` and `[:alnum:]` and
  `[:word:]`; the rows given up of the find from a start alone given to
  the core. Will be: also `alnum` over ASCII alone for a bound of a
  word; the rows given up of every call given to the core.
- **The forecast of `pg-regex`.** Was: no constraint named. Will be, at
  the close: an item of the constraints that look beside a place.

## What we do not do

- **The flags `n`, `p` and `w`.** Under `n` and `p`, `.` and a bracket
  expression with `^` no longer match a newline, and under `n` and `w`
  `^` and `$` match beside one, which `regex-automata`'s line anchors
  could give. But the flags `start` and `end` would no longer tie a
  match to the string, the step's reading of the flags and the cache's
  key would gain a letter each, and the corpus a world with newlines: a
  change of its own, an entry of the roadmap at the close.
- **A bound read exactly beside a character past ASCII** under a
  collation whose words go past ASCII: the strings that hold such a
  character are given up (decision 4); at the close an entry of the
  roadmap with the way (W3), and with the quit of the walkers, (ii), as
  the way to give up fewer strings, if a count of given-up rows asks
  it.
- **`^a|^b` tied by the flag `start`**: an optimization that no query
  has asked for; it is taken, and walked with its assertions.
- **The constraints that look ahead and behind**, `(?=...)` and their
  kin: `regexp-lookaround`, which the corrected forecast names.

## Risks / Trade-offs

- [A test of a field before and after each walk costs the patterns of
  today a few instructions a walk, and one load from the stack in the
  loop of a division's walk within a count] → the shape the maintainer
  took after probe P3, whose figures task 2.2's disassembly is read
  against; its controls count the cost; past a threshold of those
  counts, task 2.2 makes the copy of the search for the walkers that
  look, chosen once a call, with no new stop.
- [The bounds of a word make larger automata, more classes of bytes and
  more states, so a pattern near a bound of memory may be refused, and
  a compiling take longer; a bound beside `\w` builds on a class of
  Unicode's size] → probe P2 found at most 1.5 times the states of an
  automaton, about twice the memory where a bound splits the classes
  of bytes, and compilings under 0.3 ms; the gate's pins and times
  under the three collations of Unicode's classes, and the plan's
  count of compiling against A4's tenth of a second; a refusal is
  safe.
- [The anchors go into SQL with the crate's task, and the bounds with
  theirs, before any later task's checks: once the parser takes
  `^a|b`, the step computes it, and a pattern that names `\w` beside a
  bound is given `alnum` under the C character type already] → each of
  those tasks builds and installs the kernels and runs the suites on
  master with assertions, whose check compares every row the crate
  computes with the core's function, and brings its part of the world
  of constraints and its marks of the SQL suites; a test that holds
  such a pattern as a refused sample changes in the same commit.
- [The settled states of an automaton that looks ahead are wrong, and a
  walk stops early with a wrong end] → the third condition, unit tests
  of patterns that end in a bound or `$`, and the model's comparison
  over long strings, where the walks stop.
- [`\Y` matches inside a character on bytes] → decision 3's test of a
  byte at a mark, the world of constraints' `é`, and the model, whose
  places are characters.
- [A corner where the core's answer differs from the reading of its
  code, as an anchor in a branch of a group that captures] → the world
  of constraints and the live comparison on 18, 19 and master; probe P1
  agreed on the three cores.
- [A caller of the crate takes a string given up for one without a
  match] → `matched` gives an error no caller of it can read as no
  match, and `get` a debug assertion. The C API's mask makes the
  step's handling explicit; Kani proves the masks apart.
- [A row given up in the middle of a word puts one row's answer on
  another's result] → the find packs the answers it keeps (decision 6),
  Kani proves that the k-th answer kept is the k-th row answered, and
  the tests of rows given up and not finished write rows answered
  before, between and after rows given up, under Miri too.
- [Under a collation of Unicode's classes, the rows of a column in
  another script that hold the pattern's literals are given up, and
  pay a check and a call of the crate before the core computes them;
  a pattern with no literal the crate searches gives every such row up]
  → the rows without the literals the crate answers (decision 4); the
  measurement plan counts both kinds, `\yphoto\y` and `\y[0-9]+\y`
  over such a column, with thresholds; the way (ii) and (W3) wait in the
  roadmap for a count that asks them.
- [The tests of `tessera-capi` under Miri grow toward the job's 60
  minutes] → one test of compilings of the size the tests compile under
  Miri today; its time read from the first run of CI.

## Measurement plan

The plan has three parts. The walks of every pattern change in task
2.2, so the controls are counted there, against the base, before any
form is taken: that count is the walkers' evidence. Task 2.5 changes
the paths every call of the first match shares, the answers packed,
the masks, the sizing's test of an answer given up and the step's
callers, so the controls are counted again there, against the same
base, for the change as a whole. The new cases are counted in task
3.1, which repeats no count of 2.2 or 2.5 that passed.

- What, the base:
  - The stand's locale first, the family's database's `datlocprovider`,
    `datcollate` and `datctype`, written into the record; every case
    names its collation but `regexp_q29_az`, which reads none.
  - The family `regexp` of `bench/pg` gains thirteen cases, in a commit
    of its own that changes no code, the base of every part; the commit
    adds them to the two lists of cases whose plans the family writes to
    `plans.txt`, and makes once a table of 200 000 rows,
    `bench_regexp_padded`: `p`, `bench_regexp`'s `x`, 8 to 16
    characters, and `v`, its URL `u`, 60 to 100 bytes, each with none to
    three spaces before it and none to three after, by its row's number,
    so that 15 strings in 16 have a run to trim, and no tab, so that
    `\copy` writes the strings as they are. The cases:
    - `regexp_trim_g`: `max(regexp_replace(p COLLATE "C", '^\s+|\s+$',
      '', 'g'))` over `bench_regexp_padded`, its twin
      `regexp_trim_twice`;
    - `regexp_trim_twice`: `max(regexp_replace(regexp_replace(p COLLATE
      "C", '^\s+', ''), '\s+$', ''))`, the same strings by two calls the
      crate takes at the base;
    - `regexp_trim_url_g` and `regexp_trim_url_twice`: the same two over
      `v`, the long strings, where the trim walks back over some 80
      bytes and its twin still stops in a few at each end;
    - `regexp_trim_utf8_g`: `regexp_trim_g` under `pg_c_utf8`, whose
      `\s` holds Unicode's white space, its twin `regexp_trim_g`;
    - `regexp_word_bound`: `count(*) FROM bench_regexp WHERE u COLLATE
      "C" ~ '\yphoto\y'`, its twin `regexp_word`, `photo`;
    - `regexp_word_bound_utf8`: `regexp_word_bound` under `pg_c_utf8`,
      whose `alnum` goes past ASCII, over the URLs, all of ASCII, so
      that the crate computes every row at the end after its check of
      bytes, beside `regexp_word_bound`, the same walks under `C`;
    - `regexp_word_bound_scripts`: `count(*) FROM bench_regexp_scripts
      WHERE s COLLATE "pg_c_utf8" ~ '\y[0-9]+\y'`, strings that each
      hold characters past ASCII, and a pattern with no literal the
      crate searches (`literals::starts` keeps a search only where it is
      fast, which a set of ten bytes is not), so that the crate gives
      every row up at the end and the core's function computes it, as
      at the base;
    - `regexp_word_bound_absent`: `count(*) FROM bench_regexp_scripts
      WHERE s COLLATE "pg_c_utf8" ~ '\yphoto\y'`, the same strings,
      none of which holds `photo`, so that the crate answers every row
      at the end by its search of `photo`, with no check of bytes and no
      row given up; its twin `regexp_word_absent`;
    - `regexp_word_absent`: the same by `'photo'`, the same search,
      which the crate takes at the base;
    - `regexp_anchor_branch`: `max(regexp_replace(u COLLATE "C",
      '(^|/)www\.', '\1'))`, its twin `regexp_slash_www`;
    - `regexp_slash_www`: `max(regexp_replace(u COLLATE "C", '/www\.',
      '/'))`, the same strings, as no URL begins with `www.`, by a
      pattern the crate takes at the base;
    - `regexp_q29_az`: query 29's key by
      `\Ahttps?://(?:www\.)?([^/]+)/.*\Z`, its twin `regexp_q29`, the
      same parsed pattern.
  - The new cases but the twins are the core's at the base, by the
    step's rows of the core, as the crate refuses their constraints
    there; `regexp_trim_twice`, `regexp_trim_url_twice`,
    `regexp_word_absent` and `regexp_slash_www` are the crate's at both
    sides.
  - First, in each part, a run that builds both sides and makes the
    family's tables and measures nothing: `cargo ab measure --base
    <the base> --family regexp --cases '^nothing$' --deadline 300`,
    which ends with its error "timings.csv has no timings", expected and
    recorded.
  - Every count is `cargo ab measure --base <the base> --family regexp
    --counters --cycles --rounds 2 --deadline 300`, then, for the
    instructions, `--counters` without `--cycles`, one round a side, as
    `docs/measuring.md` asks. A run the deadline stops is kept and
    explained, and not run again.
- What, task 2.2, the walks:
  - The machine code before the counters: `tessera-bench --base <the
    base> --disasm --module kernels`, with `--function` for the walks
    forward, within a count, to the end and back, `find_apart` and
    `next_match`: the loops over the bytes as the base's, and every
    instruction added before and after a walk named in the record.
  - The controls, the crate's at the base, in five counts:
    - `'^regexp_(q29|host|like_q29|match_host|substring_host)$'`, the
      flags of today;
    - `'^regexp_(start|nth|match_piece)$'`, the searches from a place
      past 0, whose walk back ends at the place, and the divisions with
      their third automata;
    - `'^regexp_(word|g_path|filter_path)$'` and
      `'^regexp_(space_g|digits|filter_not_digits)$'`, no anchor, long
      and short strings;
    - `'^guard_(filter_)?refused$'`, the core's at both.
- What, task 2.5, the shared paths: the same five counts of the
  controls, against the same base, after the machine code of the paths
  the task changes: `tessera-bench --base <the base> --disasm --module
  kernels` with `--function` for the crate's search paths that the check
  of bytes enters, `find_apart`, `next_match` and the walks,
  `candidates` and `Engine::find` inlined into them, as task 2.2 lists
  them; for the find and the find from a start of the C entry points,
  the function of the masks, the filter's and the match's loops over
  their answers, `Replacement::length` and `Replacement::write`; every
  instruction added named in the record. The count of 2.2 stays as the
  walkers' evidence; this one decides the change's thresholds for the
  controls.
- What, task 3.1, the new cases, in five counts, each case beside its
  twin: `'^regexp_trim_(g|twice|utf8_g)$'`,
  `'^regexp_trim_url_(g|twice)$'`,
  `'^(regexp_word_bound(_utf8|_scripts)?|regexp_word)$'`,
  `'^regexp_word_(bound_)?absent$'` and
  `'^regexp_(anchor_branch|slash_www|q29_az|q29)$'`. Then:
  - The crate alone: the classes of `C` and of `pg_c_utf8` by
    `pg-regex-check classes` from the bench cluster; the columns `p`,
    `v` and `u`, and `s` of `bench_regexp_scripts`, written to files by
    `\copy`; two files of 1 000 lines of 900 characters of two, three
    and four bytes, none of ASCII: one drawn at random, each character
    among `é`, `ж`, `中`, `€`, `𝟘` and `😀`, by a query after
    `setseed(0.5)`, so that its order is fixed and no predictor learns
    it, as `docs/measuring.md` asks of a choice made by the data, and
    one of `é中𝟘` written 300 times, a control; and `count --lines
    --classes <file>` of the new patterns and their twins, each by the
    classes of its own case's collation as the step gives them,
    `regexp_trim_utf8_g` by those of `pg_c_utf8`, and `\y[0-9]+\y` and
    `\yphoto\y` over `s` by an `alnum` of `pg_c_utf8` over ASCII alone,
    as the step gives a pattern whose bounds alone read it, the trims by
    `--every`, the filters by `--filter`, the others by the default
    mode; and of `\Y` beside `a{0}`, by the classes of `C` over both
    files, by `--every`: under `C` both match the empty piece at every
    bound of characters there, and `\Y`'s walk back also sees one
    between the bytes of each character and tests a byte to refuse it;
    its threshold is read on the random file. Each of these counts runs
    twice over the same files, in two builds of `pg-regex-check`, as the
    last record's `crate/crate.sh` runs them, since a build that counts
    steps counts no cycles: built with `--features steps`, `count
    --steps --budget 125506000 --lines --classes <file> ...`, at the
    setting's default in the tool's unit, which says how many strings
    were given up and how many calls a batch of 64 took, and prints the
    steps and the words of all a pattern's passes, "in all ... a byte";
    and built without it, by the maintainer under `sudo`, the same
    commands without `--steps`, for the cycles; and, apart, `count
    --compile --classes <file> --pattern ...` with `--replacement` or
    `--filter`, and with no file, `--lines`, `--budget` or `--every`,
    which it refuses beside `--compile`, as `crate.sh` runs it, for the
    cycles of compiling each pattern by those classes and the memory it
    holds. The cycles a step, a unit of the budget, are the cycles a
    byte over those steps and words a byte, as the last record took
    them, beside the 17 the budget's default was set by.
  - After the counts, two timed runs, as `docs/measuring.md` asks a
    time for a change of branches and for every claim of speed, split
    so that each stays within five minutes: `cargo ab measure --base
    <the base> --family regexp --cases
    '^regexp_(trim_g|trim_url_g|word_bound|anchor_branch|q29_az|q29)$'
    --repetitions 5 --deadline 300`, and the same with `--cases
    '^regexp_word_bound_(utf8|scripts|absent)$'`, the cases of the check
    of bytes and of the rows given up; without `--counters`, five as the
    last record used, read beside the cycles: where they contradict
    them, a stop for the maintainer. A run the deadline stops is an
    outcome, kept, and not run again with fewer.
- How: release builds of PostgreSQL 19rc2 without assertions, with ICU
  and pg_pmu, the build of the last counts, named with its path in the
  record; on an idle machine, after the maintainer's word
  (`docs/measuring.md`); cycles decide, instructions beside them. Every
  case is counted with Tessera on and off; the runs without Tessera are
  the control. Each case's plan is read in `plans.txt`: a batch filter
  or projection at both sides, the new cases by the step's rows of the
  core at the base and by the crate at the end. The counters need root
  on macOS, so the maintainer runs the tool's counts of cycles.
  ClickBench and TPC-H hold no such constraint and are not run.
- Hypotheses:
  - Task 2.2: the controls within their spread and the control's move,
    and at most 1 per cent more instructions: a test or two a walk; the
    guards as at the base.
  - Task 2.5: the same for the controls, against the same base: a test
    of each answer for one given up, and no packing where none is given
    up.
  - Each new case the crate computes, in at most half of the base's
    cycles: the crate took 0.065 to 0.503 of the core's cycles in the
    cases of the last count.
  - `regexp_trim_g` within 1.5 times the cycles of `regexp_trim_twice`
    over the short strings: one call that walks the string back once
    and from each start found, against two calls tied to an end, each
    stopping in a few bytes. The trim's work grows with the string's
    length, its twin's does not, so the ratio grows with the length:
    `regexp_trim_url_g` within 3 times `regexp_trim_url_twice`, some 80
    steps of a walk back against two short walks and two calls.
  - `regexp_trim_utf8_g` within 1.1 times `regexp_trim_g`: a `\s` of
    some 25 ranges, the same walks.
  - `regexp_word_bound` within 1.2 times `regexp_word`: the same search
    of `photo`, and from each candidate a walk of a few bytes and a
    start state by the byte before.
  - `regexp_anchor_branch` within 1.3 times `regexp_slash_www`: two
    literals in place of one, and a walk from each `www.`.
  - `regexp_q29_az` as `regexp_q29`, within the control's move: the
    same automata and code.
  - `regexp_word_bound_utf8` within 1.1 times `regexp_word_bound`, as
    the C collation's: the same walks, and a check of the URL's bytes, a
    fraction of a cycle a byte, where the walks cost some hundred cycles
    a row.
  - `regexp_word_bound_scripts` within 1.03 times the base's cycles, the
    core alone: the same rows of the core, after a call of the crate a
    word that checks each string up to its first byte past ASCII and
    gives it up.
  - `regexp_word_bound_absent` within 1.1 times `regexp_word_absent`,
    the crate's cycles, not the core's: the same search of `photo`,
    which finds none, and no walk.
  - The tool tells the reasons apart as far as the crate's one error
    lets it: a first match never passes its string's own budget, so
    every answer given up of the default mode and of `--filter` is given
    up past ASCII; for `--every` the two reasons give the same
    `CallError::GaveUp`, so the tool counts them together, "past their
    own budget or past ASCII", and apart the strings past a call's
    budget. So: no string given up by `--every`, as no trim holds a
    bound and none of its strings passes its own budget; no batch in a
    second call; and, given up past ASCII by the first match, 200 000 in
    the crate's count of `\y[0-9]+\y` over `s`, every string of it; none
    in its count of `\yphoto\y` over `s`, as its search of `photo`,
    which every string passes, finds none, which task 2.1 checks; and
    none in any other count, whose strings are of ASCII or whose
    collation's `alnum` holds no character past ASCII. A count of
    `regexp_word_bound_scripts` at the base's cycles could also be a
    pattern refused: the crate's count, which compiles the pattern by
    the same classes and says how many strings it gave up, tells the two
    apart, and the case's plan in `plans.txt` names the batch node.
  - Under 17 cycles a step for every new pattern, and `\Y` within 1.1
    times the cycles a step of `a{0}` over the random file: one test of
    a byte at each mark, a branch the data decide.
  - The compiling of each new pattern within 1 ms, its automata of
    ASCII or of `pg_c_utf8`'s white space.
  - The timed run as the cycles.
- Threshold:
  - Tasks 2.2 and 2.5: the controls within their readings' spread and
    the control's move, and at most 2 per cent more instructions; the
    guards within 5 per cent of the base's cycles; no loop of the
    disassembly longer than the base's without a reason.
  - Task 3.1: each new case the crate computes in fewer cycles than at
    the base, beyond the control's move; `regexp_trim_g` at most twice
    `regexp_trim_twice`, and `regexp_trim_url_g` at most four times
    `regexp_trim_url_twice`; `regexp_trim_utf8_g` at most 1.25 times
    `regexp_trim_g`; `regexp_word_bound` at most 1.3 times
    `regexp_word`; `regexp_anchor_branch` at most 1.5 times
    `regexp_slash_www`; `regexp_q29_az` within 2 per cent of
    `regexp_q29`; `regexp_word_bound_utf8` at most 1.2 times
    `regexp_word_bound`; `regexp_word_bound_scripts` within 5 per cent
    of the base's cycles; `regexp_word_bound_absent` at most 1.2 times
    `regexp_word_absent`; no string given up by `--every` and no
    second call at the default; the strings the first match gives up
    as the hypothesis counts them; at most 17 cycles a step, and `\Y` at
    most 1.25 times `a{0}` over the random file; each compiling and each
    refusal within a tenth of a second, A4's bound; the timed run not
    against the cycles.
  - Past any of these, a stop for the maintainer's decision, with the
    crate's count of the case that passed it; but past a threshold of
    task 2.2's counts of the controls, as he decided after probe P3,
    that task first makes the copy of the search for the walkers that
    look, chosen once a call, with no new stop, and counts the controls
    again, and only a threshold passed then stops it.

## Probes

Each was a throwaway, on a quiet machine; all three ran.

- **P1, the core's answers: ran.** A file of plain SQL for `psql`,
  each statement after a comment with the answer this design expects:
  the statements of decision 5; `\yab` from the first and the second
  character; the quantified constraints `^*`, `\y+`, `(?:^a)*`, `(^)+`
  and `(?:\y)?`; `\Y` on `aé`; `a\z`, `[[:<:]a]`, `[\A]`, `[\y]`, `\b`
  and `\B`; `\A` and `\Z`; all under `"C"`, and the bounds under
  `pg_c_utf8` too. It ran on 2026-12-09 on PostgreSQL master
  (`20devel`), 19rc2 and 18.7, 96 statements: every answer is the one
  this design expects, and the three cores agree.
- **P2, the automata of the bounds: ran, under its threshold.** A test
  of the crate on a branch never merged, in a release build, built the
  engines of `\yphoto\y`, `\m[a-z]+\M`, `\y\w+\y`, `\y\w{1,20}\y`,
  `^\s+|\s+$`, `(^|/)[a-z]+`, `x(,|$)` and
  `\Ahttps?://(?:www\.)?([^/]+)/.*\Z`, by the classes of `C`, with
  their groups and as filters, the constraints read as assertions of
  `regex-syntax` as decision 2 makes them, beside twins without them;
  its threshold, a pattern past 1 ms or whose states more than double.
  The slowest compiling was query 29's pattern with its groups, a
  median of 286 µs, its twin 279 µs, and 452 µs with `\A` and `\Z` as
  assertions in place of the flags. The medians, in µs, of the probe
  and its twin with groups: `\yphoto\y` 58 and 34, `\m[a-z]+\M` 30 and
  23, `\y\w+\y` 31 and 28, `\y\w{1,20}\y` 99 and 103, `^\s+|\s+$` 52
  and 42, `(^|/)[a-z]+` 47 and 45, `x(,|$)` 66 and 61. The most states
  grew from 11 to 15 for `^\s+|\s+$`, 1.36 times, and no automaton
  grew past 1.5 times (`x(,|$)` backward and the left side of `(^|/)`,
  4 to 6). A bound splits the classes of bytes at the bytes of a word:
  `\yphoto\y` 8 to 16 classes, `\m[a-z]+\M` 3 to 9, the memory some 1.8
  and 2.2 times (1 669 to 3 065 bytes, 516 to 1 116); beside `\w`,
  which splits there already, a bound adds no class. `x(,|$)` and
  `(^|/)` keep one start state forward, as decision 3 says. So the
  bounds need no limit of their own. A bound alone reads the bytes of a
  word of ASCII, so its automata are the same under every collation; a
  bound beside `\w` takes the collation's `alnum` for the `\w`, whose
  automata under the classes of Unicode the gate pins and times
  (decision 8).
- **P3, the cost of a walk: ran, past its threshold in every shape.**
  `tessera-bench --disasm --module kernels` against the base read four
  shapes of decision 3's code on the same branch; its threshold, more
  than four instructions added a walk or a loop changed. As first
  written, the walk within of `divide::<u64>` gained two loads from the
  stack in its loop, 6 or 7 instructions came before a walk from a
  candidate or to the end, 3 after the walk back, and some 6 before and
  4 after each walk of a division. With the code of the neighbours out
  of line, every loop over the bytes changed form (`uxtw`); with the
  start state chosen by an index returned out of line, too, as the
  state of 32 bits passed out of line to the step at the end. With that
  step inline again, every loop is the base's but `divide::<u64>`'s,
  one load from the stack more (19, 28 and 32 instructions to 20, 29
  and 33); `leftmost_start` gains 5 before and 3 after, a division's
  walks 4 and 4 forward and 3 and 3 backward, and the functions grow by
  7 to 23 per cent. The maintainer took that last shape (decision 3).

## Questions for the maintainer

None is open: the maintainer answered the plan's questions on
2026-12-09, as "Decisions of the maintainer" records.

## Decisions of the maintainer

`openspec/config.yaml` asks a change's design for the maintainer's
decisions with their dates; the close leaves them out of the
capability's design.

- 2026-11-30: the work of a regular expression of `pg-regex` over one
  value is the accepted bound A4.
- 2026-12-03: regular expressions of everyday queries, by eight entries
  of the roadmap, this one among them, its uses the trim
  `regexp_replace(s, '^\s+|\s+$', '', 'g')` and the word
  `s ~ '\yword\y'`; the entry written for it takes the bounds of a
  word where the call's collation is `C` or `POSIX`, and sketches every
  collation by `Classes`; the classes of `regexp-class-escapes` taken
  under every deterministic collation, not under `C` and `POSIX`
  alone.
- 2026-12-04: the units of the crate's budget may change while the
  crate is not published.
- 2026-12-06, for `regexp-class-escapes`, whose shapes this change
  reads: the classes of a collation given by the caller as `Classes`
  through `Options`, `word` read as `alnum` and `_`; the step's builder
  of a collation's classes by the core's test of one character, over
  ASCII alone under the C character type.
- 2026-12-08: this change prepared after `regexp-class-escapes`.
- 2026-12-09, on the plan's four questions:
  1. The scope of the bounds of a word: (W2). Strings past ASCII go to
     the core, and the interface is extended in this change: the calls
     of the first match of the crate and of the C API say which strings
     they gave up, tested by Kani and by Miri. Not taken: (W1), the C
     character type alone; (W3), every collation exactly; (W0), no
     bound.
  2. The probe of `alnum` for a bound: the recommendation, no probe of
     `alnum` over Unicode outside the C character type, by its cost.
  3. The thresholds of the measurement plan, as proposed.
  4. A quantified part that holds a constraint: taken, as (Q2), if it
     is only a few more checks; decision 1 finds it so. `(^)+` with its
     groups stays refused, a quantified group that captures.
- 2026-12-09, on the four questions that followed:
  5. How the step gives `alnum` for a bound outside the C character
     type: the bit alone, `TESS_REGEX_CLASSES_ASCII`, with
     `Classes::with_ascii` in the crate, and no field of
     `TessRegexCollation` (decisions 6 and 7). Not taken: a word
     `ascii` in the description's padding; the full probe of `alnum`;
     ASCII's `alnum` with every character past ASCII given as a whole
     class; a flag of `Options`.
  6. How an answer of the first match says it was given up:
     `Captures::matched` gives `Result<bool, CallError>`, its error
     `CallError::GaveUp` for an answer given up, and `Captures::get` is
     read after `Ok(true)` alone, with a debug assertion (decision 6).
     Not taken: a state `Captures::given_up`; a batch that stops at a
     string given up. And no promise of which strings with a byte past
     ASCII are given up, with no check of the held literal made again
     (decision 4).
  7. The words of the rule "The crate computes a taken pattern" of
     regexp-functions: widened as decision 10 quotes them, by task
     1.2's pull request of contracts and designs alone. Not taken: the
     bounds under the C character type alone; a kind of its own.
  8. The thresholds of the cases of rows given up and of the bounds
     past the C character type, as the measurement plan writes them.
- 2026-12-09, after probe P3: decision 3's code takes the last shape
  P3 read, the step on the byte after the piece inline, its one load
  from the stack more in the loop of a division's walk within a count
  among it; task 2.2's counts of the controls decide by the thresholds
  he approved, within their spread, at most 2 per cent more
  instructions, the guards within 5 per cent; past one, the copy of the
  search for the walkers that look, chosen once a call, with no new
  stop.
- 2026-12-09, after task 2.2's second count: the controls' cycles
  taken as the count gave them, `regexp_host` and `regexp_like_q29`
  some 1.5 per cent above the base by their medians beside
  instructions equal to the base's or fewer in every control and the
  copy's machine code the base's, as the place of the code; no stop.
- 2026-12-09, after task 2.3's timed gate: no new pattern past 90 ms,
  the slowest `(?:^|x)\w{1,4}` at 82.5 ms; the 38 cases past 90 ms in
  that run, the same within 5 per cent at the base, a finding in the
  roadmap's "Not placed", not a stop of this change.

## Files

- `crates/pg-regex/src/parse.rs`: the constraints, the flags taken
  from the parsed pattern, the bounds' check of `alnum`, the refusals.
- `crates/pg-regex/src/automata.rs`: the assertions of the expressions,
  the walkers' start states and ends, the settled states.
- `crates/pg-regex/src/search.rs`: the starts at bounds of characters,
  the check for a byte past ASCII, the answer given up and the text of
  `CallError::GaveUp`.
- `crates/pg-regex/src/tree.rs`: the new node's arm and the head
  comment.
- `crates/pg-regex/src/model.rs`, `properties.rs`, `tests.rs`,
  `literals.rs`: the model, the property tests, the unit tests, the
  runs through a constraint.
- `crates/pg-regex/src/lib.rs`, `replace.rs`, `README.md`:
  `Classes::with_ascii`, the sizing and the write of an answer given
  up, and the documentation; `openspec/specs/pg-regex/public-api.txt`,
  the line of `Captures::matched` changed and one line more.
- `crates/pg-regex/tests/corpus.rs`, `crates/pg-regex/tests/corpus/`,
  `crates/pg-regex/tests/alloc.rs`,
  `crates/pg-regex/tests/support/gate.rs`: the corpus, the test of
  allocations and the gate's pins of the anchors under the classes of
  Unicode.
- `crates/pg-regex/fuzz/fuzz_targets/pattern.rs`: the invariant of the
  readings, a bound's exception.
- `include/tessera/text.h`, `crates/tessera-capi/src/c/regex.rs`: the
  masks of the rows given up of the find, the filter and the match, the
  answers packed, and the bit `TESS_REGEX_CLASSES_ASCII`;
  `test/installed/layouts.c`, the bit's value.
- `crates/tessera-capi/src/c/regex/proofs.rs`: the proofs by Kani of
  the masks.
- `crates/tessera-capi/tests/text.rs`: `^a|b` no longer a refused
  sample, and any other test the anchors' or the bounds' commit finds
  holding such a sample; the rows given up past ASCII; the three errors
  of the bit `TESS_REGEX_CLASSES_ASCII`.
  `crates/tessera-capi/tests/regexp_alloc.rs` and
  `crates/tessera-capi/tests/regexp_stack.rs`, the new arguments.
- `tools/pg-regex-check/src/forms.rs`, `corpus.rs`, `hand.rs`,
  `compare.rs`; `count.rs`, the strings given up of its calls, packed as
  the C entry points pack them, and the classes over ASCII alone of a
  pattern whose bounds alone read `alnum`, which `classes.rs` cuts from a
  file of classes and `main.rs` gives it.
- `kernels/regexp.c`: the scan of a bound, the classes over ASCII
  alone, the rows given up of every call given to the core.
- `test/tessera_kernels_module_test.c`, `test/sql/kernels_module.sql`,
  `test/sql/types.sql`, `test/sql/source_scan.sql` and their expected
  files.
- `tools/tessera-crosscheck/src/generate.rs` and its README.
- `bench/pg/regexp.sql`, `bench/pg/README.md`.
- `docs/limitations.md`, `docs/kernels.md`.

## Tests

- The crate: `forms_refused` and `limits` in
  `crates/pg-regex/src/tests.rs` with the new reasons and places, and
  new unit tests of the anchors of today and of the six patterns of
  decision 2, of the forms taken, of the bounds refused and of
  `a_bound_by_other_classes`; the gate `the_classes_of_unicode` with
  anchors; the walks with assertions and the settled states in
  `automata.rs`; the starts of `\Y` in `search.rs`; the property tests
  against the model drawing constraints; `the_world_of_constraints`,
  `the_list_written_by_hand` and the worlds of refusals in
  `crates/pg-regex/tests/corpus.rs`; the test of allocations; the fuzz
  target.
- The tool: the recognizer's and the generator's tests in
  `tools/pg-regex-check/src/forms.rs`; the count's tests in
  `tools/pg-regex-check/src/count.rs`, its split and its tally of a
  batch with strings given up among strings answered; `compare` in CI
  on 18, 19 and master, and every night under ICU and libc.
- The step: `tessera_test_kernels_module_regexp_constraints()` of the
  kernels' test module, the rows; the turns of the probe its bounds
  take, read by `regexp_class_compiled` in `regexp_class_tries` of
  `tessera_test_kernels_module_regexp_classes(:'kernels_module')`; the
  spec's marks in `test/sql/types.sql` and `test/sql/source_scan.sql`;
  the check of builds with assertions.
- The entry points: the proofs by Kani of the masks and of the answers
  packed in `crates/tessera-capi/src/c/regex/proofs.rs`, with the unit
  tests of the same function; `regexp_calls_within_a_budget`,
  `regexp_from_a_start_given_up_and_not_finished` and `classes_refused`
  in `crates/tessera-capi/tests/text.rs`, under CI's strict Miri too;
  the tests of too little room with the new masks.
- The crosscheck's test of the patterns drawn, and its runs.
