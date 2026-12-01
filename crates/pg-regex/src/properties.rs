//! Property tests: the crate against the model, over patterns of the
//! forms and strings drawn past the small worlds of the corpus.

use proptest::prelude::*;

use crate::model::Model;
use crate::{RefusalKind, Regex};

/// An atom with no group, its quantifier, or none.
fn piece() -> impl Strategy<Value = String> {
    let atom = prop_oneof![
        Just("a"),
        Just("b"),
        Just("é"),
        Just("😀"),
        Just("."),
        Just("[^a]"),
        Just("[^é]"),
        Just("[^😀]"),
        Just("[ab]"),
        Just("[a-c]"),
        Just("\\."),
        Just("\\n"),
    ];
    let quantifier = prop_oneof![
        Just(""),
        Just(""),
        Just("?"),
        Just("*"),
        Just("+"),
        Just("{2}"),
        Just("{0,2}"),
        Just("{1,}"),
    ];
    (atom, quantifier).prop_map(|(atom, quantifier)| format!("{atom}{quantifier}"))
}

/// A part with no group that captures: pieces, groups that do not capture
/// and `|` inside them, quantified or not.
fn plain() -> impl Strategy<Value = String> {
    piece().prop_recursive(2, 4, 2, |inner| {
        let sequence = prop::collection::vec(inner, 1..3).prop_map(|parts| parts.concat());
        let quantifier = prop_oneof![Just(""), Just("?"), Just("*"), Just("{1,2}")];
        prop_oneof![
            (sequence.clone(), quantifier.clone()).prop_map(|(body, q)| format!("(?:{body}){q}")),
            (sequence.clone(), sequence, quantifier)
                .prop_map(|(left, right, q)| format!("(?:{left}|{right}){q}")),
        ]
    })
}

/// A part that may hold groups that capture: plain parts, groups that
/// capture, and groups that do not capture around them, never quantified.
fn capturing() -> impl Strategy<Value = String> {
    plain().prop_recursive(3, 8, 3, |inner| {
        let sequence = prop::collection::vec(inner, 1..3).prop_map(|parts| parts.concat());
        prop_oneof![
            3 => sequence.clone().prop_map(|body| format!("({body})")),
            1 => sequence.clone().prop_map(|body| format!("(?:{body})")),
            1 => sequence,
        ]
    })
}

/// A pattern of the forms: one or more parts, with or without anchors.
/// The sizes keep patterns short, some 55 characters, with a group that
/// captures in three of four: a pattern past a bound of memory is rare,
/// and a test of 256 patterns takes about a second.
fn pattern() -> impl Strategy<Value = String> {
    (
        any::<bool>(),
        prop::collection::vec(capturing(), 1..3),
        any::<bool>(),
    )
        .prop_map(|(start, parts, end)| {
            format!(
                "{}{}{}",
                if start { "^" } else { "" },
                parts.concat(),
                if end { "$" } else { "" }
            )
        })
}

/// A string of characters of one to four bytes, newlines among them.
fn text() -> impl Strategy<Value = String> {
    prop::collection::vec(
        prop_oneof![
            Just('a'),
            Just('b'),
            Just('c'),
            Just('é'),
            Just('€'),
            Just('😀'),
            Just('\n'),
            Just('.'),
        ],
        0..64,
    )
    .prop_map(|chars| chars.into_iter().collect())
}

/// A long string over few letters, where a concatenation's right side
/// is tried from many candidates and its walks run past their budget.
fn long_text() -> impl Strategy<Value = String> {
    prop::collection::vec(prop_oneof![Just('a'), Just('b'), Just('é')], 64..200)
        .prop_map(|chars| chars.into_iter().collect())
}

/// A string, short of many letters in three of four, long of few in one.
fn any_text() -> impl Strategy<Value = String> {
    prop_oneof![3 => text(), 1 => long_text()]
}

/// A replacement of escapes, characters and a `\` at the end or not.
fn replacement() -> impl Strategy<Value = String> {
    prop::collection::vec(
        prop_oneof![
            Just(r"\1"),
            Just(r"\2"),
            Just(r"\9"),
            Just(r"\&"),
            Just(r"\\"),
            Just(r"\0"),
            Just(r"\x"),
            Just(r"\é"),
            Just("\\"),
            Just("a"),
            Just("é"),
            Just("1"),
        ],
        0..6,
    )
    .prop_map(|parts| parts.concat())
}

/// The string the crate writes for `text`, alone, and its length asked
/// first.
fn replaced(regex: &Regex, replacement: &crate::Replacement, text: &str) -> String {
    let haystacks = [text.as_bytes()];
    let mut scratch = vec![0; Regex::scratch_words(text.len())];
    let mut answers = [crate::Captures::default()];
    regex
        .find_batch(&haystacks, &mut scratch, &mut answers)
        .expect("a scratch area of the string's size");
    let length = replacement
        .length(&haystacks, &answers)
        .expect("an answer a string");
    let mut buffer = vec![0; length];
    replacement
        .write(&haystacks, &answers, &mut buffer, &mut [0])
        .expect("a buffer of the length");
    String::from_utf8(buffer).expect("UTF-8 from UTF-8")
}

/// The crate's answer as the model gives one: the match, then each group.
fn answer(regex: &Regex, text: &str) -> Option<Vec<Option<(usize, usize)>>> {
    let mut scratch = vec![0; Regex::scratch_words(text.len())];
    let captures = regex
        .find(text.as_bytes(), &mut scratch)
        .expect("a scratch area of the string's size");
    captures.matched().then(|| {
        (0..=regex.groups())
            .map(|index| captures.get(index).map(|range| (range.start, range.end)))
            .collect()
    })
}

/// The compiled pattern, or none when it is past a limit, rare at these
/// sizes; a refusal of form fails, as the generator makes only patterns of
/// the forms.
fn compiled(pattern: &str) -> Result<Option<Regex>, TestCaseError> {
    match Regex::new(pattern) {
        Ok(regex) => Ok(Some(regex)),
        Err(refusal) => {
            prop_assert_eq!(
                refusal.kind(),
                RefusalKind::Limit,
                "{:?}: {}",
                pattern,
                refusal
            );
            Ok(None)
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 256, ..ProptestConfig::default() })]

    /// The crate gives the model's answer, which is PostgreSQL's rule,
    /// with the right sides' automata forward and without them.
    #[test]
    fn the_crate_answers_as_the_model(
        pattern in pattern(),
        texts in prop::collection::vec(any_text(), 1..4),
        replacement in replacement(),
    ) {
        let Some(regex) = compiled(&pattern)? else {
            return Ok(());
        };
        let model = Model::new(&pattern).expect("the model takes what the crate takes");
        let replacing = crate::Replacement::new(&replacement);
        let two_walks = regex.clone().without_forwards();
        for text in &texts {
            let found = model.find(text);
            prop_assert_eq!(answer(&regex, text), found.clone(), "{:?} on {:?}", pattern, text);
            prop_assert_eq!(answer(&two_walks, text), found.clone(), "{:?} by two walks on {:?}", pattern, text);
            prop_assert_eq!(
                replaced(&regex, &replacing, text),
                Model::replaced(text, found.as_deref(), &replacement),
                "{:?} {:?} on {:?}", pattern, replacement, text
            );
        }
    }

    /// A batch gives each string the answer of a call over it alone, its
    /// scratch area left as earlier strings left it, and its work stays
    /// within the bound; in half the batches sixteen strings that pass
    /// every check the engine can make come first, so the batch drops its
    /// check for the strings drawn: the common start of the literals a
    /// match begins with, the literal every match holds, and the one it
    /// holds past that start.
    #[test]
    fn a_batch_answers_each_string_alone(pattern in pattern(), drawn in prop::collection::vec(any_text(), 0..8), first in 0..2usize) {
        let Some(regex) = compiled(&pattern)? else {
            return Ok(());
        };
        let node = crate::parse::parse(&pattern).expect("taken").node;
        let prefix = crate::literals::prefix(&crate::automata::hir(&node));
        // Bytes, as the common start may end inside a character.
        let passing = [
            &prefix[..],
            crate::literals::held(&node, b"").unwrap_or_default().as_bytes(),
            crate::literals::held(&node, &prefix).unwrap_or_default().as_bytes(),
        ]
        .concat();
        let mut bits = vec![0; Regex::scratch_words(passing.len())];
        let mut passed = crate::Captures::default();
        prop_assert_ne!(regex.engine.find(&passing, &mut bits, true, &mut passed), Some(true));
        let mut texts = vec![passing; 16 * first];
        texts.extend(drawn.into_iter().map(String::into_bytes));
        let haystacks: Vec<&[u8]> = texts.iter().map(Vec::as_slice).collect();
        let longest = texts.iter().map(Vec::len).max().unwrap_or(0);
        let mut scratch = vec![u64::MAX; Regex::scratch_words(longest)];
        let mut answers = vec![crate::Captures::default(); texts.len()];
        let (done, count) = crate::count::counted(|| regex.find_batch(&haystacks, &mut scratch, &mut answers));
        done.expect("room enough");
        let most = crate::count::bound(&regex, &haystacks);
        prop_assert!(count.steps <= most.steps && count.words <= most.words, "{:?} past {:?}", count, most);
        for (text, batched) in texts.iter().zip(&answers) {
            let mut alone = vec![0; Regex::scratch_words(text.len())];
            prop_assert_eq!(regex.find(text, &mut alone).expect("room enough"), *batched);
        }
    }
}

/// A compiled pattern serves several threads; a refusal and an answer own
/// no memory.
#[test]
fn shared_and_small() {
    fn shared<T: Send + Sync>() {}
    fn small<T: Copy>() {}
    shared::<Regex>();
    shared::<crate::Replacement>();
    small::<crate::Refusal>();
    small::<crate::Captures>();
}

/// A call refused for its room writes nothing.
#[test]
fn room_too_small() {
    let regex = Regex::new("(a*)").expect("a pattern of the forms");
    let long = [b'a'; 64];
    // A slot that holds an earlier match, unlike any answer to `long`.
    let marked = regex.find(b"aa", &mut [0; 1]).expect("room enough");
    assert_ne!(marked, crate::Captures::default());
    let mut answers = [marked; 1];
    let mut scratch = [u64::MAX; 1];
    assert_eq!(
        regex.find_batch(&[&long], &mut scratch, &mut answers),
        Err(crate::CallError::ScratchTooSmall)
    );
    assert_eq!((answers[0], scratch[0]), (marked, u64::MAX));
    let mut none: [crate::Captures; 0] = [];
    let mut scratch = [0; 2];
    assert_eq!(
        regex.find_batch(&[b"a"], &mut scratch, &mut none),
        Err(crate::CallError::TooFewSlots)
    );
    assert_eq!(scratch, [0; 2]);
    assert_eq!(
        crate::CallError::ScratchTooSmall.to_string(),
        "a scratch area too small for the longest string"
    );
    assert_eq!(
        crate::CallError::TooFewSlots.to_string(),
        "fewer slots of answers or of ends than strings"
    );
}
