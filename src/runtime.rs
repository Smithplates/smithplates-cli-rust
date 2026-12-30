/// Run once with argv (including the program name) and caller-owned streams.
/// Returns 0 for success/help, 2 for usage errors, 1 for handler or output errors.
pub fn run<I, T>(
    args: I,
    handler: &mut dyn Handler,
    mut stdout: impl std::io::Write,
    mut stderr: impl std::io::Write,
) -> u8
where
    I: IntoIterator<Item = T>,
    T: Into<std::ffi::OsString> + Clone,
{
    let result = match parse(args) {
        Err(error) if error.use_stderr() => {
            let _ = write!(stderr, "{error}");
            return 2;
        }
        Err(help) => Ok(help.to_string()),
        Ok(invocation) => invocation.dispatch(handler).and_then(|output| {
            let mut json = serde_json::to_string(&output).map_err(|e| format!("output: {e}"))?;
            json.push('\n');
            Ok(json)
        }),
    };
    let written = result.and_then(|text| {
        stdout
            .write_all(text.as_bytes())
            .and_then(|()| stdout.flush())
            .map_err(|e| format!("stdout: {e}"))
    });
    match written {
        Ok(()) => 0,
        Err(error) => {
            let _ = writeln!(stderr, "error: {error}");
            1
        }
    }
}

/// Entry point for a binary using the process arguments and streams.
pub fn run_env(handler: &mut dyn Handler) -> std::process::ExitCode {
    run(
        std::env::args_os(),
        handler,
        std::io::stdout(),
        std::io::stderr(),
    )
    .into()
}
