mod ast;
mod errors;
mod eval;
mod json;
mod lexer;
mod parser;
mod simd;

use crate::ast::Expr;
use crate::eval::{eval_expr, EvalContext, RustExpression};
use crate::parser::{parse_cached, purge_cache};
use pyo3::exceptions::PyTypeError;
use pyo3::prelude::*;
use pyo3::types::{PyByteArray, PyBytes, PyDict, PyString};
use std::sync::Arc;

fn extract_expression_str<'a>(
    obj: &'a Bound<'_, PyAny>,
    owned: &'a mut Option<String>,
) -> PyResult<&'a str> {
    if let Ok(s) = obj.cast::<PyString>() {
        let cow = s.to_cow()?;
        match cow {
            std::borrow::Cow::Borrowed(b) => Ok(b),
            std::borrow::Cow::Owned(o) => {
                *owned = Some(o);
                Ok(owned.as_deref().unwrap_or(""))
            }
        }
    } else if let Ok(b) = obj.cast::<PyBytes>() {
        let bytes = b.as_bytes();
        let s = std::str::from_utf8(bytes).map_err(|e| {
            let start = e.valid_up_to();
            let end = start + e.error_len().unwrap_or(1);
            pyo3::exceptions::PyUnicodeDecodeError::new_err((
                "utf-8",
                bytes.to_vec(),
                start,
                end,
                "invalid utf-8",
            ))
        })?;
        *owned = Some(s.to_string());
        Ok(owned.as_deref().unwrap_or(""))
    } else if let Ok(ba) = obj.cast::<PyByteArray>() {
        // SAFETY: We only read the slice while holding the GIL and copy immediately to String.
        let bytes = unsafe { ba.as_bytes() };
        let s = std::str::from_utf8(bytes).map_err(|e| {
            let start = e.valid_up_to();
            let end = start + e.error_len().unwrap_or(1);
            pyo3::exceptions::PyUnicodeDecodeError::new_err((
                "utf-8",
                bytes.to_vec(),
                start,
                end,
                "invalid utf-8",
            ))
        })?;
        *owned = Some(s.to_string());
        Ok(owned.as_deref().unwrap_or(""))
    } else {
        Err(PyTypeError::new_err(
            "expression must be str, bytes, or bytearray",
        ))
    }
}

fn extract_options<'py>(options: Option<&Bound<'py, PyAny>>) -> PyResult<EvalContext<'py>> {
    match options {
        None => Ok(EvalContext {
            dict_cls: None,
            custom_functions: None,
        }),
        Some(opt) if opt.is_none() => Ok(EvalContext {
            dict_cls: None,
            custom_functions: None,
        }),
        Some(opt) => {
            let dict_cls_obj = opt.getattr("dict_cls")?;
            let dict_cls = if dict_cls_obj.is_none() {
                None
            } else {
                Some(dict_cls_obj)
            };
            let custom_obj = opt.getattr("custom_functions")?;
            let custom_functions = if custom_obj.is_none() {
                None
            } else {
                Some(custom_obj)
            };
            Ok(EvalContext {
                dict_cls,
                custom_functions,
            })
        }
    }
}

#[pyclass(frozen)]
pub struct ParsedResult {
    #[pyo3(get)]
    expression: String,
    expr: Arc<Expr>,
}

#[pymethods]
impl ParsedResult {
    #[getter]
    fn parsed<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        self.expr.to_py_ast(py)
    }

    #[pyo3(signature = (value, options=None))]
    fn search<'py>(
        &self,
        py: Python<'py>,
        value: &Bound<'py, PyAny>,
        options: Option<&Bound<'py, PyAny>>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let ctx = extract_options(options)?;
        eval_expr(py, &self.expr, value, &ctx, 0)
    }

    fn _render_dot_file(&self, py: Python<'_>) -> PyResult<String> {
        let visitor_mod = py.import("pjmespath.visitor")?;
        let renderer = visitor_mod.getattr("GraphvizVisitor")?.call0()?;
        let ast_dict = self.expr.to_py_ast(py)?;
        renderer.call_method1("visit", (ast_dict,))?.extract()
    }

    fn __repr__(&self, py: Python<'_>) -> PyResult<String> {
        let ast_dict = self.expr.to_py_ast(py)?;
        Ok(ast_dict.repr()?.to_cow()?.into_owned())
    }
}

#[pyfunction]
fn compile(py: Python<'_>, expression: &Bound<'_, PyAny>) -> PyResult<ParsedResult> {
    let mut owned = None;
    let expr_str = extract_expression_str(expression, &mut owned)?;
    let expr = parse_cached(py, expr_str)?;
    Ok(ParsedResult {
        expression: expr_str.to_string(),
        expr,
    })
}

#[pyfunction]
#[pyo3(signature = (expression, data, options=None))]
fn search<'py>(
    py: Python<'py>,
    expression: &Bound<'py, PyAny>,
    data: &Bound<'py, PyAny>,
    options: Option<&Bound<'py, PyAny>>,
) -> PyResult<Bound<'py, PyAny>> {
    let mut owned = None;
    let expr_str = extract_expression_str(expression, &mut owned)?;
    let expr = parse_cached(py, expr_str)?;
    let ctx = extract_options(options)?;
    eval_expr(py, &expr, data, &ctx, 0)
}

#[pyfunction]
fn purge() {
    purge_cache();
}

#[pymodule(gil_used = false)]
fn _pjmespath(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<ParsedResult>()?;
    m.add_class::<RustExpression>()?;
    m.add_function(wrap_pyfunction!(compile, m)?)?;
    m.add_function(wrap_pyfunction!(search, m)?)?;
    m.add_function(wrap_pyfunction!(purge, m)?)?;
    Ok(())
}
