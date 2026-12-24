//! The same command dispatcher as the native CLI. CPython only supplies argv.
use pyo3::prelude::*;
use std::ffi::OsString;

#[pymodule]
mod nisaba_native {
    use super::*;

    #[pyfunction]
    fn run(arguments: Vec<OsString>) -> u8 {
        nisaba_core::cli::run(arguments)
    }
}
