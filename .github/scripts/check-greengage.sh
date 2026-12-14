#!/bin/sh
# The checks of the two rules of the contract of greengage
# (openspec/specs/greengage/contract.md), over the code Tessera ships:
# the modules, the Parquet wrapper, the public headers, the crates with
# their manifests, and the makefiles. Not read: the tools in tools/,
# which measure a cluster and name the core they drive, and the
# generator of a header for an older core,
# include/compat/pg14/gen_fmgroids.py, which compares two cores'
# catalogs by their names; neither is shipped.
#   check-greengage.sh
# 1. "No name of Greengage in the code": outside comments and literals,
#    no word of the code names Greengage, so that a core is told by
#    what it has (TESS_MPP, TESS_PG_MAJOR, a fork's macros). A path,
#    such as test/greengage or docs/greengage.md, is no such word.
# 2. "No Motion of Tessera's own", in the C code outside comments and
#    literals: no call of a function of the Greenplum family that builds
#    a Motion, its path or a path's locus; no Motion made by makeNode or
#    newNode; a CdbMotionPath made by makeNode only as a whole copy of
#    another, its next statement `*copy = *motion;`; no write of a
#    `locus` field; and no write of a field of a Motion but its child,
#    `plan.lefttree`, through a pointer declared `Motion *`, a cast to
#    one or castNode(Motion, ...).
# Run from the root of the repository.
set -eu

git ls-files -- bridge runtime nodes kernels include crates parquet \
    '*.mk' Makefile '*/Makefile' |
    grep -E '\.(c|h|rs|mk|toml)$|Makefile$' | perl -e '
    my @files = <STDIN>;
    chomp @files;
    my $fail = 0;
    my $builders = qr{
        \b(?:cdbpath_create_\w*motion\w*|cdbpath_motion_for_\w+
          |create_motion_path_for_\w+|create_motion_plan
          |make_\w*motion\w*|cdbllize_\w*motion\w*
          |CdbPathLocus_Make\w*)\s*\(
      | \bmakeNode\s*\(\s*(?:Motion|MotionPath)\s*\)
      | \bnewNode\s*\([^;]*\bT_(?:Motion|CdbMotionPath)\b
      | (?:\.|->)\s*locus\s*=(?!=)
    }x;
    my $copy = qr{\bmakeNode\s*\(\s*CdbMotionPath\s*\)\s*;\s*\*\s*(\w+)\s*=\s*\*};
    my $made = qr{\bmakeNode\s*\(\s*CdbMotionPath\s*\)};
    for my $file (@files) {
        open(my $in, "<", $file) or die "$file: $!";
        local $/;
        my $text = <$in>;
        close $in;
        # Comments and literals become blanks, their lines kept.
        my $blank = sub { my $s = shift; $s =~ s/[^\n]/ /g; $s };
        if ($file =~ /(\.mk|Makefile|\.toml)$/) {
            $text =~ s{"(?:\\.|[^"\\\n])*"|\x27[^\x27\n]*\x27|(?<!\\)#[^\n]*}{$blank->($&)}ge;
        } elsif ($file =~ /\.rs$/) {
            $text =~ s{(?<c>/\*(?:[^/*]|/(?!\*)|\*(?!/)|(?&c))*\*/)|//[^\n]*|\bb?r(?<h>\#*)".*?"\k<h>|b?"(?:\\.|[^"\\])*"|b?\x27(?:\\.|[^\x27\\\n])\x27}{$blank->($&)}gse;
        } else {
            $text =~ s{/\*.*?\*/|//[^\n]*|"(?:\\.|[^"\\\n])*"|\x27(?:\\.|[^\x27\\\n])+\x27}{$blank->($&)}gse;
        }
        my $at = sub { 1 + (substr($text, 0, $_[0]) =~ tr/\n//) };
        my $words = $text;
        $words =~ s{[\w.-]*/greengage\b[\w./-]*}{$blank->($&)}ge;
        while ($words =~ /greengage/gi) {
            printf STDERR "check-greengage: %s:%d: names Greengage outside a comment\n",
                $file, $at->($-[0]);
            $fail = 1;
        }
        next unless $file =~ /\.[ch]$/;
        while ($text =~ /$builders/g) {
            my $line = $at->($-[0]);
            (my $what = $&) =~ s/\s+/ /g;
            printf STDERR "check-greengage: %s:%d: builds a Motion: %s\n",
                $file, $line, $what;
            $fail = 1;
        }
        # The names of pointers to a Motion in the file, then each write
        # of a field through one of them, a cast or castNode.
        my %motions = map { $_ => 1 } $text =~ /\bMotion\s*\*\s*(\w+)/g;
        my $names = join("|", map { quotemeta } sort keys %motions) || "(?!)";
        while ($text =~ m{
                (?: \(\s*\(\s*Motion\s*\*\s*\)\s*\w+\s*\)
                  | \bcastNode\s*\(\s*Motion\s*,\s*\w+\s*\)
                  | \b(?:$names)\b )
                \s*->\s*(\w+(?:\s*(?:\.|->)\s*\w+)*)\s*=(?!=)
              }xg) {
            my ($start, $field) = ($-[0], $1);
            $field =~ s/\s+//g;
            next if $field eq "plan.lefttree";
            printf STDERR "check-greengage: %s:%d: writes a field of a Motion: %s\n",
                $file, $at->($start), $field;
            $fail = 1;
        }
        while ($text =~ /$made/g) {
            my $start = $-[0];
            next if substr($text, $start) =~ /\A$copy/;
            printf STDERR "check-greengage: %s:%d: builds a Motion: a CdbMotionPath not copied whole\n",
                $file, $at->($start);
            $fail = 1;
        }
    }
    exit $fail;
' || {
    echo "check-greengage: failed" >&2
    exit 1
}
