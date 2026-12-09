//! The stack the crate takes: compiling and each call within the bound
//! `Regex::new` documents, the deepest shapes a search found each on a
//! thread of its own.
#![allow(
    clippy::panic,
    clippy::expect_used,
    reason = "a test reports a failure by panicking"
)]

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use pg_regex::{Captures, Cases, Class, Classes, Options, RefusalKind, Regex, Replacement};

/// The size of the thread a shape runs on. Where `cfg(debug_assertions)`
/// is off, as in a release build, which optimizes the crate and its
/// dependencies, it is the bound `Regex::new` documents, 256 KiB, less 32
/// KiB: platforms give a thread more than it asks, 12 KiB more on macOS
/// on aarch64, and glibc may reuse a larger stack it keeps. Where it is
/// on, the crate promises no bound, and its dependencies are unoptimized
/// when it is tested alone: the shapes run on 1 MiB, at least one and a
/// half times the most they took with nothing optimized, and the test
/// checks that they compile and are called there, not a bound. The bound
/// of Tessera's debug kernels, built by the workspace's dev profile with
/// the automata crates optimized, is held by the test of the stack of
/// `tessera-capi`.
const THREAD: usize = if cfg!(debug_assertions) {
    1 << 20
} else {
    (256 - 32) << 10
};

/// The classes PostgreSQL master gives under `collation`, from the file
/// of `tests/data/` that `pg-regex-check classes` wrote.
fn classes_of(collation: &str) -> BTreeMap<String, Vec<(char, char)>> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data")
        .join(format!("classes-{collation}.txt"));
    let text = fs::read_to_string(&path).unwrap_or_else(|error| panic!("{path:?}: {error}"));
    let mut classes: BTreeMap<String, Vec<(char, char)>> = BTreeMap::new();
    for line in text.lines().filter(|line| !line.starts_with('#')) {
        if let [class, first, last] = line.split('\t').collect::<Vec<_>>()[..] {
            let character = |field: &str| {
                u32::from_str_radix(field, 16)
                    .ok()
                    .and_then(char::from_u32)
                    .unwrap_or_else(|| panic!("{path:?}: {line:?}"))
            };
            classes
                .entry(class.into())
                .or_default()
                .push((character(first), character(last)));
        }
    }
    classes
}

/// `core` wrapped `levels` times in `open` and `close`.
fn nest(core: &str, levels: usize, open: &str, close: &str) -> String {
    (0..levels).fold(core.to_string(), |inner, _| format!("{open}{inner}{close}"))
}

/// The deepest shapes a search found, each a pattern, a string it
/// matches, or none where a limit refuses it, and why it is here.
fn shapes() -> Vec<(&'static str, String, Option<String>)> {
    let joined = |part: &str, count: usize, separator: &str| vec![part; count].join(separator);
    // 32 groups `x(a)` side by side before `part`, between an `x` and a
    // `y`, and the string that walks `part` by `walk`.
    let after_32 = |part: String, walk: Option<String>| {
        (
            format!("x{}{part}y", "x(a)".repeat(32)),
            walk.map(|walk| format!("x{}{walk}y", "xa".repeat(32))),
        )
    };
    let by = |leaf: &str, close: &str, walk: &str| {
        after_32(nest(leaf, 16, "(?:x", close), Some(nest(walk, 16, "x", "")))
    };
    // The tree of 32 groups side by side, two levels each, over a plain
    // part nested 16 deep, which the compiler of the automata walks at
    // the bottom of the tree: by `?`, by `*`, by `?` over the class
    // `[^a]`, which takes more than a letter in a build that optimizes,
    // and by `*` over `.*`, the most the search found in the workspace's
    // dev profile and with nothing optimized.
    let (question, question_hay) = by("a", "|b)?", "a");
    let (star, star_hay) = by("a", "|b)*", "a");
    let (class, class_hay) = by("[^a]", "|b)?", "c");
    let (dot, dot_hay) = by(".*", "|b)*", "a");
    // 5 levels by `{2}` inside 11 by `?`: the most compiling took in a
    // build that optimizes that the search found, without regard to case.
    let (twice, twice_hay) = after_32(
        nest(&nest("a", 5, "(?:x", "|b){2}"), 11, "(?:x", "|b)?"),
        Some(nest(&nest("a", 5, "x", "b"), 11, "x", "")),
    );
    // 10 levels by `{2}` over `[^a]` inside 6 by `?`: automata past the
    // limit, refused in every reading once the tree is built: the
    // deepest way out of a refusal the search found.
    let (refused, none) = after_32(
        nest(&nest("[^a]", 10, "(?:x", "|b){2}"), 6, "(?:x", "|b)?"),
        None,
    );
    vec![
        ("32 groups over a part 16 deep by ?", question, question_hay),
        ("32 groups over a part 16 deep by *", star, star_hay),
        (
            "32 groups over a part 16 deep by ? over [^a]",
            class,
            class_hay,
        ),
        ("32 groups over a part 16 deep by * over .*", dot, dot_hay),
        (
            "32 groups over 5 levels by {2} inside 11 by ?",
            twice,
            twice_hay,
        ),
        (
            "32 groups over 10 levels by {2} over [^a] inside 6 by ?, refused",
            refused,
            none,
        ),
        // 15 groups nested between an `x` and a `y` around 17 side by
        // side and a starred part: a deep division of a match.
        (
            "15 nested around 17 and a starred part",
            format!(
                "x{}{}(?:xa|b)*{}y",
                "(x".repeat(15),
                "x(a)".repeat(17),
                "y)".repeat(15)
            ),
            Some(format!(
                "x{}{}xa{}y",
                "x".repeat(15),
                "xa".repeat(17),
                "y".repeat(15)
            )),
        ),
        // The same 15 levels not capturing, so that all 32 groups lie
        // inside them, alone and before a starred part: the most the
        // calls took that the search found.
        (
            "15 not capturing around 32",
            format!("x{}y", nest(&"x(a)".repeat(32), 15, "(?:x", "y)")),
            Some(format!("x{}y", nest(&"xa".repeat(32), 15, "x", "y"))),
        ),
        (
            "15 not capturing around 32 and a starred part",
            format!(
                "x{}y",
                nest(&format!("{}(?:xa|b)*", "x(a)".repeat(32)), 15, "(?:x", "y)")
            ),
            Some(format!(
                "x{}y",
                nest(&format!("{}xa", "xa".repeat(32)), 15, "x", "y")
            )),
        ),
        // 32 groups 16 deep: a tree of groups alone.
        (
            "32 groups 16 deep",
            format!(
                "{}{}{}",
                "(x".repeat(15),
                "x(a)".repeat(17),
                "y)".repeat(15)
            ),
            Some(format!(
                "{}{}{}",
                "x".repeat(15),
                "xa".repeat(17),
                "y".repeat(15)
            )),
        ),
        // Groups that may be empty, divided over empty pieces.
        (
            "y?(y?) 32 times",
            format!("{}x", "y?(y?)".repeat(32)),
            Some(format!("{}x", "y".repeat(64))),
        ),
        // The automata of `.` read backward, and repeated groups.
        (
            "(.+) 32 times by /",
            joined("(.+)", 32, "/"),
            Some(joined("é€", 32, "/")),
        ),
        (
            "(a+) 32 times by -",
            joined("(a+)", 32, "-"),
            Some(joined("a", 32, "-")),
        ),
        (
            "16 groups nested",
            nest("a", 16, "(", ")"),
            Some("a".into()),
        ),
        (
            "a group of 998 characters",
            format!("({})", "a".repeat(998)),
            Some("a".repeat(998)),
        ),
    ]
}

/// Compiles `pattern` by `options` and makes each call a caller makes over
/// `hay`, which holds a match: the search of a batch, from a start, every
/// match, and the replacement of the first and of every match; or, with
/// no `hay`, checks that a limit refuses it.
fn compile_and_call(pattern: &str, options: Options<'_>, hay: Option<&str>) {
    let compiled = Regex::with_options(pattern, options);
    let Some(hay) = hay else {
        assert!(
            matches!(compiled, Err(refusal) if refusal.kind() == RefusalKind::Limit),
            "{pattern:?} not refused by a limit"
        );
        return;
    };
    let regex = compiled.unwrap_or_else(|refusal| panic!("{pattern:?}: {refusal}"));
    let hay = hay.as_bytes();
    let mut scratch = vec![0; Regex::scratch_words(hay.len())];
    let mut answers = [Captures::default()];
    let mut budget = u64::MAX;
    let answered = regex
        .find_batch(&[hay], &mut scratch, &mut answers, &mut budget)
        .expect("within the budget");
    assert!(
        answered == 1 && answers[0].matched() == Ok(true),
        "{pattern:?}"
    );
    regex
        .find_batch_from(&[hay], 0, &mut scratch, &mut answers, &mut budget)
        .expect("within the budget");
    let mut matches = regex.matches(hay, 0, &mut scratch, &mut budget);
    while matches.next_match().expect("within the budget").is_some() {}
    let replacement = Replacement::new(r"<\1\&>");
    let (length, sized) = replacement
        .length(&[hay], &answers, &mut budget)
        .expect("within the budget");
    assert_eq!(sized, 1, "{pattern:?}");
    let (mut buffer, mut ends) = (vec![0; length], [0]);
    replacement
        .write(
            &[hay],
            &answers,
            length,
            &mut buffer,
            &mut ends,
            &mut budget,
        )
        .expect("within the budget");
    replacement
        .replace_every(&regex, hay, 0, &mut scratch, &mut budget, |_| {})
        .expect("within the budget");
}

/// Runs `work` on a thread of [`THREAD`] named `name`, so that an
/// overflow, which aborts the test's process, names the shape.
fn on_a_thread(name: String, work: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new()
        .name(name)
        .stack_size(THREAD)
        .spawn(work)
        .expect("a thread")
        .join()
        .expect("within the bound");
}

/// The deepest shapes a search found, each compiled with its groups and
/// as a filter, and without regard to case, and called over a string it
/// matches, or refused, on a thread of its own of [`THREAD`]; and
/// patterns of the classes PostgreSQL gives under `pg_c_utf8`,
/// `pg_unicode_fast` and `und-x-icu`, whose automata are the largest the
/// crate takes.
#[test]
fn the_deepest_shapes_found_within_the_bound_of_the_stack() {
    // The cases of every character of ASCII, the patterns' characters.
    let rows: Vec<(char, char, char)> = ('\u{1}'..='\u{7f}')
        .map(|c| (c, c.to_ascii_lowercase(), c.to_ascii_uppercase()))
        .collect();
    for (name, pattern, hay) in shapes() {
        for without_groups in [false, true] {
            for folded in [false, true] {
                let (pattern, rows) = (pattern.clone(), rows.clone());
                let hay = hay.as_deref().map(|hay| {
                    if folded {
                        hay.to_uppercase()
                    } else {
                        hay.into()
                    }
                });
                let reading = match (without_groups, folded) {
                    (false, false) => "",
                    (true, false) => ", as a filter",
                    (false, true) => ", without regard to case",
                    (true, true) => ", as a filter without regard to case",
                };
                on_a_thread(format!("{name}{reading}"), move || {
                    let cases = Cases::new(&rows).expect("ascending");
                    let options = Options::new().without_groups(without_groups);
                    let options = if folded {
                        options.case_insensitive(cases)
                    } else {
                        options
                    };
                    compile_and_call(&pattern, options, hay.as_deref());
                });
            }
        }
    }
    for collation in ["pg_c_utf8", "pg_unicode_fast", "und-x-icu"] {
        let classes = classes_of(collation);
        on_a_thread(format!("the classes of {collation}"), move || {
            let given = [
                ("alnum", Class::Alnum),
                ("alpha", Class::Alpha),
                ("digit", Class::Digit),
                ("graph", Class::Graph),
                ("lower", Class::Lower),
                ("print", Class::Print),
                ("punct", Class::Punct),
                ("space", Class::Space),
                ("upper", Class::Upper),
            ]
            .into_iter()
            .fold(Classes::new(), |given, (name, class)| {
                given
                    .with(class, &classes[name])
                    .expect("ascending and apart")
            });
            for without_groups in [false, true] {
                let options = Options::new().without_groups(without_groups).classes(given);
                for (pattern, hay) in [
                    (r"^(\w+)\s+(\w+)\s+(\w+)", "word слово 単語"),
                    (r"[\w.-]+@[\w.-]+", "x name@host.org y"),
                    (r"(?:\w+\s+){3}", "word слово 単語 x"),
                    ("[^[:alpha:]]{1,3}", "слово 123"),
                ] {
                    compile_and_call(pattern, options, Some(hay));
                }
            }
        });
    }
}
