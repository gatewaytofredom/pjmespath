from collections.abc import Callable
from typing import Any


class Options:
    """Options to control how a JMESPath expression is evaluated."""

    def __init__(
        self,
        dict_cls: type[dict[Any, Any]] | None = None,
        custom_functions: Any = None,
    ) -> None:
        self.dict_cls = dict_cls
        self.custom_functions = custom_functions


class Visitor:
    def __init__(self) -> None:
        self._method_cache: dict[str, Any] = {}

    def visit(self, node: dict[str, Any], *args: Any, **kwargs: Any) -> Any:
        node_type = node["type"]
        method: Callable[..., Any] | None = self._method_cache.get(node_type)
        if method is None:
            resolved: Callable[..., Any] = getattr(self, f"visit_{node_type}", self.default_visit)
            self._method_cache[node_type] = resolved
            method = resolved
        return method(node, *args, **kwargs)

    def default_visit(self, node: dict[str, Any], *args: Any, **kwargs: Any) -> Any:
        raise NotImplementedError("default_visit")


class GraphvizVisitor(Visitor):
    def __init__(self) -> None:
        super().__init__()
        self._lines: list[str] = []
        self._count = 1

    def visit(self, node: dict[str, Any], *args: Any, **kwargs: Any) -> str:
        self._lines.append("digraph AST {")
        current = f"{node['type']}{self._count}"
        self._count += 1
        self._visit(node, current)
        self._lines.append("}")
        return "\n".join(self._lines)

    def _visit(self, node: dict[str, Any], current: str) -> None:
        self._lines.append(f'{current} [label="{node["type"]}({node.get("value", "")})"]')
        for child in node.get("children", []):
            child_name = f"{child['type']}{self._count}"
            self._count += 1
            self._lines.append(f"  {current} -> {child_name}")
            self._visit(child, child_name)
