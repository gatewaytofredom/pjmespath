from collections import OrderedDict
from typing import Any

import jmespath
import pjmespath
from hypothesis import given, settings
from hypothesis import strategies as st

json_scalars = st.one_of(
    st.none(),
    st.booleans(),
    st.integers(min_value=-1000, max_value=1000),
    st.floats(allow_nan=False, allow_infinity=False, width=32),
    st.text(alphabet=st.characters(blacklist_categories=("Cs",)), max_size=12),
)

json_data: st.SearchStrategy[Any] = st.recursive(
    json_scalars,
    lambda children: st.one_of(
        st.lists(children, max_size=6),
        st.dictionaries(
            st.text(alphabet="abcdef0123_", min_size=1, max_size=6),
            children,
            max_size=6,
        ),
    ),
    max_leaves=20,
)

field_names = st.sampled_from(["a", "b", "c", "d", "e", "x", "y", "z", "_0"])

simple_exprs = st.one_of(
    field_names,
    st.builds(lambda a, b: f"{a}.{b}", field_names, field_names),
    st.builds(lambda a, b, c: f"{a}.{b}.{c}", field_names, field_names, field_names),
    st.builds(lambda a, i: f"{a}[{i}]", field_names, st.integers(-3, 3)),
    st.builds(lambda a, b: f"{a}[*].{b}", field_names, field_names),
    st.builds(lambda a, b: f"{a}.*.{b}", field_names, field_names),
    st.builds(lambda a, b: f"{a}[].{b}", field_names, field_names),
    st.builds(lambda a, b, c: f"{a}[?{b} != null].{c}", field_names, field_names, field_names),
    st.builds(lambda a, b, c: f"{a} | {b}.{c}", field_names, field_names, field_names),
    st.builds(lambda a, b: f"{{k1: {a}, k2: {b}}}", field_names, field_names),
    st.builds(lambda a, b: f"[{a}, {b}]", field_names, field_names),
    st.builds(lambda a, b: f"{a} || {b}", field_names, field_names),
    st.builds(lambda a, b: f"{a} && {b}", field_names, field_names),
    st.builds(lambda a: f"!{a}", field_names),
    st.builds(lambda a: f"length({a})", field_names),
    st.builds(lambda a: f"keys({a})", field_names),
    st.builds(lambda a: f"values({a})", field_names),
    st.builds(lambda a: f"type({a})", field_names),
    st.builds(lambda a: f"to_string({a})", field_names),
    st.builds(lambda a: f"to_number({a})", field_names),
    st.builds(lambda a: f"to_array({a})", field_names),
)


@given(expr=simple_exprs, data=json_data)
@settings(max_examples=200, deadline=None)
def test_differential_search(expr: str, data: Any) -> None:
    try:
        expected = jmespath.search(expr, data)
    except jmespath.exceptions.JMESPathError as ref_err:
        try:
            pjmespath.search(expr, data)
        except pjmespath.exceptions.JMESPathError as our_err:
            assert type(our_err).__name__ == type(ref_err).__name__
            return
        raise AssertionError(f"Expected {type(ref_err).__name__} for {expr!r} on {data!r}") from ref_err
    actual = pjmespath.search(expr, data)
    assert actual == expected


@given(data=json_data)
@settings(max_examples=80, deadline=None)
def test_differential_compiled_and_options(data: Any) -> None:
    expr = "{first: a, second: b, third: c}"
    opts_ref = jmespath.Options(dict_cls=OrderedDict)
    opts_our = pjmespath.Options(dict_cls=OrderedDict)
    expected = jmespath.compile(expr).search(data, options=opts_ref)
    actual = pjmespath.compile(expr).search(data, options=opts_our)
    assert actual == expected
    if expected is not None:
        assert type(actual) is OrderedDict
        assert list(actual.keys()) == list(expected.keys())
