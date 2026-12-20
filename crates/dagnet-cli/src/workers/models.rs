#[derive(Clone, Copy, Debug)]
pub enum WorkerExit {
    Code(i64),
    Absent,
}

impl WorkerExit {
    pub const fn code(self) -> Option<i64> {
        match self {
            Self::Code(code) => Some(code),
            Self::Absent => None,
        }
    }
}
