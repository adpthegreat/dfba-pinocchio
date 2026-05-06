use pinocchio::program_error::ProgramError;

#[repr(u32)]
pub enum ErrorCode {
    TooEarlyToExecute = 6000,
    OrderQueueFull = 6001,
    InvalidOrderParameters = 6002,
    AuctionPaused = 6003,
}

impl From<ErrorCode> for ProgramError {
    fn from(value: ErrorCode) -> Self {
        Self::Custom(value as u32)
    }
}
