#!/bin/sh
# The cases of sanitizer-sites.sh, over a tree of its own in a temporary
# folder: an entry point of each class, a crate whose function makes a
# slice from a pointer and whose test module does too, a file of the
# nodes whose function resets a context twice and names the call in a
# comment, and a file of lcov that reaches each site. The sites are the
# three outside the tests, the comment and the class constant; a line
# put above them leaves their names; a site added fails the check until
# the list names it with its reason; and the list fails on a line
# without its reason, on a site a run reached and on a site no longer
# there, its function renamed; a report missing or reaching nothing
# fails.
#   test-sanitizer-sites.sh
# Run from the root of the repository.
set -eu

script=$(pwd)/.github/scripts/sanitizer-sites.sh
root=$(mktemp -d)
trap 'rm -rf "$root"' EXIT
failures=0

mkdir -p "$root/.github" "$root/crates/x/src" "$root/nodes"
printf '# entry points\ntess_a  batch\ntess_b  constant\n' > "$root/.github/entry-points.txt"
printf '# unreached sites\n' > "$root/.github/sanitizer-sites.txt"
cat > "$root/crates/x/src/lib.rs" <<'RUST'
pub unsafe fn words(data: *const u64, len: usize) -> &'static [u64] {
    // from_raw_parts in a comment is no site
    unsafe { core::slice::from_raw_parts(data, len) }
}

#[cfg(test)]
mod tests {
    fn view() {
        let _ = unsafe { core::slice::from_raw_parts(core::ptr::null::<u8>(), 0) };
    }
}
RUST
cat > "$root/nodes/n.c" <<'C'
static void
node_end(Node *node)
{
	/* MemoryContextReset() in a comment is no site */
	MemoryContextReset(node->batch);
	MemoryContextDelete(node->table);
}
C
# The runs reach the slice, the reset of the batch and the delete, at
# their lines in the tree as it is then.
runs() {
    slice=$(grep -n 'unsafe { core::slice' "$root/crates/x/src/lib.rs" | head -n 1 | cut -d: -f1)
    reset=$(grep -n 'MemoryContextReset(node->batch)' "$root/nodes/n.c" | cut -d: -f1)
    delete=$(grep -n 'MemoryContextDelete' "$root/nodes/n.c" | cut -d: -f1)
    printf 'SF:%s\nFNDA:3,tess_a\nDA:%s,3\nend_of_record\n' \
        "$root/crates/x/src/lib.rs" "$slice" > "$root/runs.lcov"
    printf 'SF:%s\nDA:%s,1\nDA:%s,1\nend_of_record\n' \
        "$root/nodes/n.c" "$reset" "$delete" >> "$root/runs.lcov"
}

# The script over the tree, its messages in $root/out; with runs.lcov,
# made again for the tree's lines.
check() {
    if [ $# -gt 0 ]; then
        runs
    fi
    (cd "$root" && sh "$script" "$@" > out 2>&1)
}

# Expect the check over the runs to fail with a message holding the text.
fails() {
    name=$1 message=$2
    if check runs.lcov; then
        echo "test-sanitizer-sites: $name: the check passed"
        failures=$((failures + 1))
    elif ! grep -q "$message" "$root/out"; then
        echo "test-sanitizer-sites: $name: no \"$message\" in:"
        cat "$root/out"
        failures=$((failures + 1))
    fi
}

passes() {
    name=$1
    if ! check runs.lcov; then
        echo "test-sanitizer-sites: $name: the check failed:"
        cat "$root/out"
        failures=$((failures + 1))
    fi
}

names() {
    check
    cut -d' ' -f1 "$root/out" | tr '\n' ' '
}

expected="entry:tess_a slice:crates/x/src/lib.rs:words#1 reset:nodes/n.c:node_end#1 reset:nodes/n.c:node_end#2 "
if [ "$(names)" != "$expected" ]; then
    echo "test-sanitizer-sites: the sites are not $expected but:"
    cat "$root/out"
    failures=$((failures + 1))
fi
passes "the tree as it is"
grep -q 'reset: 2 of 2 reached' "$root/out" ||
    { echo "test-sanitizer-sites: no count of the resets in:"; cat "$root/out"; failures=$((failures + 1)); }

perl -0pi -e 's/static void\n/static int\tcounter;\n\nstatic void\n/' "$root/nodes/n.c"
if [ "$(names)" != "$expected" ]; then
    echo "test-sanitizer-sites: a line above the sites changed their names:"
    cat "$root/out"
    failures=$((failures + 1))
fi

perl -pi -e 's/^\tMemoryContextDelete/\tMemoryContextReset(node->rows);\n\tMemoryContextDelete/' "$root/nodes/n.c"
fails "a site added" "reset:nodes/n.c:node_end#2: no run reached it"
echo 'reset:nodes/n.c:node_end#2  a reason' >> "$root/.github/sanitizer-sites.txt"
passes "the site added, listed"

echo 'reset:nodes/n.c:node_end#3' >> "$root/.github/sanitizer-sites.txt"
fails "a line without its reason" "reset:nodes/n.c:node_end#3: listed without its reason"
perl -ni -e 'print unless /node_end#3/' "$root/.github/sanitizer-sites.txt"

echo 'entry:tess_a  a reason' >> "$root/.github/sanitizer-sites.txt"
fails "a site reached, listed" "entry:tess_a: a run reached it"
perl -ni -e 'print unless /tess_a/' "$root/.github/sanitizer-sites.txt"

# A report missing, or one that reached nothing, fails whatever the
# list says.
(cd "$root" && sh "$script" missing.lcov > out 2>&1) &&
    { echo "test-sanitizer-sites: a missing report passed"; failures=$((failures + 1)); }
grep -q 'missing.lcov: no such report' "$root/out" ||
    { echo "test-sanitizer-sites: no message of the missing report in:"; cat "$root/out"; failures=$((failures + 1)); }
printf 'SF:%s\nDA:1,0\nend_of_record\n' "$root/nodes/n.c" > "$root/none.lcov"
(cd "$root" && sh "$script" none.lcov > out 2>&1) &&
    { echo "test-sanitizer-sites: a report that reached nothing passed"; failures=$((failures + 1)); }
grep -q 'reached no line' "$root/out" ||
    { echo "test-sanitizer-sites: no message of the empty report in:"; cat "$root/out"; failures=$((failures + 1)); }

# The added site's function renamed: its listed name is no site.
perl -pi -e 's/^node_end\(/node_stop(/' "$root/nodes/n.c"
fails "a site removed, listed" "reset:nodes/n.c:node_end#2: listed in .github/sanitizer-sites.txt, but no longer a site"

[ "$failures" -eq 0 ] && echo "test-sanitizer-sites: all cases pass"
[ "$failures" -eq 0 ]
