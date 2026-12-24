fn main() -> std::process::ExitCode {
    nisaba_core::cli::run(std::env::args_os().skip(1)).into()
}
