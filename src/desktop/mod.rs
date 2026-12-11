slint::include_modules!();

pub(crate) fn run() -> Result<(), slint::PlatformError> {
    let window = AssistantWindow::new()?;

    window.run()?;

    Ok(())
}
