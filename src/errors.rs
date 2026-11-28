use pyo3::prelude::*;

fn exc_mod(py: Python<'_>) -> PyResult<Bound<'_, PyModule>> {
    py.import("pjmespath.exceptions")
}

pub fn empty_expression_error(py: Python<'_>) -> PyErr {
    match exc_mod(py).and_then(|m| m.getattr("EmptyExpressionError")?.call0()) {
        Ok(inst) => PyErr::from_value(inst),
        Err(e) => e,
    }
}

pub fn lexer_error(
    py: Python<'_>,
    lexer_position: usize,
    lexer_value: &str,
    message: &str,
    expression: &str,
) -> PyErr {
    match exc_mod(py).and_then(|m| {
        m.getattr("LexerError")?
            .call1((lexer_position, lexer_value, message, expression))
    }) {
        Ok(inst) => PyErr::from_value(inst),
        Err(e) => e,
    }
}

pub fn parse_error(
    py: Python<'_>,
    lex_position: usize,
    token_value: &Bound<'_, PyAny>,
    token_type: &str,
    msg: &str,
    expression: &str,
) -> PyErr {
    match exc_mod(py).and_then(|m| {
        let inst = m
            .getattr("ParseError")?
            .call1((lex_position, token_value, token_type, msg))?;
        inst.setattr("expression", expression)?;
        Ok(inst)
    }) {
        Ok(inst) => PyErr::from_value(inst),
        Err(e) => e,
    }
}

pub fn incomplete_expression_error(py: Python<'_>, expression: &str) -> PyErr {
    match exc_mod(py).and_then(|m| {
        let inst = m
            .getattr("IncompleteExpressionError")?
            .call1((0usize, "", "eof"))?;
        inst.call_method1("set_expression", (expression,))?;
        Ok(inst)
    }) {
        Ok(inst) => PyErr::from_value(inst),
        Err(e) => e,
    }
}

pub fn unknown_function_error(py: Python<'_>, function_name: &str) -> PyErr {
    match exc_mod(py).and_then(|m| {
        m.getattr("UnknownFunctionError")?
            .call1((format!("Unknown function: {}()", function_name),))
    }) {
        Ok(inst) => PyErr::from_value(inst),
        Err(e) => e,
    }
}

pub fn arity_error(py: Python<'_>, expected: usize, actual: usize, name: &str) -> PyErr {
    match exc_mod(py).and_then(|m| m.getattr("ArityError")?.call1((expected, actual, name))) {
        Ok(inst) => PyErr::from_value(inst),
        Err(e) => e,
    }
}

pub fn variadic_arity_error(py: Python<'_>, expected: usize, actual: usize, name: &str) -> PyErr {
    match exc_mod(py).and_then(|m| {
        m.getattr("VariadictArityError")?
            .call1((expected, actual, name))
    }) {
        Ok(inst) => PyErr::from_value(inst),
        Err(e) => e,
    }
}

pub fn jmespath_type_error(
    py: Python<'_>,
    function_name: &str,
    current_value: &Bound<'_, PyAny>,
    actual_type: &str,
    expected_types: &[&str],
) -> PyErr {
    match exc_mod(py).and_then(|m| {
        let exp_list = expected_types.to_vec();
        m.getattr("JMESPathTypeError")?
            .call1((function_name, current_value, actual_type, exp_list))
    }) {
        Ok(inst) => PyErr::from_value(inst),
        Err(e) => e,
    }
}
