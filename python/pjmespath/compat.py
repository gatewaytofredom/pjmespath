import inspect
from collections.abc import Callable
from typing import Any, TypeVar

T = TypeVar("T")


def get_methods(cls: type[Any]) -> list[tuple[str, Any]]:
    return [(name, method) for name, method in inspect.getmembers(cls) if callable(method)]


def with_str_method(cls: type[T]) -> type[T]:
    return cls


def with_repr_method(cls: type[T]) -> type[T]:
    return cls


def ensure_str(s: str | bytes) -> str:
    if isinstance(s, bytes):
        return s.decode("utf-8")
    return s


string_type = str
FnT = TypeVar("FnT", bound=Callable[..., Any])
