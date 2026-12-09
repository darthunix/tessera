//! Any text as a pattern and a replacement, and any bytes as a batch of
//! strings, the pattern compiled with its groups, and without them for a
//! test of a match, each of four readings: with no class given and with
//! regard to case; by the classes of `C`; by them and the rows of `C`
//! without regard to case; and by classes and rows drawn from the
//! replacement's characters, the rows for the pattern's characters and
//! ASCII. Rows drawn from the replacement's characters, three a row, make
//! `Cases` only where they ascend; ranges drawn from them, two a range,
//! the ranges of each class in turn, make `Classes` only where they
//! ascend apart, and the classes read are those ranges sorted and joined.
//! The crate must not panic; a refusal's place lies within the pattern; a
//! pattern taken with its groups is taken without them unless it passes a
//! limit, and one refused without them for its form is refused with them;
//! a pattern taken with no class is taken alike by classes, and one
//! refused by classes for its form is refused with none; read without
//! regard to case or by other classes, a pattern is taken and refused as
//! by the classes of `C` with regard to case but for the bounds of memory
//! of its automata and of its ranges, and, by other classes, for a bound
//! of a word, refused where their `alnum` among the characters of ASCII
//! is not the letters and digits; a string given up, by drawn classes
//! whose `alnum` holds characters past ASCII, holds a byte past ASCII, and
//! one with such a byte answered by them has no match, where the model's
//! words of ASCII are not PostgreSQL's; the sizing and the write of an
//! answer given up fail, and those of the answers kept, packed, hold what
//! follows; each answer of a batch is the
//! string's alone, its bounds within the string, between characters over
//! UTF-8, and each group's within its match; the work of a call stays
//! within the bound the crate promises; the replaced strings fill the
//! length given first, keeping the text around each match, and over valid
//! UTF-8 they are the model's replacement of the answers; each call is
//! charged the work it did, and the write the steps of its sizing; over
//! short strings of valid UTF-8 the answers are the model's; and every
//! match of each string, from a start in characters drawn from the
//! replacement's bytes, two a string, over every character, the end and
//! two past it, lies within the string after the one before it, within
//! the bound of every match, and over short strings of valid UTF-8 is the
//! model's, or the first ones of a string given up; from 0, the first is
//! the batch's answer, and from the start, the answer of the string's
//! batch from it, within the bound of a batch and a step a byte. Every
//! match is replaced too, in the two calls a caller makes, one that
//! counts the bytes and one that copies them within the steps the first
//! took: both give the same pieces and the same error, their work is the
//! search's and the replacement's, the string given up only past a
//! budget or past ASCII; and the string is the one rebuilt from the
//! matches found, each replaced as the batch's write replaces it, and over
//! short strings of valid UTF-8 the model's.
#![no_main]

use libfuzzer_sys::fuzz_target;
use pg_regex::count::{
    Count, bound, counted, every_bound, every_replacement_bound, replacement_bound,
};
use pg_regex::model::Model;
use pg_regex::{
    CallError, Captures, Cases, Class, Classes, Options, Refusal, RefusalKind, Regex, Replacement,
};

/// The model is slow: it judges strings of up to this many characters,
/// enough to reach past the first word of the scratch area.
const MODEL_CHARS: usize = 80;

/// The strings of a batch, at most.
const STRINGS: usize = 8;

/// The rebuilt string writes the whole string for each match: it is
/// checked over strings of up to this many bytes.
const REBUILT_BYTES: usize = 256;

/// The bytes after `data`'s first, as many as that byte says, and the
/// rest. A first byte of 255 is followed by two more, a longer length,
/// so that patterns past the limit of characters and strings of many
/// words of the scratch area are reached, and short ones stay common.
fn take(data: &[u8]) -> (&[u8], &[u8]) {
    let (length, rest) = match data {
        [] => return (&[], &[]),
        [255, high, low, rest @ ..] => (usize::from(u16::from_be_bytes([*high, *low])), rest),
        [length, rest @ ..] => (usize::from(*length), rest),
    };
    rest.split_at(length.min(rest.len()))
}

/// An answer as the model gives one: the match, then each group; none
/// for an answer given up too, which the checks tell apart first.
fn pieces(answer: &Captures, groups: usize) -> Option<Vec<Option<(usize, usize)>>> {
    (answer.matched() == Ok(true)).then(|| {
        (0..=groups)
            .map(|index| answer.get(index).map(|range| (range.start, range.end)))
            .collect()
    })
}

/// The rows of the pattern's characters and of ASCII but U+0000,
/// ascending, each with the cases `case` gives it by its place.
fn rows(pattern: &str, case: impl Fn(usize, char) -> (char, char)) -> Vec<(char, char, char)> {
    let mut chars: Vec<char> = pattern.chars().chain('\u{1}'..='\u{7f}').collect();
    chars.sort_unstable();
    chars.dedup();
    chars
        .into_iter()
        .enumerate()
        .map(|(place, c)| {
            let (lower, upper) = case(place, c);
            (c, lower, upper)
        })
        .collect()
}

/// The nine classes, in the order of [`Class`].
const NINE: [Class; 9] = [
    Class::Alnum,
    Class::Alpha,
    Class::Digit,
    Class::Graph,
    Class::Lower,
    Class::Print,
    Class::Punct,
    Class::Space,
    Class::Upper,
];

/// The ranges of the characters of ASCII but U+0000 that `test` accepts.
fn ascii_ranges(test: impl Fn(char) -> bool) -> Vec<(char, char)> {
    let mut ranges: Vec<(char, char)> = Vec::new();
    for c in ('\u{1}'..='\u{7f}').filter(|&c| test(c)) {
        match ranges.last_mut() {
            Some(last) if u32::from(last.1) + 1 == u32::from(c) => last.1 = c,
            _ => ranges.push((c, c)),
        }
    }
    ranges
}

/// The nine classes of `C`, by PostgreSQL's table of ASCII.
fn c_classes() -> [Vec<(char, char)>; 9] {
    [
        ascii_ranges(|c| c.is_ascii_alphanumeric()),
        ascii_ranges(|c| c.is_ascii_alphabetic()),
        ascii_ranges(|c| c.is_ascii_digit()),
        ascii_ranges(|c| c.is_ascii_graphic()),
        ascii_ranges(|c| c.is_ascii_lowercase()),
        ascii_ranges(|c| c.is_ascii_graphic() || c == ' '),
        ascii_ranges(|c| c.is_ascii_punctuation()),
        ascii_ranges(|c| matches!(c, '\t'..='\r' | ' ')),
        ascii_ranges(|c| c.is_ascii_uppercase()),
    ]
}

/// The classes of `ranges`, each given.
fn given(ranges: &[Vec<(char, char)>; 9]) -> Classes<'_> {
    NINE.iter()
        .zip(ranges)
        .fold(Classes::new(), |classes, (&class, ranges)| {
            classes
                .with(class, ranges)
                .expect("ranges ascending and apart")
        })
}

/// Whether `ranges` are ascending and apart, as `Classes::with` asks.
fn apart(ranges: &[(char, char)]) -> bool {
    ranges.iter().all(|&(first, last)| first <= last)
        && ranges.windows(2).all(|pair| pair[0].1 < pair[1].0)
}

/// Whether `ranges`, sorted and joined where they overlap, hold among the
/// characters of ASCII the letters and the digits and no other, compared
/// as characters, whatever they hold past ASCII: the `alnum` by which the
/// crate takes a bound of a word.
fn ascii_words(ranges: &[(char, char)]) -> bool {
    let mut touching: Vec<(char, char)> = Vec::new();
    for &(first, last) in ranges {
        match touching.last_mut() {
            Some(before) if u32::from(before.1) + 1 >= u32::from(first) => {
                before.1 = before.1.max(last);
            }
            _ => touching.push((first, last)),
        }
    }
    let ascii: Vec<(char, char)> = touching
        .iter()
        .filter(|(first, _)| first.is_ascii())
        .map(|&(first, last)| (first, last.min('\u{7f}')))
        .collect();
    ascii == [('0', '9'), ('A', 'Z'), ('a', 'z')]
}

/// Whether a refusal is of a bound of a word for its `alnum`.
fn bound_refused(compiled: &Result<Regex, Refusal>) -> bool {
    compiled.as_ref().is_err_and(|refusal| {
        refusal.kind() == RefusalKind::Form && refusal.reason().starts_with("a bound of a word")
    })
}

/// Whether a refusal is for a bound of memory, of the automata or of the
/// ranges, the limits a pattern read without regard to case or by other
/// classes may meet alone.
fn past_memory(compiled: &Result<Regex, Refusal>) -> bool {
    compiled.as_ref().is_err_and(|refusal| {
        refusal.kind() == RefusalKind::Limit
            && (refusal.reason().starts_with("automata") || refusal.reason().starts_with("ranges"))
    })
}

fuzz_target!(|data: &[u8]| {
    let (pattern, rest) = take(data);
    let (replacement_bytes, mut rest) = take(rest);
    let pattern = String::from_utf8_lossy(pattern);
    let replacement = String::from_utf8_lossy(replacement_bytes);
    let mut haystacks = Vec::new();
    while !rest.is_empty() && haystacks.len() < STRINGS {
        let (hay, after) = take(rest);
        haystacks.push(hay);
        rest = after;
    }
    // Rows of the replacement's characters, three a row: cases only where
    // they ascend strictly.
    let drawn: Vec<char> = replacement.chars().collect();
    let loose: Vec<_> = drawn
        .as_chunks::<3>()
        .0
        .iter()
        .map(|&[c, lower, upper]| (c, lower, upper))
        .collect();
    let ascending = loose.windows(2).all(|pair| pair[0].0 < pair[1].0);
    assert_eq!(Cases::new(&loose).is_some(), ascending, "{loose:?}");
    let ascii = rows(&pattern, |_, c| {
        (c.to_ascii_lowercase(), c.to_ascii_uppercase())
    });
    let other = rows(&pattern, |place, c| match drawn.len() {
        0 => (c, c),
        count => (drawn[2 * place % count], drawn[(2 * place + 1) % count]),
    });
    // Ranges of the replacement's characters, two a range, to each class
    // in turn: `Classes` only where they ascend apart; read sorted and
    // joined.
    let mut joined: [Vec<(char, char)>; 9] = Default::default();
    for (at, &[first, last]) in drawn.as_chunks::<2>().0.iter().enumerate() {
        joined[at % 9].push((first, last));
    }
    for (class, ranges) in NINE.iter().zip(&mut joined) {
        let taken = Classes::new().with(*class, ranges).is_some();
        assert_eq!(taken, apart(ranges), "{ranges:?}");
        for range in ranges.iter_mut() {
            *range = (range.0.min(range.1), range.0.max(range.1));
        }
        ranges.sort_unstable();
        ranges.dedup_by(|next, last| {
            let overlap = next.0 <= last.1;
            if overlap {
                last.1 = last.1.max(next.1);
            }
            overlap
        });
    }
    let c = c_classes();
    let of_c = Options::new().classes(given(&c));
    let readings = [
        Options::new(),
        of_c,
        of_c.case_insensitive(Cases::new(&ascii).expect("rows ascending")),
        Options::new()
            .classes(given(&joined))
            .case_insensitive(Cases::new(&other).expect("rows ascending")),
    ];
    let compiled = readings.map(|options| {
        (
            Regex::with_options(&pattern, options),
            Regex::with_options(&pattern, options.without_groups(true)),
        )
    });
    let [(plain, plain_tested), (by_c, by_c_tested), ..] = &compiled;
    for (none, given) in [(plain, by_c), (plain_tested, by_c_tested)] {
        // A pattern taken with no class reads none, and is read alike by
        // classes; refused by classes for its form, it is refused with
        // none, which takes fewer forms.
        if none.is_ok() {
            assert_eq!(
                given.as_ref().map(Regex::groups).ok(),
                none.as_ref().map(Regex::groups).ok(),
                "{pattern:?}"
            );
        }
        if given
            .as_ref()
            .is_err_and(|refusal| refusal.kind() == RefusalKind::Form)
        {
            assert!(none.is_err(), "{pattern:?}");
        }
    }
    for ((options, (compiled, tested)), at) in readings.into_iter().zip(&compiled).zip(0..) {
        // Read without regard to case by rows that hold each character, or
        // by other classes each given, a pattern is taken and refused as by
        // the classes of `C` with regard to case, but for the bounds of
        // memory of its automata and of its ranges; and, by other classes
        // whose `alnum` is not the letters and digits of ASCII, for a bound
        // of a word, which the classes of `C` take.
        let other_words = at == 3 && !ascii_words(&joined[0]);
        for (folded, plain) in [(compiled, by_c), (tested, by_c_tested)] {
            if other_words && bound_refused(folded) {
                continue;
            }
            if at >= 2 && !past_memory(folded) && !past_memory(plain) {
                assert_eq!(
                    folded.as_ref().map(Regex::groups).err(),
                    plain.as_ref().map(Regex::groups).err(),
                    "{pattern:?}"
                );
            }
        }
        if let Err(refusal) = &compiled {
            assert!(refusal.place() <= pattern.len());
        }
        // Without its groups a pattern is refused for its form only where
        // it is refused with them; past a limit, as of memory, it may be
        // alone.
        if let Err(refusal) = &tested {
            assert!(refusal.place() <= pattern.len());
            assert!(
                refusal.kind() != RefusalKind::Form || compiled.is_err(),
                "{pattern:?}"
            );
        }
        if let Ok(regex) = &compiled {
            let model = Model::with_options(&pattern, options)
                .expect("the model takes what the crate takes");
            check(
                regex,
                &model,
                &pattern,
                &replacement,
                replacement_bytes,
                &haystacks,
            );
        }
        if let Ok(regex) = &tested {
            assert_eq!(regex.groups(), 0);
            let model = Model::with_options(&pattern, options.without_groups(true))
                .expect("the model takes what the crate takes");
            check(
                regex,
                &model,
                &pattern,
                &replacement,
                replacement_bytes,
                &haystacks,
            );
        }
    }
});

/// The start of the string `index` of a batch, `hay`, in its characters
/// as the crate counts them: two bytes of `drawn` for each string, 0 past
/// its end, taken modulo the characters and three, so that a start falls
/// on any character, the string's end and two past it. `drawn` is the
/// replacement's bytes, so that the inputs keep their form.
fn drawn_start(drawn: &[u8], index: usize, hay: &[u8]) -> usize {
    let chars = hay.iter().filter(|&&byte| byte & 0xc0 != 0x80).count();
    let value = match drawn.get(2 * index..2 * index + 2) {
        Some(&[high, low]) => usize::from(u16::from_be_bytes([high, low])),
        _ => 0,
    };
    value % (chars + 3)
}

/// The checks of one compiled pattern over the batch, `drawn` the bytes
/// the starts of every match are drawn from.
fn check(
    regex: &Regex,
    model: &Model,
    pattern: &str,
    replacement: &str,
    drawn: &[u8],
    haystacks: &[&[u8]],
) {
    let longest = haystacks.iter().map(|hay| hay.len()).max().unwrap_or(0);
    let mut scratch = vec![u64::MAX; Regex::scratch_words(longest)];
    let mut answers = vec![Captures::default(); haystacks.len()];
    let mut budget = u64::MAX;
    let (done, work) =
        counted(|| regex.find_batch(haystacks, &mut scratch, &mut answers, &mut budget));
    assert_eq!(done, Ok(haystacks.len()), "room enough");
    assert_eq!(u64::MAX - budget, work.steps + work.words);
    let most = bound(regex, haystacks);
    assert!(
        work.steps <= most.steps && work.words <= most.words,
        "{work:?} past {most:?}"
    );

    let replacing = Replacement::new(replacement);
    // A string given up holds a byte past ASCII, and is given up alone,
    // as its decision is made before its first walk; its answer is sized
    // and written by no call. The answers kept, packed, are. Alone, as in
    // the batch, only because a batch of at most `STRINGS`, 8, never drops
    // the check of the held literal, which `Regex::answer_each` drops past
    // its first sixteen strings: past them the batch could give up a
    // string that alone is answered with no match.
    for (hay, answer) in haystacks.iter().zip(&answers) {
        if answer.matched().is_err() {
            assert!(!hay.is_ascii(), "a string of ASCII given up");
            let alone = regex.find(hay, &mut vec![0; scratch.len()], &mut { u64::MAX });
            assert_eq!(alone, Err(CallError::GaveUp));
            assert_eq!(
                replacing.length(&[hay], &[*answer], &mut { u64::MAX }),
                Err(CallError::GaveUp)
            );
            let mut room = [0; 8];
            let written = replacing.write(&[hay], &[*answer], 0, &mut room, &mut [0], &mut 64);
            assert_eq!(written, Err(CallError::GaveUp));
        }
    }
    let (kept, kept_answers): (Vec<&[u8]>, Vec<Captures>) = haystacks
        .iter()
        .zip(&answers)
        .filter(|(_, answer)| answer.matched().is_ok())
        .unzip();
    let mut sizing = u64::MAX;
    let (length, measured) = replacing
        .length(&kept, &kept_answers, &mut sizing)
        .expect("an answer a string");
    assert_eq!(measured, kept.len());
    let steps = u64::MAX - sizing;
    let mut buffer = vec![0; length];
    let mut ends = vec![0; kept.len()];
    let mut writing = steps;
    let (done, work) = counted(|| {
        replacing.write(
            &kept,
            &kept_answers,
            length,
            &mut buffer,
            &mut ends,
            &mut writing,
        )
    });
    done.expect("a buffer of the length and the sizing's steps");
    assert_eq!((work.steps, writing), (steps, 0));
    let most = replacement_bound(&replacing, kept.len(), length);
    assert!(
        work.steps <= most && work.words == 0,
        "{work:?} past {most}"
    );
    assert_eq!(ends.last().copied().unwrap_or(0), length);

    // Each string alone, over a clean scratch area, as the batch over
    // one full of ones.
    let mut alone = vec![0; scratch.len()];
    let mut start = 0;
    for ((hay, answer), &end) in kept.iter().zip(&kept_answers).zip(&ends) {
        assert!(start <= end);
        let replaced = &buffer[start..end];
        let text = std::str::from_utf8(hay).ok();
        alone.fill(0);
        assert_eq!(regex.find(hay, &mut alone, &mut { u64::MAX }), Ok(*answer));
        assert!(answer.get(regex.groups() + 1).is_none());
        if let Some(whole) = answer.get(0) {
            assert!(whole.start <= whole.end && whole.end <= hay.len());
            // Every group of a pattern the crate takes takes part in a
            // match; over UTF-8 each bound lies between characters.
            for group in 0..=regex.groups() {
                let piece = answer.get(group).expect("a piece of each group");
                assert!(whole.start <= piece.start && piece.start <= piece.end);
                assert!(piece.end <= whole.end);
                if let Some(text) = text {
                    assert!(text.is_char_boundary(piece.start) && text.is_char_boundary(piece.end));
                }
            }
            // The text around the match is kept.
            let (before, after) = (&hay[..whole.start], &hay[whole.end..]);
            assert!(replaced.len() >= before.len() + after.len());
            assert!(replaced.starts_with(before) && replaced.ends_with(after));
        } else {
            assert_eq!(replaced, *hay);
        }
        if let Some(text) = text {
            let found = pieces(answer, regex.groups());
            // The model's replacement of the crate's answer, at any
            // length: the writer does not look at the encoding, so valid
            // strings reach all its ways.
            let expected = Model::replaced(text, found.as_deref(), replacement);
            assert_eq!(
                replaced,
                expected.as_bytes(),
                "{pattern:?} {replacement:?} on {text:?}"
            );
            // The strings a `text` holds: valid UTF-8 without U+0000.
            if model.gives_up(text) {
                assert_eq!(found, None, "{pattern:?} on {text:?}");
            } else if !text.contains('\0') && text.chars().count() <= MODEL_CHARS {
                assert_eq!(found, model.find(text), "{pattern:?} on {text:?}");
            }
        }
        start = end;
    }

    for (index, (hay, answer)) in haystacks.iter().zip(&answers).enumerate() {
        // From 0, the first match is the batch's answer: the walks of a
        // first search are within the string's budget, so none is given
        // up past it.
        let mut scratch = vec![u64::MAX; Regex::scratch_words(hay.len())];
        let mut budget = u64::MAX;
        let first = regex
            .matches(hay, 0, &mut scratch, &mut budget)
            .next_match();
        let matched = answer.matched().map(|matched| matched.then_some(*answer));
        assert_eq!(first, matched);
        let start = drawn_start(drawn, index, hay);
        every(regex, model, pattern, &replacing, replacement, hay, start);
    }
}

/// The checks of every match of `hay` from its character `start`, and of
/// the string with every match replaced by `replacing`, read from
/// `replacement`.
fn every(
    regex: &Regex,
    model: &Model,
    pattern: &str,
    replacing: &Replacement,
    replacement: &str,
    hay: &[u8],
    start: usize,
) {
    let mut scratch = vec![u64::MAX; Regex::scratch_words(hay.len())];
    let mut budget = u64::MAX;
    let mut found = Vec::new();
    let (error, work) = counted(|| {
        let mut matches = regex.matches(hay, start, &mut scratch, &mut budget);
        loop {
            match matches.next_match() {
                Ok(Some(captures)) => found.push(captures),
                Ok(None) => break None,
                Err(error) => break Some(error),
            }
        }
    });
    // With room enough and no budget of a call, only the string's own
    // budget, or a byte past ASCII of a pattern whose bounds read an
    // `alnum` past it, gives it up.
    assert!(matches!(error, None | Some(CallError::GaveUp)), "{error:?}");
    // The first match alone from the start, by a batch of the string: the
    // first of every match, which is never given up.
    let mut first = [Captures::default()];
    let mut room = vec![u64::MAX; Regex::scratch_words(hay.len())];
    let (done, alone) =
        counted(|| regex.find_batch_from(&[hay], start, &mut room, &mut first, &mut { u64::MAX }));
    assert_eq!(done, Ok(1));
    // A string given up before its first walk: by both, with no match.
    match first[0].matched() {
        Ok(matched) => assert_eq!(matched.then_some(first[0]), found.first().copied()),
        Err(given_up) => assert_eq!((found.len(), error), (0, Some(given_up))),
    }
    let most = bound(regex, &[hay]);
    assert!(
        alone.steps <= most.steps + hay.len() as u64 && alone.words <= most.words,
        "{alone:?} past {most:?}"
    );
    assert_eq!(u64::MAX - budget, work.steps + work.words);
    let most = every_bound(regex, hay.len(), found.len());
    assert!(
        work.steps <= most.steps && work.words <= most.words,
        "{work:?} past {most:?}"
    );
    let text = std::str::from_utf8(hay).ok();
    // Each match at or after the place of its search: the end of the one
    // before it, a byte further at least after an empty one.
    let mut place = 0;
    for captures in &found {
        let whole = captures.get(0).expect("a match");
        assert!(place <= whole.start && whole.start <= whole.end && whole.end <= hay.len());
        for group in 0..=regex.groups() {
            let piece = captures.get(group).expect("a piece of each group");
            assert!(whole.start <= piece.start && piece.start <= piece.end);
            assert!(piece.end <= whole.end);
            if let Some(text) = text {
                assert!(text.is_char_boundary(piece.start) && text.is_char_boundary(piece.end));
            }
        }
        place = whole.end + usize::from(whole.is_empty());
    }
    if let Some(text) = text
        && !text.contains('\0')
        && text.chars().count() <= MODEL_CHARS
    {
        let expected = if model.gives_up(text) {
            Vec::new()
        } else {
            model.matches(text, start)
        };
        let found: Vec<_> = found
            .iter()
            .filter_map(|captures| pieces(captures, regex.groups()))
            .collect();
        let given = found.len().min(expected.len());
        match error {
            None => assert_eq!(found, expected, "{pattern:?} on {text:?} from {start}"),
            Some(_) => assert_eq!(found[..], expected[..given], "{pattern:?} on {text:?}"),
        }
    }

    // Every match replaced: one call counts the bytes, the other copies
    // them within the steps the first took, over the scratch area it left.
    let mut length = 0;
    let mut counting = u64::MAX;
    let (sized, replaced) = counted(|| {
        replacing.replace_every(regex, hay, start, &mut scratch, &mut counting, |piece| {
            length += piece.len();
        })
    });
    assert_eq!(u64::MAX - counting, replaced.steps + replaced.words);
    let mut copying = u64::MAX - counting;
    let mut copied = Vec::with_capacity(length);
    let again = replacing.replace_every(regex, hay, start, &mut scratch, &mut copying, |piece| {
        copied.extend_from_slice(piece);
    });
    assert_eq!((again, copying, copied.len()), (sized, 0, length));
    // The replacement's own budget gives the string up only where the
    // matches found do not fit it; else the work is the search's, a step a
    // match and a part, and a step a byte given.
    let each = replacement_bound(replacing, 1, 0);
    let most = every_replacement_bound(replacing, hay.len());
    if found.len() as u64 * each <= most {
        assert_eq!(sized.err(), error, "{pattern:?} {replacement:?}");
        let expected = Count {
            steps: work.steps + replacement_bound(replacing, found.len(), length),
            words: work.words,
        };
        assert_eq!(replaced, expected);
    } else {
        assert_eq!(sized, Err(CallError::GaveUp), "{pattern:?} {replacement:?}");
        assert!(replaced.steps <= work.steps + most + length as u64);
        assert!(replaced.words <= work.words);
    }
    if sized.is_err() {
        return;
    }
    if hay.len() <= REBUILT_BYTES {
        // The string rebuilt from the matches found: the bytes between
        // them, and each match's replacement, which the batch's write gives
        // between the bytes before the match and those after it.
        let mut rebuilt = Vec::new();
        let mut at = 0;
        for captures in &found {
            let whole = captures.get(0).expect("a match");
            rebuilt.extend_from_slice(&hay[at..whole.start]);
            let (one, _) = replacing
                .length(&[hay], &[*captures], &mut { u64::MAX })
                .expect("a slot");
            let mut alone = vec![0; one];
            replacing
                .write(&[hay], &[*captures], one, &mut alone, &mut [0], &mut {
                    u64::MAX
                })
                .expect("a buffer of the length");
            rebuilt.extend_from_slice(&alone[whole.start..one - (hay.len() - whole.end)]);
            at = whole.end;
        }
        rebuilt.extend_from_slice(&hay[at..]);
        assert_eq!(copied, rebuilt, "{pattern:?} {replacement:?}");
    }
    if let Some(text) = text
        && !text.contains('\0')
        && text.chars().count() <= MODEL_CHARS
    {
        let expected = if model.gives_up(text) {
            text.to_string()
        } else {
            model.replace_every(text, start, replacement)
        };
        assert_eq!(
            copied,
            expected.as_bytes(),
            "{pattern:?} {replacement:?} on {text:?} from {start}"
        );
    }
}
