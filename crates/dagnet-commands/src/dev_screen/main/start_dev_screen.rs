//! Run the `dev` screen as the only writer to the terminal.

use std::fs::File;

use tokio::sync::mpsc;
use tokio::sync::oneshot;

use crate::dev_screen::_helpers::drawing::draw_screen;
use crate::dev_screen::_helpers::keys::KeyReader;
use crate::dev_screen::_helpers::new_dev_screen::new_dev_screen;
use crate::dev_screen::models::{
    DevScreen, DevScreenHandle, ScreenAction, ScreenEnd, ScreenMessage, ScreenSetup,
};
use dagnet_cli::dev_screen::main::capture_stderr::capture_stderr;
use dagnet_cli::dev_stop::models::StopSwitch;

/// Draw `setup`'s screen from the messages sent to the handle; a live screen also reads keys.
pub fn start_dev_screen(setup: ScreenSetup, stop: &'static StopSwitch) -> DevScreenHandle {
    let live: bool = setup.live;
    let (messages, inbox) = mpsc::unbounded_channel::<ScreenMessage>();
    let (actions, asked) = mpsc::unbounded_channel::<ScreenAction>();
    let (finish, finished) = oneshot::channel::<ScreenEnd>();
    let keys: Option<KeyReader> = if live {
        KeyReader::start(messages.clone(), stop, setup.facts.program)
    } else {
        None
    };
    let input = keys.as_ref().map(KeyReader::input);
    let terminal: Option<File> = match capture_stderr(messages.clone(), ScreenMessage::Log) {
        Ok(terminal) => terminal,
        Err(error) => {
            drop(messages.send(ScreenMessage::Log(format!(
                "stderr stays on the terminal: {error}"
            ))));
            None
        }
    };
    stop.save_output(match terminal.as_ref().map(File::try_clone) {
        Some(Ok(copy)) => Some(copy),
        Some(Err(_)) | None => None,
    });
    let screen: DevScreen = new_dev_screen(setup);
    let task = tokio::spawn(draw_screen(
        screen,
        (inbox, actions),
        finished,
        (keys, terminal, stop),
    ));
    DevScreenHandle {
        messages,
        actions: asked,
        keys: input,
        finish,
        task,
    }
}
