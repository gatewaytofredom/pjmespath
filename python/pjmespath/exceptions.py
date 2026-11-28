from typing import Any


class JMESPathError(ValueError):
    pass


class ParseError(JMESPathError):
    _ERROR_MESSAGE = "Invalid jmespath expression"

    def __init__(
        self,
        lex_position: int,
        token_value: Any,
        token_type: str | None,
        msg: str = _ERROR_MESSAGE,
    ) -> None:
        super().__init__(lex_position, token_value, token_type)
        self.lex_position = lex_position
        self.token_value = token_value
        self.token_type: str | None = token_type.upper() if token_type is not None else None
        self.msg = msg
        self.expression: str | None = None

    def __str__(self) -> str:
        underline = " " * (self.lex_position + 1) + "^"
        return (
            f"{self.msg}: Parse error at column {self.lex_position}, "
            f'token "{self.token_value}" ({self.token_type}), for expression:\n'
            f'"{self.expression}"\n{underline}'
        )


class IncompleteExpressionError(ParseError):
    def set_expression(self, expression: str) -> None:
        self.expression = expression
        self.lex_position = len(expression)
        self.token_type = None
        self.token_value = None

    def __str__(self) -> str:
        underline = " " * (self.lex_position + 1) + "^"
        return f'Invalid jmespath expression: Incomplete expression:\n"{self.expression}"\n{underline}'


class LexerError(ParseError):
    def __init__(
        self,
        lexer_position: int,
        lexer_value: Any,
        message: str,
        expression: str | None = None,
    ) -> None:
        self.lexer_position = lexer_position
        self.lexer_value = lexer_value
        self.message = message
        super().__init__(lexer_position, lexer_value, message)
        self.expression = expression

    def __str__(self) -> str:
        underline = " " * self.lexer_position + "^"
        return f"Bad jmespath expression: {self.message}:\n{self.expression}\n{underline}"


class ArityError(ParseError):
    def __init__(self, expected: int, actual: int, name: str) -> None:
        self.expected_arity = expected
        self.actual_arity = actual
        self.function_name = name
        self.expression = None

    def __str__(self) -> str:
        return (
            f"Expected {self.expected_arity} {self._pluralize('argument', self.expected_arity)} "
            f"for function {self.function_name}(), received {self.actual_arity}"
        )

    def _pluralize(self, word: str, count: int) -> str:
        return word if count == 1 else word + "s"


class VariadictArityError(ArityError):
    def __str__(self) -> str:
        return (
            f"Expected at least {self.expected_arity} "
            f"{self._pluralize('argument', self.expected_arity)} "
            f"for function {self.function_name}(), received {self.actual_arity}"
        )


class JMESPathTypeError(JMESPathError):
    def __init__(
        self,
        function_name: str,
        current_value: Any,
        actual_type: str,
        expected_types: list[str] | tuple[str, ...],
    ) -> None:
        self.function_name = function_name
        self.current_value = current_value
        self.actual_type = actual_type
        self.expected_types = expected_types

    def __str__(self) -> str:
        return (
            f"In function {self.function_name}(), invalid type for value: {self.current_value}, "
            f'expected one of: {self.expected_types}, received: "{self.actual_type}"'
        )


class EmptyExpressionError(JMESPathError):
    def __init__(self) -> None:
        super().__init__("Invalid JMESPath expression: cannot be empty.")


class UnknownFunctionError(JMESPathError):
    pass


__all__ = [
    "ArityError",
    "EmptyExpressionError",
    "IncompleteExpressionError",
    "JMESPathError",
    "JMESPathTypeError",
    "LexerError",
    "ParseError",
    "UnknownFunctionError",
    "VariadictArityError",
]
