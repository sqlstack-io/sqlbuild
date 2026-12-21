use std::process::{Command, Output};

pub(crate) fn run(command: &str, source: &str) -> Output {
    let root = tempfile::tempdir().expect("create a project");
    std::fs::write(root.path().join("project.py"), source).expect("write the project");
    let output = Command::new(env!("CARGO_BIN_EXE_fixture-host"))
        .env_clear()
        .env("PATH", std::env::var_os("PATH").expect("Python on PATH"))
        .arg(command)
        .current_dir(root.path())
        .output()
        .expect("run the fixture");
    assert_eq!(
        std::fs::read_dir(root.path())
            .expect("list project files")
            .count(),
        1
    );
    output
}
