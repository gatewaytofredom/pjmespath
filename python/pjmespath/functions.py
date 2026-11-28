import json
import math
from collections.abc import Callable
from typing import Any, TypeVar

from pjmespath import exceptions
from pjmespath.compat import get_methods

FnT = TypeVar("FnT", bound=Callable[..., Any])

TYPES_MAP: dict[str, str] = {
    "bool": "boolean",
    "list": "array",
    "dict": "object",
    "NoneType": "null",
    "unicode": "string",
    "str": "string",
    "float": "number",
    "int": "number",
    "long": "number",
    "OrderedDict": "object",
    "_Projection": "array",
    "_Expression": "expref",
    "_RustExpression": "expref",
}

REVERSE_TYPES_MAP: dict[str, tuple[str, ...]] = {
    "boolean": ("bool",),
    "array": ("list", "_Projection"),
    "object": ("dict", "OrderedDict"),
    "null": ("NoneType",),
    "string": ("unicode", "str"),
    "number": ("float", "int", "long"),
    "expref": ("_Expression", "_RustExpression"),
}


def signature(*arguments: dict[str, Any]) -> Callable[[FnT], FnT]:
    def _record_signature(func: FnT) -> FnT:
        func.signature = arguments  # type: ignore[attr-defined]
        return func

    return _record_signature


class FunctionRegistry(type):
    FUNCTION_TABLE: dict[str, dict[str, Any]]

    def __init__(cls, name: str, bases: tuple[type[Any], ...], attrs: dict[str, Any]) -> None:
        cls._populate_function_table()
        super().__init__(name, bases, attrs)

    def _populate_function_table(cls) -> None:
        function_table: dict[str, dict[str, Any]] = {}
        for name, method in get_methods(cls):
            if not name.startswith("_func_"):
                continue
            sig = getattr(method, "signature", None)
            if sig is not None:
                function_table[name[6:]] = {
                    "function": method,
                    "signature": sig,
                }
        cls.FUNCTION_TABLE = function_table


class Functions(metaclass=FunctionRegistry):
    FUNCTION_TABLE: dict[str, dict[str, Any]] = {}

    def call_function(self, function_name: str, resolved_args: list[Any]) -> Any:
        try:
            spec = self.FUNCTION_TABLE[function_name]
        except KeyError as exc:
            raise exceptions.UnknownFunctionError(f"Unknown function: {function_name}()") from exc
        function = spec["function"]
        sig = spec["signature"]
        self._validate_arguments(resolved_args, sig, function_name)
        return function(self, *resolved_args)

    def _validate_arguments(
        self,
        args: list[Any],
        sig: tuple[dict[str, Any], ...],
        function_name: str,
    ) -> None:
        if sig and sig[-1].get("variadic"):
            if len(args) < len(sig):
                raise exceptions.VariadictArityError(len(sig), len(args), function_name)
        elif len(args) != len(sig):
            raise exceptions.ArityError(len(sig), len(args), function_name)
        self._type_check(args, sig, function_name)

    def _type_check(
        self,
        actual: list[Any],
        sig: tuple[dict[str, Any], ...],
        function_name: str,
    ) -> None:
        for i in range(len(sig)):
            allowed_types = sig[i]["types"]
            if allowed_types:
                self._type_check_single(actual[i], allowed_types, function_name)

    def _type_check_single(
        self,
        current: Any,
        types: list[str],
        function_name: str,
    ) -> None:
        allowed_types, allowed_subtypes = self._get_allowed_pytypes(types)
        actual_typename = type(current).__name__
        if actual_typename not in allowed_types:
            raise exceptions.JMESPathTypeError(
                function_name,
                current,
                self._convert_to_jmespath_type(actual_typename),
                types,
            )
        if allowed_subtypes:
            self._subtype_check(current, allowed_subtypes, types, function_name)

    def _get_allowed_pytypes(self, types: list[str]) -> tuple[list[str], list[tuple[str, ...]]]:
        allowed_types: list[str] = []
        allowed_subtypes: list[tuple[str, ...]] = []
        for t in types:
            parts = t.split("-", 1)
            if len(parts) == 2:
                type_, subtype = parts
                allowed_subtypes.append(REVERSE_TYPES_MAP[subtype])
            else:
                type_ = parts[0]
            allowed_types.extend(REVERSE_TYPES_MAP[type_])
        return allowed_types, allowed_subtypes

    def _subtype_check(
        self,
        current: list[Any],
        allowed_subtypes: list[tuple[str, ...]],
        types: list[str],
        function_name: str,
    ) -> None:
        if len(allowed_subtypes) == 1:
            subtypes_one = allowed_subtypes[0]
            for element in current:
                actual_typename = type(element).__name__
                if actual_typename not in subtypes_one:
                    raise exceptions.JMESPathTypeError(function_name, element, actual_typename, types)
        elif len(allowed_subtypes) > 1 and current:
            first = type(current[0]).__name__
            allowed: tuple[str, ...] | None = None
            for subtypes in allowed_subtypes:
                if first in subtypes:
                    allowed = subtypes
                    break
            if allowed is None:
                raise exceptions.JMESPathTypeError(function_name, current[0], first, types)
            for element in current:
                actual_typename = type(element).__name__
                if actual_typename not in allowed:
                    raise exceptions.JMESPathTypeError(function_name, element, actual_typename, types)

    @signature({"types": ["number"]})
    def _func_abs(self, arg: int | float) -> int | float:
        return abs(arg)

    @signature({"types": ["array-number"]})
    def _func_avg(self, arg: list[int | float]) -> float | None:
        if arg:
            return sum(arg) / len(arg)
        return None

    @signature({"types": [], "variadic": True})
    def _func_not_null(self, *arguments: Any) -> Any:
        for argument in arguments:
            if argument is not None:
                return argument
        return None

    @signature({"types": []})
    def _func_to_array(self, arg: Any) -> list[Any]:
        if isinstance(arg, list):
            return arg
        return [arg]

    @signature({"types": []})
    def _func_to_string(self, arg: Any) -> str:
        if isinstance(arg, str):
            return arg
        return json.dumps(arg, separators=(",", ":"), default=str)

    @signature({"types": []})
    def _func_to_number(self, arg: Any) -> int | float | None:
        if isinstance(arg, (list, dict, bool)) or arg is None:
            return None
        if isinstance(arg, (int, float)):
            return arg
        try:
            return int(arg)
        except ValueError:
            try:
                return float(arg)
            except ValueError:
                return None

    @signature({"types": ["array", "string"]}, {"types": []})
    def _func_contains(self, subject: list[Any] | str, search: Any) -> bool:
        return search in subject

    @signature({"types": ["string", "array", "object"]})
    def _func_length(self, arg: str | list[Any] | dict[Any, Any]) -> int:
        return len(arg)

    @signature({"types": ["string"]}, {"types": ["string"]})
    def _func_ends_with(self, search: str, suffix: str) -> bool:
        return search.endswith(suffix)

    @signature({"types": ["string"]}, {"types": ["string"]})
    def _func_starts_with(self, search: str, suffix: str) -> bool:
        return search.startswith(suffix)

    @signature({"types": ["array", "string"]})
    def _func_reverse(self, arg: str | list[Any]) -> str | list[Any]:
        if isinstance(arg, str):
            return arg[::-1]
        return list(reversed(arg))

    @signature({"types": ["number"]})
    def _func_ceil(self, arg: int | float) -> int:
        return math.ceil(arg)

    @signature({"types": ["number"]})
    def _func_floor(self, arg: int | float) -> int:
        return math.floor(arg)

    @signature({"types": ["string"]}, {"types": ["array-string"]})
    def _func_join(self, separator: str, array: list[str]) -> str:
        return separator.join(array)

    @signature({"types": ["expref"]}, {"types": ["array"]})
    def _func_map(self, expref: Any, arg: list[Any]) -> list[Any]:
        return [expref.visit(expref.expression, element) for element in arg]

    @signature({"types": ["array-number", "array-string"]})
    def _func_max(self, arg: list[Any]) -> Any:
        return max(arg) if arg else None

    @signature({"types": ["object"], "variadic": True})
    def _func_merge(self, *arguments: dict[Any, Any]) -> dict[Any, Any]:
        merged: dict[Any, Any] = {}
        for arg in arguments:
            merged.update(arg)
        return merged

    @signature({"types": ["array-number", "array-string"]})
    def _func_min(self, arg: list[Any]) -> Any:
        return min(arg) if arg else None

    @signature({"types": ["array-string", "array-number"]})
    def _func_sort(self, arg: list[Any]) -> list[Any]:
        return list(sorted(arg))

    @signature({"types": ["array-number"]})
    def _func_sum(self, arg: list[int | float]) -> int | float:
        return sum(arg)

    @signature({"types": ["object"]})
    def _func_keys(self, arg: dict[Any, Any]) -> list[Any]:
        return list(arg.keys())

    @signature({"types": ["object"]})
    def _func_values(self, arg: dict[Any, Any]) -> list[Any]:
        return list(arg.values())

    @signature({"types": []})
    def _func_type(self, arg: Any) -> str | None:
        if isinstance(arg, str):
            return "string"
        if isinstance(arg, bool):
            return "boolean"
        if isinstance(arg, list):
            return "array"
        if isinstance(arg, dict):
            return "object"
        if isinstance(arg, (float, int)):
            return "number"
        if arg is None:
            return "null"
        return None

    @signature({"types": ["array"]}, {"types": ["expref"]})
    def _func_sort_by(self, array: list[Any], expref: Any) -> list[Any]:
        if not array:
            return array
        required_type = self._convert_to_jmespath_type(type(expref.visit(expref.expression, array[0])).__name__)
        if required_type not in ("number", "string"):
            raise exceptions.JMESPathTypeError("sort_by", array[0], required_type, ["string", "number"])
        keyfunc = self._create_key_func(expref, [required_type], "sort_by")
        return list(sorted(array, key=keyfunc))

    @signature({"types": ["array"]}, {"types": ["expref"]})
    def _func_min_by(self, array: list[Any], expref: Any) -> Any:
        keyfunc = self._create_key_func(expref, ["number", "string"], "min_by")
        return min(array, key=keyfunc) if array else None

    @signature({"types": ["array"]}, {"types": ["expref"]})
    def _func_max_by(self, array: list[Any], expref: Any) -> Any:
        keyfunc = self._create_key_func(expref, ["number", "string"], "max_by")
        return max(array, key=keyfunc) if array else None

    def _create_key_func(
        self,
        expref: Any,
        allowed_types: list[str],
        function_name: str,
    ) -> Callable[[Any], Any]:
        def keyfunc(x: Any) -> Any:
            result = expref.visit(expref.expression, x)
            actual_typename = type(result).__name__
            jmespath_type = self._convert_to_jmespath_type(actual_typename)
            if jmespath_type not in allowed_types:
                raise exceptions.JMESPathTypeError(function_name, result, jmespath_type, allowed_types)
            return result

        return keyfunc

    def _convert_to_jmespath_type(self, pyobject: str) -> str:
        return TYPES_MAP.get(pyobject, "unknown")
