//! The stack the regular expressions take through the entry points, as C
//! calls them: the crate's compiling and calls and the entry points'
//! frames together within the bound the crate documents, on which the
//! kernels rely below their check of the stack.
#![allow(clippy::expect_used, reason = "a test reports a failure by panicking")]

use std::ptr;

use tessera_capi::c::{
    Code, DatumColumn, Mask, REGEX_CASE_INSENSITIVE, RegexCollation, Status, TessRegex, TextArg,
    tess_regex_compile, tess_regex_compile_filter, tess_regex_free, tess_text_regexp_filter,
    tess_text_regexp_find, tess_text_regexp_find_from, tess_text_regexp_match,
    tess_text_regexp_write, tess_text_regexp_write_from,
};

/// The bound of the stack held here. Where `cfg(debug_assertions)` is
/// off, as in a release build, the bound `pg_regex::Regex::new`
/// documents for a build that optimizes the crate and its dependencies,
/// 256 KiB. Where it is on, it stands for the workspace's dev profile,
/// which optimizes the automata crates (`Cargo.toml`) and builds
/// Tessera's debug kernels: 384 KiB, the smaller of 320 and 384 KiB that
/// is at least one and a half times the most the deepest shapes a search
/// found took there through these entry points, some 213 KiB to compile.
/// The crate's own test holds no bound there, as the crate, tested
/// alone, may be built with nothing optimized.
const BOUND: usize = if cfg!(debug_assertions) {
    384 << 10
} else {
    256 << 10
};

/// The size of the thread a shape runs on: platforms give a thread more
/// than it asks, 12 KiB more on macOS on aarch64, and glibc may reuse a
/// larger stack it keeps, so the shapes run 32 KiB below the bound.
const THREAD: usize = BOUND - (32 << 10);

/// A mask of one row over `word`.
fn mask(word: &mut [u64; 1]) -> Mask {
    Mask {
        nrows: 1,
        bits: word.as_mut_ptr(),
    }
}

/// Asserts that a call succeeded.
fn ok(code: Code, status: &Status) {
    assert!(matches!(code, Code::Ok), "{}", status.message());
}

/// The table of cases of every character of ASCII, the patterns'
/// characters, as C lays it out, three `uint32` a row.
fn ascii_cases() -> Vec<[u32; 3]> {
    ('\0'..='\u{7f}')
        .map(|c| [c, c.to_ascii_lowercase(), c.to_ascii_uppercase()].map(u32::from))
        .collect()
}

/// Compiles `pattern`, with a replacement or for a filter, without regard
/// to case where a description of a collation is given, and makes the
/// calls of the kernels over one row of `hay`, which holds a match: the
/// find and its write, the match, the find of the first and of every
/// match from a start and its write; or the filter. With no `hay`, checks
/// that the pattern is refused.
fn compile_and_call(
    pattern: &str,
    hay: Option<&str>,
    filter: bool,
    collation: Option<&RegexCollation>,
) {
    let (mut regex, mut memory, mut status) = (ptr::null_mut::<TessRegex>(), 0, Status::new());
    let (flags, collation) = collation.map_or((0, ptr::null()), |collation| {
        (REGEX_CASE_INSENSITIVE, ptr::from_ref(collation))
    });
    // SAFETY: local byte strings, places and status; with the flag, a
    // description of a collation whose table of rows lives in the caller.
    let code = unsafe {
        if filter {
            tess_regex_compile_filter(
                pattern.as_ptr().cast(),
                pattern.len(),
                flags,
                collation,
                &raw mut regex,
                &raw mut memory,
                &raw mut status,
            )
        } else {
            tess_regex_compile(
                pattern.as_ptr().cast(),
                pattern.len(),
                b"<\\1>".as_ptr().cast(),
                4,
                flags,
                collation,
                &raw mut regex,
                &raw mut memory,
                &raw mut status,
            )
        }
    };
    ok(code, &status);
    let Some(hay) = hay else {
        assert!(regex.is_null(), "{pattern:?} not refused");
        return;
    };
    assert!(!regex.is_null(), "{pattern:?} refused");
    // A string with a 4-byte header, in words so that it is aligned.
    let mut bytes = ((u32::try_from(hay.len() + 4).expect("short") << 2).to_le_bytes()).to_vec();
    bytes.extend_from_slice(hay.as_bytes());
    let mut words = vec![0_u64; bytes.len().div_ceil(8)];
    // SAFETY: the words hold at least as many bytes as the string.
    unsafe { ptr::copy_nonoverlapping(bytes.as_ptr(), words.as_mut_ptr().cast(), bytes.len()) };
    let (values, isnull) = ([words.as_ptr().expose_provenance() as u64], [false]);
    let column = DatumColumn {
        struct_size: size_of::<DatumColumn>(),
        values: values.as_ptr(),
        isnull: isnull.as_ptr(),
        nrows: 1,
        ..DatumColumn::EMPTY
    };
    let arg = TextArg {
        column: &column,
        scalar: 0,
        bytes: ptr::null(),
    };
    let mut scratch = vec![0_u64; 64];
    let (mut rows, mut a, mut b, mut c, mut d) = ([1_u64], [0], [0], [0], [0]);
    // SAFETY: a compiled value, local arguments, masks of one row, scratch
    // area, buffers and status.
    unsafe {
        if filter {
            let code = tess_text_regexp_filter(
                regex,
                &arg,
                false,
                &mut mask(&mut rows),
                0,
                scratch.as_mut_ptr(),
                scratch.len(),
                usize::MAX,
                &mut mask(&mut a),
                &mut mask(&mut b),
                &mut mask(&mut c),
                &raw mut status,
            );
            ok(code, &status);
            assert_eq!(rows, [1], "{pattern:?}");
        } else {
            let mut length = 0;
            let code = tess_text_regexp_find(
                regex,
                &arg,
                &mask(&mut rows),
                0,
                scratch.as_mut_ptr(),
                scratch.len(),
                usize::MAX,
                &raw mut length,
                &mut mask(&mut a),
                &mut mask(&mut b),
                &mut mask(&mut c),
                &mut mask(&mut d),
                &raw mut status,
            );
            ok(code, &status);
            let (mut buffer, mut ends) = (vec![0_u8; length], [0_usize; 64]);
            let code = tess_text_regexp_write(
                regex,
                &arg,
                &mask(&mut rows),
                0,
                usize::MAX,
                length,
                buffer.as_mut_ptr(),
                buffer.len(),
                ends.as_mut_ptr(),
                &raw mut status,
            );
            ok(code, &status);
            let (mut bounds, mut pieces) = (vec![0_usize; 64 * 66], [0_u32; 64]);
            let code = tess_text_regexp_match(
                regex,
                &arg,
                &mask(&mut rows),
                0,
                scratch.as_mut_ptr(),
                scratch.len(),
                usize::MAX,
                bounds.as_mut_ptr(),
                bounds.len(),
                pieces.as_mut_ptr(),
                &mut mask(&mut a),
                &mut mask(&mut b),
                &mut mask(&mut c),
                &mut mask(&mut d),
                &raw mut status,
            );
            ok(code, &status);
            for n in [1, 0] {
                let code = tess_text_regexp_find_from(
                    regex,
                    &arg,
                    &mask(&mut rows),
                    0,
                    1,
                    n,
                    scratch.as_mut_ptr(),
                    scratch.len(),
                    usize::MAX,
                    &raw mut length,
                    &mut mask(&mut a),
                    &mut mask(&mut b),
                    &mut mask(&mut c),
                    &mut mask(&mut d),
                    &raw mut status,
                );
                ok(code, &status);
                let mut buffer = vec![0_u8; length];
                let code = tess_text_regexp_write_from(
                    regex,
                    &arg,
                    &mask(&mut rows),
                    0,
                    1,
                    n,
                    scratch.as_mut_ptr(),
                    scratch.len(),
                    usize::MAX,
                    length,
                    buffer.as_mut_ptr(),
                    buffer.len(),
                    ends.as_mut_ptr(),
                    &raw mut status,
                );
                ok(code, &status);
            }
        }
        tess_regex_free(regex);
    }
}

/// `core` wrapped `levels` times in `open` and `close`.
fn nest(core: &str, levels: usize, open: &str, close: &str) -> String {
    (0..levels).fold(core.to_string(), |inner, _| format!("{open}{inner}{close}"))
}

/// The deepest shapes a search found, as the crate's own test of the
/// stack names them and says why each is there, compiled with a
/// replacement and for a filter, each with regard to case and without
/// it, by a table of the cases of ASCII as C gives it, and called through
/// the entry points, or refused, each on a thread of its own under the
/// bound, named after the shape, so that an overflow, which aborts the
/// test's process, names it: 32 groups side by side over a part nested 16
/// deep, by `?`, by `*`, by `?` over `[^a]` and by `*` over `.*`; over 5
/// levels by `{2}` inside 11 by `?`; over 10 levels by `{2}` over `[^a]`
/// inside 6 by `?`, refused once the tree is built; 15 groups nested
/// around 17 and a starred part; 15 levels not capturing around 32
/// groups, alone and before a starred part; 32 groups 16 deep, `y?(y?)`
/// 32 times before an `x`, 32 groups of `(.+)` joined by `/` and of
/// `(a+)` joined by `-`, 16 groups nested and a pattern of 1 000
/// characters. The classes of a collation reach the C API with the bit of
/// its classes, and its tests then compile them.
#[test]
#[cfg_attr(
    miri,
    ignore = "a thread's size bounds no stack under Miri, and the deepest patterns compile for minutes"
)]
fn the_deepest_shapes_found_within_the_bound_of_the_stack() {
    let joined = |part: &str, count: usize, separator: &str| vec![part; count].join(separator);
    let after_32 = |part: String, walk: Option<String>| {
        (
            format!("x{}{part}y", "x(a)".repeat(32)),
            walk.map(|walk| format!("x{}{walk}y", "xa".repeat(32))),
        )
    };
    let by = |leaf: &str, close: &str, walk: &str| {
        after_32(nest(leaf, 16, "(?:x", close), Some(nest(walk, 16, "x", "")))
    };
    let (question, question_hay) = by("a", "|b)?", "a");
    let (star, star_hay) = by("a", "|b)*", "a");
    let (class, class_hay) = by("[^a]", "|b)?", "c");
    let (dot, dot_hay) = by(".*", "|b)*", "a");
    let (twice, twice_hay) = after_32(
        nest(&nest("a", 5, "(?:x", "|b){2}"), 11, "(?:x", "|b)?"),
        Some(nest(&nest("a", 5, "x", "b"), 11, "x", "")),
    );
    let (refused, none) = after_32(
        nest(&nest("[^a]", 10, "(?:x", "|b){2}"), 6, "(?:x", "|b)?"),
        None,
    );
    let shapes: Vec<(&str, String, Option<String>)> = vec![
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
        (
            "y?(y?) 32 times",
            format!("{}x", "y?(y?)".repeat(32)),
            Some(format!("{}x", "y".repeat(64))),
        ),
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
    ];
    for (name, pattern, hay) in shapes {
        for filter in [false, true] {
            for folded in [false, true] {
                let pattern = pattern.clone();
                let hay = hay.as_deref().map(|hay| {
                    if folded {
                        hay.to_uppercase()
                    } else {
                        hay.into()
                    }
                });
                let reading = match (filter, folded) {
                    (false, false) => "",
                    (true, false) => ", as a filter",
                    (false, true) => ", without regard to case",
                    (true, true) => ", as a filter without regard to case",
                };
                std::thread::Builder::new()
                    .name(format!("{name}{reading}"))
                    .stack_size(THREAD)
                    .spawn(move || {
                        let rows = ascii_cases();
                        let collation = RegexCollation {
                            struct_size: size_of::<RegexCollation>(),
                            cases: rows.as_ptr(),
                            ncases: rows.len(),
                            classes: ptr::null(),
                            nclasses: 0,
                            given: 0,
                        };
                        compile_and_call(
                            &pattern,
                            hay.as_deref(),
                            filter,
                            folded.then_some(&collation),
                        );
                    })
                    .expect("a thread")
                    .join()
                    .expect("within the bound");
            }
        }
    }
}
