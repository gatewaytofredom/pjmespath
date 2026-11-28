from typing import Any, final

from pjmespath.visitor import Options

@final
class ParsedResult:
    @property
    def expression(self) -> str: ...
    @property
    def parsed(self) -> dict[str, Any]: ...
    def search(self, value: Any, options: Options | None = None) -> Any: ...
    def _render_dot_file(self) -> str: ...
    def __repr__(self) -> str: ...

@final
class _RustExpression:
    @property
    def expression(self) -> dict[str, Any]: ...
    def visit(self, node: dict[str, Any], value: Any) -> Any: ...

def compile(expression: str | bytes | bytearray) -> ParsedResult: ...
def search(
    expression: str | bytes | bytearray,
    data: Any,
    options: Options | None = None,
) -> Any: ...
def purge() -> None: ...

__all__ = [
    "ParsedResult",
    "_RustExpression",
    "compile",
    "purge",
    "search",
]
