#!/bin/sh
# The cases of check-greengage.sh, each over a copy of the files it
# reads, in a repository made in a temporary folder: the copy as it is
# passes, a name of Greengage in a comment or a string and the path of
# the family's suites pass, and each fault put into it fails the check
# with its message.
#   test-check-greengage.sh
# Run from the root of the repository.
set -eu

script=$(pwd)/.github/scripts/check-greengage.sh
root=$(mktemp -d)
trap 'rm -rf "$root" "$root.out" "$root.saved"' EXIT
failures=0

git ls-files -- bridge runtime nodes kernels include crates parquet \
    '*.mk' Makefile '*/Makefile' |
    tar -cf - -T - | tar -xf - -C "$root"
(cd "$root" && git init -q && git add -A)

# The check over the copy, its messages in $root.out.
check() {
    (cd "$root" && sh "$script" > "$root.out" 2>&1)
}

# Put the change of a Perl expression into a file, run the check, and
# put the file back. With a message, expect the check to fail with it;
# with none, expect it to pass.
case_of() {
    name=$1 file=$2 edit=$3 message=$4
    cp "$root/$file" "$root.saved"
    perl -0pi -e "$edit" "$root/$file"
    if cmp -s "$root/$file" "$root.saved"; then
        echo "test-check-greengage: $name: the change changed nothing"
        failures=$((failures + 1))
    elif [ -z "$message" ]; then
        if ! check; then
            echo "test-check-greengage: $name: the check failed:"
            cat "$root.out"
            failures=$((failures + 1))
        fi
    elif check; then
        echo "test-check-greengage: $name: the check passed"
        failures=$((failures + 1))
    elif ! grep -q "$message" "$root.out"; then
        echo "test-check-greengage: $name: no \"$message\" in:"
        cat "$root.out"
        failures=$((failures + 1))
    fi
    cp "$root.saved" "$root/$file"
}

if ! check; then
    echo "test-check-greengage: the copy as it is fails:"
    cat "$root.out"
    exit 1
fi

case_of "a name in a comment" nodes/module.c \
    's{\z}{\n/* Greengage plans in slices. */\n// greengage\n}' ""
case_of "a name in a string" nodes/module.c \
    's{\z}{\nstatic const char *core_note = "Greengage";\n}' ""
case_of "a name in a makefile's comment" host.mk \
    's{\z}{\n# Greengage answers --gp_version.\n}' ""
case_of "a flag named after the core" include/tessera/compat.h \
    's{(#define TESS_PARALLEL_QUERY)}{#define TESS_GREENGAGE 1\n$1}' \
    "names Greengage outside a comment"
case_of "a function named after the core" nodes/module.c \
    's{\z}{\nstatic void greengage_hook(void) {}\n}' \
    "names Greengage outside a comment"
case_of "a variable of a makefile" host.mk \
    's{\z}{\nGREENGAGE := 1\n}' \
    "names Greengage outside a comment"
case_of "a name in the crates" crates/tessera-kernels/src/lib.rs \
    's{\z}{\npub const GREENGAGE: bool = true;\n}' \
    "names Greengage outside a comment"
case_of "a Motion's path made" nodes/join_planner.c \
    's{\z}{\nstatic void *more(void) { return cdbpath_create_motion_path(0, 0, 0, 0, 0); }\n}' \
    "builds a Motion: cdbpath_create_motion_path"
case_of "a join's Motions placed" nodes/join_planner.c \
    's{\z}{\nstatic void *more(void) { return cdbpath_motion_for_join(0, 0, 0, 0, 0, 0, 0, 0, 0, 0); }\n}' \
    "builds a Motion: cdbpath_motion_for_join"
case_of "a Motion's plan made" nodes/agg_planner.c \
    's{\z}{\nstatic void *more(void) { return make_union_motion(0); }\n}' \
    "builds a Motion: make_union_motion"
case_of "a MotionPath by makeNode" nodes/limit_planner.c \
    's{\z}{\nstatic void *more(void) { return makeNode(MotionPath); }\n}' \
    "builds a Motion: makeNode(MotionPath)"
case_of "a Motion named in a comment" nodes/limit_planner.c \
    's{\z}{\n/* The core places it by cdbpath_create_motion_path(). */\n}' ""
case_of "a name past a character of a quote" nodes/module.c \
    's{\z}{\nstatic int quote_then(char c) { int greengage = c == \x27"\x27; return greengage; }\nstatic const char *after = "x";\n}' \
    "names Greengage outside a comment"
case_of "a name in the Parquet wrapper" parquet/fdw.c \
    's{\z}{\n#define TESS_GREENGAGE 1\n}' \
    "names Greengage outside a comment"
case_of "a feature of a crate" crates/tessera-kernels/Cargo.toml \
    's{(\[features\]\n)}{$1greengage = []\n}' \
    "names Greengage outside a comment"
case_of "a name behind an escaped hash of a makefile" host.mk \
    's{\z}{\nX := a\\# GREENGAGE := 1\n}' \
    "names Greengage outside a comment"
case_of "a name behind a quoted hash of a recipe" Makefile \
    's{\z}{\nnote:\n\t\@echo \x27#\x27; \$(GREENGAGE)\n}' \
    "names Greengage outside a comment"
case_of "a recipe that prints the name" Makefile \
    's{\z}{\nnote:\n\t\@echo "Greengage builds without Parquet"\n}' ""
case_of "a path of the guide" Makefile \
    's{\z}{\n# see\nGUIDE := docs/greengage.md\n}' ""
case_of "a raw string of Rust" crates/tessera-kernels/src/lib.rs \
    's{\z}{\nconst NOTE: &str = r#"a "Greengage" string"#;\n}' ""
case_of "a string of Rust over lines" crates/tessera-kernels/src/lib.rs \
    's{\z}{\nconst NOTE: &str = "the port\n  to Greengage";\n}' ""
case_of "a nested comment of Rust" crates/tessera-kernels/src/lib.rs \
    's{\z}{\n/* outer /* inner */ still Greengage */\n}' ""
case_of "a Motion's path for an insert" nodes/join_planner.c \
    's{\z}{\nstatic void *more(void) { return create_motion_path_for_insert(0, 0, 0); }\n}' \
    "builds a Motion: create_motion_path_for_insert"
case_of "a Motion decorated on subplans" nodes/join_planner.c \
    's{\z}{\nstatic void more(void) { cdbllize_decorate_subplans_with_motions(0, 0); }\n}' \
    "builds a Motion: cdbllize_decorate_subplans_with_motions"
case_of "a builder and its call on two lines" nodes/agg_planner.c \
    's{\z}{\nstatic void *more(void) { return make_union_motion\n\t(0); }\n}' \
    "builds a Motion: make_union_motion ("
case_of "a Motion by newNode" nodes/limit_planner.c \
    's{\z}{\nstatic void *more(void) { return newNode(sizeof(Motion), T_Motion); }\n}' \
    "builds a Motion: newNode"
case_of "a CdbMotionPath not copied whole" nodes/limit_planner.c \
    's{(copy = makeNode\(CdbMotionPath\);)\n\t\t\*copy = \*\(CdbMotionPath \*\) path;}{$1\n\t\tcopy->subpath = path;}' \
    "a CdbMotionPath not copied whole"
case_of "a locus set" nodes/limit_planner.c \
    's{(copy->subpath = below;)}{$1\n\t\tcopy->path.locus = path->locus;}' \
    "limit_planner.c:1[0-9][0-9]: builds a Motion: .locus ="
case_of "a locus made" nodes/agg_planner.c \
    's{\z}{\nstatic void more(CdbPathLocus *l) { CdbPathLocus_MakeGeneral(l); }\n}' \
    "builds a Motion: CdbPathLocus_MakeGeneral("
case_of "a Motion's field written" nodes/module.c \
    's{\z}{\nstatic void more(Motion *motion) { motion->motionType = 0; }\n}' \
    "module.c:[0-9]*: writes a field of a Motion: motionType"
case_of "a field of a cast Motion written" nodes/module.c \
    's{\z}{\nstatic void more(Plan *plan) { ((Motion *) plan)->plan.targetlist = NIL; }\n}' \
    "writes a field of a Motion: plan.targetlist"
case_of "a field of castNode's Motion written" nodes/module.c \
    's{\z}{\nstatic void more(Plan *plan) { castNode(Motion, plan)->sendSorted = false; }\n}' \
    "writes a field of a Motion: sendSorted"
case_of "a Motion's child written" nodes/module.c \
    's{\z}{\nstatic void more(Motion *motion, Plan *below) { motion->plan.lefttree = below; }\n}' ""
case_of "a Motion's child written over two lines" nodes/module.c \
    's{\z}{\nstatic void more(Motion *motion, Plan *below) { motion->plan\n\t.lefttree = below; }\n}' ""
case_of "a Motion's field read" nodes/module.c \
    's{\z}{\nstatic int more(Motion *motion) { return motion->motionType == 0; }\n}' ""
case_of "a Motion's field in a comment" nodes/module.c \
    's{\z}{\n/* A Motion *motion keeps motion->motionType = its kind. */\n}' ""

if [ "$failures" -ne 0 ]; then
    echo "test-check-greengage: $failures failed"
    exit 1
fi
echo "test-check-greengage: all passed"
