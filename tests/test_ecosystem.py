from collections import OrderedDict
from decimal import Decimal

import jmespath
import pjmespath


class CustomFunctions(pjmespath.functions.Functions):
    @pjmespath.functions.signature({"types": ["string"]})
    def _func_upper(self, s: str) -> str:
        return s.upper()


def test_custom_functions_and_dict_cls() -> None:
    data = {"name": "alice", "role": "admin"}
    opts = pjmespath.Options(dict_cls=OrderedDict, custom_functions=CustomFunctions())
    res = pjmespath.search("{u: upper(name), r: role}", data, options=opts)
    assert isinstance(res, OrderedDict)
    assert res == OrderedDict([("u", "ALICE"), ("r", "admin")])


def test_zero_and_bool_semantics() -> None:
    data = {"z": 0, "zf": 0.0, "one": 1, "t": True, "f": False}
    assert pjmespath.search("!z", data) is False
    assert pjmespath.search("!zf", data) is False
    assert pjmespath.search("!f", data) is True
    assert pjmespath.search("z == `false`", data) is False
    assert pjmespath.search("one == `true`", data) is False
    assert pjmespath.search("z || 'fallback'", data) == 0


def test_ast_and_repr_compat() -> None:
    ref = jmespath.compile("foo.bar[0]")
    our = pjmespath.compile("foo.bar[0]")
    assert our.parsed == ref.parsed
    assert our.expression == ref.expression
    assert "digraph AST" in our._render_dot_file()


def test_decimal_numeric_comparisons() -> None:
    d = Decimal("3")
    assert pjmespath.search("[?a >= `1`].a", [{"a": d}]) == [d]
    assert pjmespath.search("[?a == `3`].a", [{"a": d}]) == [d]
    assert pjmespath.search("!a", {"a": Decimal("0")}) is False
