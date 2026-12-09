//! PostgreSQL's tree of a pattern, which says how a match is divided
//! among the pattern's parts (`parse`, `parsebranch` and `parseqatom` in
//! PostgreSQL's `src/backend/regex/regcomp.c`), for the forms the crate
//! takes.
//!
//! A branch gathers its parts into one plain part until it meets a part
//! with a group that captures; there it becomes a concatenation of what
//! came before and of a second concatenation, that part and the rest of
//! the branch built the same way, an empty side dropped. A group that
//! captures is a capture node over the tree of its contents; a group
//! that does not capture, with one inside, is the tree of its contents.
//! Every other part is plain.
//!
//! PostgreSQL also keeps a plain node for a `^` alone before the first
//! group and for a `$` alone after the last. The crate takes those
//! anchors apart, as the flags of the parsed pattern; such a node takes
//! the empty piece in every division, so the crate drops it and divides
//! every match the same. Any other part that matches only the empty
//! piece, as `a{0}`, keeps its node, and so does a constraint elsewhere,
//! as `^` inside a group or `$` before a group: PostgreSQL's `parseqatom`
//! puts a constraint in the plain run of its branch, and the crate keeps
//! it a plain leaf there.

use crate::parse::Node;

/// A node of the tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Tree {
    /// A part with no group that captures, matched by an automaton.
    Plain(Node),
    /// A group that captures over its contents' tree.
    Capture { group: u32, tree: Box<Tree> },
    /// A concatenation: the left side gets the longest piece that lets
    /// the right side match the rest.
    Concat(Box<Tree>, Box<Tree>),
}

/// The tree of a parsed pattern, its anchors aside.
pub(crate) fn tree(node: &Node) -> Tree {
    if !node.captures() {
        return Tree::Plain(node.clone());
    }
    match node {
        Node::Group {
            capture: Some(group),
            node,
        } => Tree::Capture {
            group: *group,
            tree: Box::new(tree(node)),
        },
        Node::Group {
            capture: None,
            node,
        } => tree(node),
        Node::Concat(parts) => branch(parts),
        // The parser refuses `|` and quantifiers over a group that
        // captures, and the other parts hold none: these are plain.
        Node::Alt(_)
        | Node::Repeat { .. }
        | Node::Char(_)
        | Node::Any
        | Node::Class { .. }
        | Node::Constraint(_) => Tree::Plain(node.clone()),
    }
}

/// The tree of the parts of a branch, as `parseqatom` strings them.
fn branch(parts: &[Node]) -> Tree {
    let Some(first) = parts.iter().position(Node::captures) else {
        return plain(parts);
    };
    let (prefix, rest) = parts.split_at(first);
    let Some((atom, rest)) = rest.split_first() else {
        return plain(parts);
    };
    let atom = tree(atom);
    let right = if rest.is_empty() {
        atom
    } else {
        Tree::Concat(Box::new(atom), Box::new(branch(rest)))
    };
    if prefix.is_empty() {
        right
    } else {
        Tree::Concat(Box::new(plain(prefix)), Box::new(right))
    }
}

/// A plain part of one or more parts.
fn plain(parts: &[Node]) -> Tree {
    match parts {
        [only] => Tree::Plain(only.clone()),
        _ => Tree::Plain(Node::Concat(parts.to_vec())),
    }
}
