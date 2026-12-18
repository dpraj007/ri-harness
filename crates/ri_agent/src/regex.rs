//! A small case-insensitive regular-expression matcher for Pi's error classifiers (`retry.ts`).
//!
//! Supports what those patterns use, with JavaScript's meaning: literals, `.` (any character but a
//! line terminator), classes `[...]` with ranges and `^`, `\s \S \d \D \w \W`, groups `(?:..)` and
//! `(..)`, `|`, the quantifiers `? * +` (lazy forms too: laziness cannot change whether a pattern
//! matches), `^` and `$` for the whole input, and negative look-behind / look-ahead of one character
//! (`(?<![a-z0-9])`, `(?![0-9])`). Case folding is ASCII only, which is exactly what JavaScript's `i`
//! flag does for these ASCII patterns.
//!
//! Matching simulates all threads at once (a Pike VM), so it takes time linear in the text and never
//! recurses on it. The parser recurses on the pattern, which is a literal in this crate.

/// Deepest group nesting the parser accepts.
const MAX_NESTING: usize = 32;

#[derive(Debug, Clone)]
struct ClassSet {
    ranges: Vec<(char, char)>,
    negated: bool,
}

impl ClassSet {
    fn single(c: char) -> ClassSet {
        ClassSet {
            ranges: vec![(c, c)],
            negated: false,
        }
    }

    fn contains_exact(&self, c: char) -> bool {
        self.ranges
            .iter()
            .any(|r: &(char, char)| r.0 <= c && c <= r.1)
    }

    fn matches(&self, c: char) -> bool {
        let found = self.contains_exact(c)
            || self.contains_exact(c.to_ascii_lowercase())
            || self.contains_exact(c.to_ascii_uppercase());
        found != self.negated
    }
}

#[derive(Debug, Clone)]
enum Node {
    Char(char),
    Any,
    Class(ClassSet),
    Start,
    End,
    NotBehind(ClassSet),
    NotAhead(ClassSet),
    Concat(Vec<Node>),
    Alt(Vec<Node>),
    Repeat {
        node: Box<Node>,
        min: u32,
        many: bool,
    },
}

#[derive(Debug, Clone)]
enum Inst {
    Char(char),
    Any,
    Class(ClassSet),
    Split(usize, usize),
    Jmp(usize),
    Start,
    End,
    NotBehind(ClassSet),
    NotAhead(ClassSet),
    Match,
}

/// A compiled pattern.
#[derive(Debug, Clone)]
pub struct Regex {
    program: Vec<Inst>,
}

impl Regex {
    /// Compiles `pattern`, or says why it is not supported.
    pub fn new(pattern: &str) -> Result<Regex, String> {
        let chars: Vec<char> = pattern.chars().collect();
        let mut parser = Parser {
            chars: chars.as_slice(),
            pos: 0,
        };
        let node = parser.alternation(0)?;
        if parser.pos != chars.len() {
            return Err(format!("unexpected ')' at {} in {pattern}", parser.pos));
        }
        let mut program: Vec<Inst> = Vec::new();
        compile(&node, &mut program);
        program.push(Inst::Match);
        Ok(Regex { program })
    }

    /// Whether the pattern matches anywhere in `text` (JavaScript's `RegExp.prototype.test` with `i`).
    pub fn is_match(&self, text: &str) -> bool {
        let chars: Vec<char> = text.chars().collect();
        let size = self.program.len();
        let mut current: Vec<usize> = Vec::with_capacity(size);
        let mut next: Vec<usize> = Vec::with_capacity(size);
        let mut marks: Vec<usize> = vec![usize::MAX; size];
        let mut stack: Vec<usize> = Vec::new();
        for pos in 0..=chars.len() {
            self.add(
                &mut current,
                &mut marks,
                &mut stack,
                0,
                pos,
                chars.as_slice(),
            );
            let here = chars.get(pos).copied();
            for pc in current.iter().copied() {
                let advance = match (self.program.get(pc), here) {
                    (Some(Inst::Match), _) => return true,
                    (Some(Inst::Char(want)), Some(c)) => c.to_ascii_lowercase() == *want,
                    (Some(Inst::Any), Some(c)) => !is_line_terminator(c),
                    (Some(Inst::Class(set)), Some(c)) => set.matches(c),
                    _ => false,
                };
                if advance {
                    self.add(
                        &mut next,
                        &mut marks,
                        &mut stack,
                        pc + 1,
                        pos + 1,
                        chars.as_slice(),
                    );
                }
            }
            current.clear();
            std::mem::swap(&mut current, &mut next);
        }
        false
    }

    /// Adds `start` and everything reachable from it without consuming input. `marks` holds, per
    /// instruction, the position it was last added at.
    fn add(
        &self,
        list: &mut Vec<usize>,
        marks: &mut [usize],
        stack: &mut Vec<usize>,
        start: usize,
        pos: usize,
        text: &[char],
    ) {
        stack.push(start);
        while let Some(pc) = stack.pop() {
            match marks.get_mut(pc) {
                Some(mark) if *mark != pos => *mark = pos,
                _ => continue,
            }
            let before = if pos == 0 {
                None
            } else {
                text.get(pos - 1).copied()
            };
            let after = text.get(pos).copied();
            match self.program.get(pc) {
                Some(Inst::Split(a, b)) => {
                    stack.push(*b);
                    stack.push(*a);
                }
                Some(Inst::Jmp(to)) => stack.push(*to),
                Some(Inst::Start) => {
                    if pos == 0 {
                        stack.push(pc + 1);
                    }
                }
                Some(Inst::End) => {
                    if after.is_none() {
                        stack.push(pc + 1);
                    }
                }
                Some(Inst::NotBehind(set)) => {
                    if !before.map(|c: char| set.matches(c)).unwrap_or(false) {
                        stack.push(pc + 1);
                    }
                }
                Some(Inst::NotAhead(set)) => {
                    if !after.map(|c: char| set.matches(c)).unwrap_or(false) {
                        stack.push(pc + 1);
                    }
                }
                Some(_) => list.push(pc),
                None => {}
            }
        }
    }
}

fn is_line_terminator(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}')
}

fn compile(node: &Node, program: &mut Vec<Inst>) {
    match node {
        Node::Char(c) => program.push(Inst::Char(c.to_ascii_lowercase())),
        Node::Any => program.push(Inst::Any),
        Node::Class(set) => program.push(Inst::Class(set.clone())),
        Node::Start => program.push(Inst::Start),
        Node::End => program.push(Inst::End),
        Node::NotBehind(set) => program.push(Inst::NotBehind(set.clone())),
        Node::NotAhead(set) => program.push(Inst::NotAhead(set.clone())),
        Node::Concat(parts) => {
            for part in parts {
                compile(part, program);
            }
        }
        Node::Alt(branches) => compile_alt(branches.as_slice(), program),
        Node::Repeat { node, min, many } => {
            for _ in 0..*min {
                compile(node, program);
            }
            let split = program.len();
            program.push(Inst::Split(0, 0));
            compile(node, program);
            if *many {
                program.push(Inst::Jmp(split));
            }
            let exit = program.len();
            if let Some(slot) = program.get_mut(split) {
                *slot = Inst::Split(split + 1, exit);
            }
        }
    }
}

fn compile_alt(branches: &[Node], program: &mut Vec<Inst>) {
    let Some((first, rest)) = branches.split_first() else {
        return;
    };
    if rest.is_empty() {
        compile(first, program);
        return;
    }
    let split = program.len();
    program.push(Inst::Split(0, 0));
    compile(first, program);
    let jump = program.len();
    program.push(Inst::Jmp(0));
    let second = program.len();
    compile_alt(rest, program);
    let exit = program.len();
    if let Some(slot) = program.get_mut(split) {
        *slot = Inst::Split(split + 1, second);
    }
    if let Some(slot) = program.get_mut(jump) {
        *slot = Inst::Jmp(exit);
    }
}

struct Parser<'a> {
    chars: &'a [char],
    pos: usize,
}

impl Parser<'_> {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn eat(&mut self, text: &str) -> bool {
        let wanted: Vec<char> = text.chars().collect();
        let end = self.pos + wanted.len();
        let window: Option<&[char]> = self.chars.get(self.pos..end);
        if window == Some(wanted.as_slice()) {
            self.pos = end;
            true
        } else {
            false
        }
    }

    fn alternation(&mut self, depth: usize) -> Result<Node, String> {
        if depth > MAX_NESTING {
            return Err(String::from("groups nested too deeply"));
        }
        let mut branches: Vec<Node> = vec![self.concatenation(depth)?];
        while self.peek() == Some('|') {
            self.pos += 1;
            branches.push(self.concatenation(depth)?);
        }
        Ok(if branches.len() == 1 {
            branches.pop().unwrap_or(Node::Concat(Vec::new()))
        } else {
            Node::Alt(branches)
        })
    }

    fn concatenation(&mut self, depth: usize) -> Result<Node, String> {
        let mut parts: Vec<Node> = Vec::new();
        while let Some(c) = self.peek() {
            if c == '|' || c == ')' {
                break;
            }
            let atom = self.atom(depth)?;
            parts.push(self.quantified(atom)?);
        }
        Ok(Node::Concat(parts))
    }

    fn quantified(&mut self, atom: Node) -> Result<Node, String> {
        let (min, many) = match self.peek() {
            Some('?') => (0, false),
            Some('*') => (0, true),
            Some('+') => (1, true),
            Some('{') => return Err(String::from("counted repetition is not supported")),
            _ => return Ok(atom),
        };
        self.pos += 1;
        if self.peek() == Some('?') {
            self.pos += 1;
        }
        if min == 1 {
            return Ok(Node::Concat(vec![
                atom.clone(),
                Node::Repeat {
                    node: Box::new(atom),
                    min: 0,
                    many: true,
                },
            ]));
        }
        Ok(Node::Repeat {
            node: Box::new(atom),
            min,
            many,
        })
    }

    fn atom(&mut self, depth: usize) -> Result<Node, String> {
        let Some(c) = self.peek() else {
            return Err(String::from("unexpected end of pattern"));
        };
        self.pos += 1;
        match c {
            '.' => Ok(Node::Any),
            '^' => Ok(Node::Start),
            '$' => Ok(Node::End),
            '[' => Ok(Node::Class(self.class()?)),
            '\\' => self.escape(),
            '(' => self.group(depth),
            '*' | '+' | '?' => Err(String::from("nothing to repeat")),
            other => Ok(Node::Char(other)),
        }
    }

    fn group(&mut self, depth: usize) -> Result<Node, String> {
        let node = if self.eat("?<!") {
            Node::NotBehind(self.single_character_set()?)
        } else if self.eat("?!") {
            Node::NotAhead(self.single_character_set()?)
        } else {
            self.eat("?:");
            self.alternation(depth + 1)?
        };
        if self.peek() != Some(')') {
            return Err(String::from("missing ')'"));
        }
        self.pos += 1;
        Ok(node)
    }

    /// The single character or class inside a look-around.
    fn single_character_set(&mut self) -> Result<ClassSet, String> {
        match self.atom(0)? {
            Node::Char(c) => Ok(ClassSet::single(c)),
            Node::Class(set) => Ok(set),
            _ => Err(String::from("look-around must hold one character or class")),
        }
    }

    fn escape(&mut self) -> Result<Node, String> {
        let Some(c) = self.peek() else {
            return Err(String::from("pattern ends with '\\'"));
        };
        self.pos += 1;
        Ok(match shorthand(c) {
            Some(set) => Node::Class(set),
            None => Node::Char(c),
        })
    }

    fn class(&mut self) -> Result<ClassSet, String> {
        let mut set = ClassSet {
            ranges: Vec::new(),
            negated: false,
        };
        if self.peek() == Some('^') {
            self.pos += 1;
            set.negated = true;
        }
        loop {
            let Some(c) = self.peek() else {
                return Err(String::from("missing ']'"));
            };
            self.pos += 1;
            if c == ']' {
                return Ok(set);
            }
            let low = if c == '\\' {
                let Some(e) = self.peek() else {
                    return Err(String::from("missing ']'"));
                };
                self.pos += 1;
                if let Some(inner) = shorthand(e) {
                    if inner.negated {
                        return Err(String::from("negated shorthand inside a class"));
                    }
                    set.ranges.extend(inner.ranges);
                    continue;
                }
                e
            } else {
                c
            };
            if self.peek() == Some('-')
                && self
                    .chars
                    .get(self.pos + 1)
                    .is_some_and(|n: &char| *n != ']')
            {
                let high = self.chars.get(self.pos + 1).copied().unwrap_or(low);
                self.pos += 2;
                set.ranges.push((low, high));
            } else {
                set.ranges.push((low, low));
            }
        }
    }
}

/// `\s \S \d \D \w \W` with JavaScript's members.
fn shorthand(c: char) -> Option<ClassSet> {
    let (ranges, negated): (Vec<(char, char)>, bool) = match c {
        's' | 'S' => (
            vec![
                ('\t', '\r'),
                (' ', ' '),
                ('\u{A0}', '\u{A0}'),
                ('\u{1680}', '\u{1680}'),
                ('\u{2000}', '\u{200A}'),
                ('\u{2028}', '\u{2029}'),
                ('\u{202F}', '\u{202F}'),
                ('\u{205F}', '\u{205F}'),
                ('\u{3000}', '\u{3000}'),
                ('\u{FEFF}', '\u{FEFF}'),
            ],
            c == 'S',
        ),
        'd' | 'D' => (vec![('0', '9')], c == 'D'),
        'w' | 'W' => (
            vec![('a', 'z'), ('A', 'Z'), ('0', '9'), ('_', '_')],
            c == 'W',
        ),
        _ => return None,
    };
    Some(ClassSet { ranges, negated })
}
