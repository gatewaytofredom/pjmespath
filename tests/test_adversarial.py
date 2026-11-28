from typing import Any

import jmespath
import pjmespath
import pytest


def test_empty_expression_raises() -> None:
    with pytest.raises(pjmespath.exceptions.EmptyExpressionError):
        pjmespath.search("", {"a": 1})
    with pytest.raises(pjmespath.exceptions.EmptyExpressionError):
        pjmespath.compile("")


def test_invalid_types_and_utf8() -> None:
    with pytest.raises(TypeError):
        pjmespath.search(123, {"a": 1})  # type: ignore[arg-type]
    with pytest.raises(UnicodeDecodeError):
        pjmespath.search(b"\xff\xfe", {"a": 1})
    with pytest.raises(UnicodeDecodeError):
        pjmespath.compile(bytearray(b"\x80\x81"))


def test_str_bytes_bytearray_inputs() -> None:
    data = {"foo": {"bar": [1, 2, 3]}}
    assert pjmespath.search("foo.bar[1]", data) == 2
    assert pjmespath.search(b"foo.bar[1]", data) == 2
    assert pjmespath.search(bytearray(b"foo.bar[1]"), data) == 2
    assert pjmespath.compile(b"foo.bar[-1]").search(data) == 3


def test_utf8_and_control_bytes_in_identifiers_and_literals() -> None:
    data = {"héllo\nworld": "🚀", "nul\x00key": 42}
    assert pjmespath.search('"héllo\\nworld"', data) == "🚀"
    assert pjmespath.search('"nul\\u0000key"', data) == 42
    assert pjmespath.search("'café \\'quote\\''", {}) == "café 'quote'"
    assert pjmespath.search('`{"emoji": "🎉", "n": 1}`', {}) == {"emoji": "🎉", "n": 1}


def test_deep_nesting_does_not_overflow_stack() -> None:
    deep_expr = "(" * 600 + "a" + ")" * 600
    with pytest.raises(pjmespath.exceptions.ParseError):
        pjmespath.compile(deep_expr)


def test_error_parity_with_jmespath() -> None:
    bad_exprs = [
        "foo.",
        "foo[",
        "foo[?a = b]",
        "foo(1, 2",
        "-",
        '"unclosed',
        "'unclosed",
        "`unclosed",
        '"func"(1)',
        "a[1:2:3:4]",
    ]
    for expr in bad_exprs:
        with pytest.raises(jmespath.exceptions.JMESPathError) as ref_exc:
            jmespath.compile(expr)
        with pytest.raises(pjmespath.exceptions.JMESPathError) as our_exc:
            pjmespath.compile(expr)
        assert type(our_exc.value).__name__ == type(ref_exc.value).__name__


def test_builtin_functions_and_errors() -> None:
    data: dict[str, Any] = {
        "nums": [3, 1, 4, 1, 5],
        "objs": [{"n": 2, "s": "b"}, {"n": 1, "s": "a"}],
        "s": "hello",
        "empty": [],
    }
    assert pjmespath.search("abs(`-5`)", data) == 5
    assert pjmespath.search("avg(nums)", data) == 2.8
    assert pjmespath.search("avg(empty)", data) is None
    assert pjmespath.search("not_null(missing, s)", data) == "hello"
    assert pjmespath.search("sort_by(objs, &n)[*].s", data) == ["a", "b"]
    assert pjmespath.search("min_by(objs, &n).s", data) == "a"
    assert pjmespath.search("max_by(objs, &n).s", data) == "b"
    assert pjmespath.search("map(&n, objs)", data) == [2, 1]
    assert pjmespath.search("join('-', ['a', 'b'])", data) == "a-b"
    assert pjmespath.search("reverse(s)", data) == "olleh"
    assert pjmespath.search("contains(nums, `4`)", data) is True
    assert pjmespath.search("starts_with(s, 'he')", data) is True
    assert pjmespath.search("ends_with(s, 'lo')", data) is True
    assert pjmespath.search('merge(`{"a": 1}`, `{"b": 2}`)', data) == {"a": 1, "b": 2}

    with pytest.raises(pjmespath.exceptions.UnknownFunctionError):
        pjmespath.search("no_such_fn(s)", data)
    with pytest.raises(pjmespath.exceptions.ArityError):
        pjmespath.search("abs(`1`, `2`)", data)
    with pytest.raises(pjmespath.exceptions.VariadictArityError):
        pjmespath.search("not_null()", data)
    with pytest.raises(pjmespath.exceptions.JMESPathTypeError):
        pjmespath.search("abs(s)", data)
