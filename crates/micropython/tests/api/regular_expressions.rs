//! The module `re`.

use crate::common::*;
use micropython::Error;

/// Run a script with a new interpreter. The result is its output. The error is the line of the
/// type and the message.
fn run(script: &str) -> Result<String, String> {
    let mut host = TestHost::default();
    with(&mut host, |python| {
        python.execute(script).map_err(|error| error.to_string())
    })?;
    Ok(host.text().to_owned())
}

/// Each expression raises an exception of this type.
fn raises(exception: &str, expressions: &[&str]) {
    for expression in expressions {
        let error = run(&format!("import re\n{expression}")).expect_err(expression);
        assert!(error.starts_with(exception), "{expression}: {error}");
    }
}

#[test]
fn match_and_search() {
    let output = run(r"
import re
m = re.search('(\\w+)@(\\w+)(\\.org)?', 'to: ann@example.')
print(m.group(0), m.groups(), m.span(), m.start(2), m.end(1), m.span(3))
print(re.match('b', 'ab'), re.match('a|b', 'b').group(0), re.search('^b', 'ab'), re.search('b$', 'ab').span())
p = re.compile('[^a-c\\d]+?')
print(p.match('xyz').group(0), p.search('a1x').group(0), p.match('a'), p.search('xax', 1).start())
print(re.match('(?:ab)*c?', 'ababc').group(0), re.match(b'\\S+', b'a\xff b').group(0))
")
    .unwrap();
    assert_eq!(
        output,
        "ann@example ('ann', 'example', None) (4, 15) 8 7 (-1, -1)\n\
         None b None (1, 2)\n\
         x x None 2\n\
         ababc b'a\\xff'\n"
    );
}

#[test]
fn split_and_substitute() {
    let output = run(r"
import re
print(re.compile('[,;] *').split('a, b;c'), re.compile(',').split('a,b,c', 1))
print(re.sub('(\\w)(\\d)', '\\2\\g<1>', 'a1 b2 c'), re.sub('a', '-', 'aaa', 2), re.sub('x', '-', 'abc'))
print(re.sub('\\d+', lambda m: '<' + m.group(0) + '>', '10 and 20'), re.sub(b'a', b'b', b'aa'))
")
    .unwrap();
    assert_eq!(
        output,
        "['a', 'b', 'c'] ['a', 'b,c']\n\
         1a 2b c --a abc\n\
         <10> and <20> b'bb'\n"
    );
}

/// The matcher reads bytes. A position counts characters. A text that is not UTF-8 is an error.
#[test]
fn characters_that_are_not_ascii() {
    let output = run(r"
import re
m = re.search('é(.*)x', 'aéüx')
print(m.group(1), m.span(), re.sub('é', 'ü', 'aéb'), re.match('.*', 'éü').group(0))
")
    .unwrap();
    assert_eq!(output, "ü (1, 4) aüb éü\n");
    raises(
        "UnicodeError",
        &[
            "re.match('.', 'é').group(0)",
            "re.sub('.$', '', 'é')",
            "re.sub('a', b'\\xff', 'a')",
        ],
    );
}

#[test]
fn errors() {
    raises(
        "ValueError",
        &[
            "re.compile('(')",
            "re.compile('a)')",
            "re.compile('*')",
            "re.compile('[a')",
            "re.compile('a\\\\')",
            "re.compile('(?P<n>a)')",
            "re.compile('(?=a)')",
            "re.compile('a' * 200 + '|b')",
        ],
    );
    raises(
        "TypeError",
        &[
            "re.compile(1)",
            "re.match('a', 1)",
            "re.sub('a', 1, 'a')",
            "re.match('a', 'a').group()",
            "class P(type(re.compile('a'))): pass\nP.split('a', 'a')",
            "class M(type(re.match('a', 'a'))): pass\nM.groups('a')",
        ],
    );
    raises(
        "IndexError",
        &["re.match('a', 'a').group(1)", "re.sub('a', '\\\\1', 'a')"],
    );
    raises("NotImplementedError", &["re.compile('(a)').split('ba')"]);
    raises(
        "AttributeError",
        &[
            "re.findall",
            "re.escape",
            "re.split",
            "re.error",
            "re.IGNORECASE",
        ],
    );
}

/// The differences from CPython in `documentation/reference/language.md` that raise no exception.
#[test]
fn differences() {
    let output = run(r"
import re
def find(pattern, text):
    m = re.search(pattern, text)
    print(m and (m.group(0), m.span()), end=';')
find('a{3}', 'aaa')
find('a{3}', 'a{3}')
find('\\b', 'ab')
find('\\n', '\nn')
find('\n', '\nn')
find('a.b', 'a\nb')
find('a$', 'a\n')
find('a\0b', 'ac')
find('(a)\\1', 'aa1')
find('[]a]', 'a')
find('[\\]a]', 'a')
find('[z-a]', 'z')
find('é?x', 'x')
find('(?:é)?x', 'x')
find('é+', 'éé')
find('(?:é)+', 'éé')
p = re.compile('a')
print(p.search('éa', 2).span(), p.search('aba', 1, 2), p.match('aa', 1, 0), re.compile('a*').match('aa', 1, 0).span())
print(re.sub('a', '\\n\\&\\\\', 'a'), re.sub('a', '', 'aa', -1), p.split(b'bab', -1), re.sub('A', '', 'a', 0, 2))
print(re.sub('x*', '-', 'abc'), re.sub('a', 'x\0y', 'a'), re.compile('x*').split('abc'))
")
    .unwrap();
    assert_eq!(
        output,
        "None;('a{3}', (0, 4));('b', (1, 2));('n', (1, 2));('\\n', (0, 1));\
         ('a\\nb', (0, 3));None;('a', (0, 1));\
         ('a1', (1, 3));None;('a', (0, 1));None;None;('x', (0, 1));('é', (0, 1));('éé', (0, 2));\
         (1, 2) None None (1, 1)\n\
         n&\\  [b'b', b'b'] a\n\
         abc x ['abc']\n"
    );
}

/// MicroPython reads after the end of these patterns. A `]` in the next text then ends the class.
#[test]
fn a_range_with_no_end() {
    for length in 0..40 {
        let output = run(&format!(
            "
import re
texts = []
for i in range(50):
    texts.append(''.join(['x' * {length}, '[a-']))
    texts.append(']'.join(['x' * {length}, ']]]', '']))
count = 0
for i in range(50):
    try:
        re.compile(texts[2 * i])
    except ValueError:
        count += 1
print(count)
"
        ))
        .unwrap();
        assert_eq!(output, "50\n", "{length}");
    }
}

/// The function of `sub` can keep each match object.
#[test]
fn a_match_that_the_script_keeps() {
    let output = run(r"
import re
kept = []
def replace(match):
    kept.append(match)
    return re.sub('b', '', 'xb')
print(re.sub('(a.)', replace, 'zabac'))
def other(*numbers):
    return sum(numbers)
other(*range(50))
print([m.group(1) for m in kept], [m.span() for m in kept])
")
    .unwrap();
    assert_eq!(output, "zxx\n['ab', 'ac'] [(1, 3), (3, 5)]\n");
}

/// The collector runs in the function of `sub`, and while `sub` copies the result of the function.
#[test]
fn a_collection_in_sub() {
    let output = run(r"
import re
def replace(match):
    kept = [bytes([i] * 40) for i in range(100)]
    return ''.join(['r' for i in range(60)])
right = '-'.join([''] + ['r' * 60] * 10)
for i in range(3):
    pattern = '|'.join(['(ab', 'ba)'])
    print(re.sub(''.join([pattern, 'c+']), replace, '-abc' * 10) == right)
")
    .unwrap();
    assert_eq!(output, "True\nTrue\nTrue\n");
}

#[test]
fn a_deep_search() {
    raises(
        "RuntimeError",
        &[
            "re.match('(a*)*', 'b')",
            "re.match('.*', 'a' * 50000)",
            "re.match('(a?)*b', 'aac')",
            "re.compile('(' * 5000)",
        ],
    );
}

/// The number of steps doubles with each letter. The search would need years.
const SLOW: &str = "
import re
try:
    re.match('(a|a)*b', 'a' * 60)
except KeyboardInterrupt:
    print('interrupt')";

#[test]
fn stop_and_interrupt_a_slow_search() {
    let mut host = TestHost {
        polls_before_stop: Some(1000),
        ..TestHost::default()
    };
    with(&mut host, |python| {
        assert!(matches!(python.execute(SLOW), Err(Error::Abort)));
    });
    let mut host = TestHost {
        interrupts: 1000..1001,
        ..TestHost::default()
    };
    with(&mut host, |python| python.execute(SLOW).unwrap());
    assert_eq!(host.text(), "interrupt\n");
}
