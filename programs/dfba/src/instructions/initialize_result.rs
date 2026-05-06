use crate::{
    instructions::helpers::{
        create_pda, parse_u64_arg, require_signer, require_system_program, write_auction_result,
    },
    state::AuctionResult,
    AUCTION_RESULT_SPACE,
};
use pinocchio::{
    account_info::AccountInfo, program_error::ProgramError, pubkey::Pubkey, ProgramResult,
};

pub(crate) fn process_initialize_result(
    program_id: &Pubkey,
    accounts: &[AccountInfo],
    data: &[u8],
) -> ProgramResult {
    let [result, payer, system_program, ..] = accounts else {
        return Err(ProgramError::NotEnoughAccountKeys);
    };
    require_signer(payer)?;
    require_system_program(system_program)?;

    let batch_id = parse_u64_arg(data)?;
    let batch_id_bytes = batch_id.to_le_bytes();
    create_pda(
        payer,
        result,
        program_id,
        &[b"result", batch_id_bytes.as_ref()],
        AUCTION_RESULT_SPACE,
    )?;
    write_auction_result(
        result,
        &AuctionResult {
            batch_id: 0,
            bid_clearing_price: 0,
            bid_volume: 0,
            ask_clearing_price: 0,
            ask_volume: 0,
            timestamp: 0,
        },
    )
}
