//! Route this process's stderr into the screen's log while the screen owns the terminal.

use std::fs::File;
#[cfg(unix)]
use std::io::{BufRead, BufReader};
#[cfg(unix)]
use std::os::fd::AsFd;

use tokio::sync::mpsc::UnboundedSender;

/// Point stderr at a pipe whose lines become log messages, and return the terminal it pointed at.
pub fn capture_stderr<M: Send + 'static>(
    messages: UnboundedSender<M>,
    log: fn(String) -> M,
) -> std::io::Result<Option<File>> {
    #[cfg(not(unix))]
    {
        let _ = (messages, log);
        Ok(None)
    }
    #[cfg(unix)]
    {
        let terminal: File = File::from(std::io::stderr().as_fd().try_clone_to_owned()?);
        let (reader, writer) = std::io::pipe()?;
        rustix::stdio::dup2_stderr(&writer)?;
        drop(writer);
        std::thread::spawn(move || {
            for line in BufReader::new(reader).split(b'\n') {
                let Ok(line) = line else {
                    return;
                };
                let text: String = String::from_utf8_lossy(&line)
                    .trim_end_matches('\r')
                    .to_owned();
                if messages.send(log(text)).is_err() {
                    return;
                }
            }
        });
        Ok(Some(terminal))
    }
}
