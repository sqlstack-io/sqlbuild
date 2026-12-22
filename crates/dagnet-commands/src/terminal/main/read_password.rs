use crate::terminal::constants::PASSWORD_INPUT_BYTES;
use dagnet_store::store::errors::ControlError;
use std::io::{self, BufRead, IsTerminal, Read};
/// Passwords never enter parsed arguments, environment variables or command output.
pub fn read_password() -> Result<String, ControlError> {
    let password = if io::stdin().is_terminal() {
        let password = rpassword::prompt_password("Password: ")?;
        if password != rpassword::prompt_password("Confirm password: ")? {
            return Err(ControlError::Invalid("passwords do not match".into()));
        }
        password
    } else {
        let mut password = String::new();
        io::stdin()
            .lock()
            .take(PASSWORD_INPUT_BYTES)
            .read_line(&mut password)?;
        if password.len() as u64 == PASSWORD_INPUT_BYTES {
            return Err(ControlError::Invalid("password input is too large".into()));
        }
        if password.ends_with('\n') {
            password.pop();
            if password.ends_with('\r') {
                password.pop();
            }
        }
        password
    };
    if password.is_empty() {
        return Err(ControlError::Invalid("password input was empty".into()));
    }
    Ok(password)
}
